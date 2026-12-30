//! Returns of every form from one device to another of the same account, by the
//! app's own check: as a draft and as the filed return, on each the same.
//!
//! The tests of the account server take this file in as it is, so it uses
//! nothing of the tests around it.

use std::sync::{Arc, Mutex};

use bir_core::db::{AccountScope, Database};
use bir_core::forms::agent::AgentFormKind;
use bir_core::forms::{Form1601CDraft, Form2551QDraft};
use bir_core::returns::kept_return;
use bir_core::returns_sync::check_for_tests;
use bir_submit::Submitter;
use serde_json::{Value, json};

const SCOPE: AccountScope<'static> = AccountScope {
    server_url: "https://account.example",
    account_key: "user-1",
};

struct Device {
    db: Arc<Mutex<Database>>,
    account: Submitter,
}

/// A return as a device has it.
#[derive(Debug, PartialEq)]
struct Row {
    form: String,
    period: String,
    status: String,
    id: Option<String>,
    kept: Option<Value>,
}

impl Device {
    /// A new database for each round, with the taxpayer of the samples.
    fn start_over(&mut self) {
        let db = Database::open_ephemeral().unwrap();
        let taxpayer = json!({
            "id": null, "full_name": "Sample Dummy Taxpayer", "rdo_code": "040",
            "tin": {"segment1": "123", "segment2": "456", "segment3": "788", "branch": "00000"},
            "line_of_business": "Retail", "registered_address": "1 Example Street, Pasig",
            "zip_code": "1600", "phone": "0280000000", "email": "juana@example.com",
            "default_form_type": "2551Qv2018", "taxpayer_type": "Individual",
            "business_start_date": "2010-01-01",
        });
        db.save_profile(serde_json::from_value(taxpayer).unwrap())
            .unwrap();
        self.db = Arc::new(Mutex::new(db));
    }

    async fn check(&self) {
        check_for_tests(&self.account, SCOPE, &self.db)
            .await
            .unwrap();
    }

    fn save(&self, kind: AgentFormKind, sample: &Value) -> i64 {
        fn read<T: serde::de::DeserializeOwned>(sample: &Value) -> T {
            serde_json::from_value(sample.clone()).unwrap()
        }
        let db = self.db.lock().unwrap();
        let saved = match kind {
            AgentFormKind::Form1601C => db.save_1601c_draft(&read::<Form1601CDraft>(sample)),
            AgentFormKind::Form2551Q => db.save_2551q_draft(&read::<Form2551QDraft>(sample)),
            AgentFormKind::Queueable(kind) => bir_core::with_queueable_kind!(kind, F => {
                db.save_queueable_draft(&read::<F>(sample))
            }),
        };
        saved.unwrap()
    }

    /// The BIR confirmed what was sent of this return.
    fn file(&self, row: i64) {
        let filed = json!({
            "status": "Confirmed", "submission_filename": "a-file.xml",
            "submitted_at": "2026-04-20T01:02:03+00:00",
            "confirmed_at": "2026-04-20T02:02:03+00:00",
            "submitted_payload": format!("the file of {row}"),
        });
        let changed = self.db.lock().unwrap().connection().execute(
            "UPDATE form_drafts SET status = 'Confirmed', data_json = json_patch(data_json, ?2)
             WHERE id = ?1",
            (row, filed.to_string()),
        );
        assert_eq!(changed.unwrap(), 1);
    }

    fn rows(&self) -> Vec<Row> {
        let db = self.db.lock().unwrap();
        let mut statement = db
            .connection()
            .prepare(
                "SELECT id, form_code, period_key, status, data_json FROM form_drafts
                 ORDER BY form_code, period_key",
            )
            .unwrap();
        let rows = statement
            .query_map([], |row| {
                let id: i64 = row.get(0)?;
                let form: String = row.get(1)?;
                let saved: String = row.get(4)?;
                Ok((id, form, row.get(2)?, row.get(3)?, saved))
            })
            .unwrap();
        rows.map(|row| {
            let (id, form, period, status, saved) = row.unwrap();
            let kind = AgentFormKind::from_code(&form).unwrap();
            let kept = kept_return(kind, &serde_json::from_str(&saved).unwrap(), None);
            Row {
                kept: kept.map(|kept| kept.content),
                id: db.return_id(id).unwrap(),
                form,
                period,
                status,
            }
        })
        .collect()
    }

    fn waits(&self) -> usize {
        let db = self.db.lock().unwrap();
        db.waiting_returns(SCOPE).unwrap().len()
    }
}

fn assert_the_same(one: &Device, two: &Device, returns: usize, when: &str) {
    let (here, there) = (one.rows(), two.rows());
    assert_eq!((here.len(), there.len()), (returns, returns), "{when}");
    for (here, there) in here.iter().zip(&there) {
        assert_eq!(here, there, "{when}");
    }
    assert_eq!((one.waits(), two.waits()), (0, 0), "{when}");
}

/// One sample of every form, as devices keep them, for a server's own tests.
#[allow(dead_code)]
pub fn one_of_every_form() -> Vec<(String, Vec<Value>)> {
    serde_json::from_str(include_str!("fixtures/one-of-every-form.json")).unwrap()
}

/// `accounts` are two devices of one account that has the TIN of the samples,
/// 123-456-788-00000. Its returns online are deleted. The largest forms need a
/// thread with a stack of 64 MB.
pub async fn every_form_goes_over(accounts: [Submitter; 2], seeds: &[(String, Vec<Value>)]) {
    let [mut one, mut two] = accounts.map(|account| Device {
        db: Arc::new(Mutex::new(Database::open_ephemeral().unwrap())),
        account,
    });
    let rounds = seeds
        .iter()
        .map(|(_, samples)| samples.len())
        .max()
        .unwrap();
    let mut forms = 0;
    for round in 0..rounds {
        // Samples of one form are often of one period: each round has its own.
        one.account.delete_all_returns_online().await.unwrap();
        one.account.keep_returns_online(true).await.unwrap();
        one.start_over();
        two.start_over();
        let mut rows = Vec::new();
        for (form, samples) in seeds {
            // 2307 is never filed, so it stays on its device.
            let Some(sample) = samples.get(round).filter(|_| form != "2307") else {
                continue;
            };
            let kind = AgentFormKind::from_code(form).unwrap();
            let mut draft = sample.clone();
            draft["status"] = json!("Draft");
            rows.push(one.save(kind, &draft));
        }
        forms = forms.max(rows.len());
        one.check().await;
        two.check().await;
        assert_the_same(&one, &two, rows.len(), &format!("drafts of round {round}"));

        for row in &rows {
            one.file(*row);
        }
        one.check().await;
        two.check().await;
        let when = format!("filed returns of round {round}");
        assert_the_same(&one, &two, rows.len(), &when);
        assert!(
            two.rows().iter().all(|row| row.status == "Confirmed"),
            "{when}"
        );
    }
    assert_eq!(forms, 43, "every form that is filed");
    one.account.delete_all_returns_online().await.unwrap();
}
