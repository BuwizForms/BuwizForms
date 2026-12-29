//! Every form's samples from one device to another of the same account, by the
//! app's own check: as a draft and as the filed return, on each the same.
//!
//! It runs against the stand-in server. Against another one, name it:
//! `RETURNS_SERVER` is its address and `RETURNS_TOKENS` two app tokens of one
//! account, with a space between them. The account has the TIN of the samples,
//! keeps returns online, and has no return that anyone needs: all are deleted.

use std::sync::{Arc, Mutex};

use bir_core::db::{AccountScope, Database};
use bir_core::forms::agent::AgentFormKind;
use bir_core::forms::{Form1601CDraft, Form2551QDraft};
use bir_core::mock_account::{MockAccount, MockOptions, TinState};
use bir_core::returns::kept_return;
use bir_core::returns_sync::check_for_tests;
use bir_submit::{SubmitConfig, Submitter};
use serde_json::{Value, json};

const TIN: &str = "123-456-788-00000";
const EMAIL: &str = "juana@example.com";
const SCOPE: AccountScope<'static> = AccountScope {
    server_url: "https://account.example",
    account_key: "user-1",
};

struct SignedIn(String);

impl bir_submit::TokenSource for SignedIn {
    fn access_token(
        &self,
        _force_refresh: bool,
    ) -> std::pin::Pin<
        Box<dyn std::future::Future<Output = Result<String, bir_submit::ClientError>> + Send + '_>,
    > {
        let token = self.0.clone();
        Box::pin(async move { Ok(token) })
    }

    fn login(&self) -> Option<String> {
        Some(EMAIL.into())
    }

    fn session_ended(&self) {}
}

fn account(url: &str, token: &str) -> Submitter {
    Submitter::new(
        SubmitConfig::new(url).unwrap(),
        Box::new(bir_submit::secrets::MemoryStore::default()),
        Arc::new(SignedIn(token.to_owned())),
    )
}

/// The two devices' accounts. The stand-in lives as long as what is returned.
async fn accounts() -> (Option<MockAccount>, [Submitter; 2]) {
    if let Ok(url) = std::env::var("RETURNS_SERVER") {
        let tokens = std::env::var("RETURNS_TOKENS").expect("two app tokens");
        let (one, two) = tokens.split_once(' ').expect("two app tokens");
        return (None, [account(&url, one), account(&url, two)]);
    }
    let options = MockOptions {
        returns_online: true,
        account_origin: Some(bir_submit::tins::account_site()),
        ..MockOptions::default()
    };
    let server = MockAccount::start_with("127.0.0.1:0".parse().unwrap(), options)
        .await
        .unwrap();
    server.add_tin(EMAIL, TIN, TinState::Approved);
    let accounts = [(); 2].map(|()| account(&server.url(), &server.app_token(EMAIL)));
    (Some(server), accounts)
}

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
        db.save_profile(crate::dummy_profile("2551Qv2018", "Individual"))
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

async fn go() {
    let (_server, accounts) = accounts().await;
    let [mut one, mut two] = accounts.map(|account| Device {
        db: Arc::new(Mutex::new(Database::open_ephemeral().unwrap())),
        account,
    });
    let seeds = super::agent_seeds();
    let rounds = seeds.iter().map(|(_, samples)| samples.len()).max().unwrap();
    let mut forms = 0;
    for round in 0..rounds {
        // Samples of one form are often of one period: each round has its own.
        one.account.delete_all_returns_online().await.unwrap();
        one.account.keep_returns_online(true).await.unwrap();
        one.start_over();
        two.start_over();
        let mut rows = Vec::new();
        for (form, samples) in &seeds {
            let Some(sample) = samples.get(round).filter(|_| *form != "2307") else {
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
        assert!(two.rows().iter().all(|row| row.status == "Confirmed"), "{when}");
    }
    assert_eq!(forms, 43, "every form that is filed");
    one.account.delete_all_returns_online().await.unwrap();
}

#[test]
fn every_form_is_the_same_on_the_other_device() {
    // The largest forms need more than a test thread has.
    let run = std::thread::Builder::new().stack_size(64 << 20).spawn(|| {
        let runtime = tokio::runtime::Builder::new_current_thread();
        let runtime = { runtime }.enable_all().build().unwrap();
        runtime.block_on(go());
    });
    run.unwrap().join().unwrap();
}
