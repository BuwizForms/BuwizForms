//! Two devices of one account and the development account server.

use serde_json::json;

use super::*;
use crate::db::{ReturnDeleted, ReturnsOnline};
use crate::forms::{FilingStatus, Form2551QDraft};
use crate::mock_account::{MockAccount, MockOptions, ReturnLimits, TinState};
use crate::returns::PaidMark;

pub(super) const EMAIL: &str = "juana@example.com";
pub(super) const TIN: &str = "123456788";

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

fn profile() -> crate::profile::TaxpayerProfile {
    serde_json::from_value(json!({
        "id": null, "full_name": "Juana Santos", "rdo_code": "040",
        "tin": {"segment1": "123", "segment2": "456", "segment3": "788", "branch": "00000"},
        "line_of_business": "Retail", "registered_address": "1 Example Street, Pasig",
        "zip_code": "1600", "phone": "0280000000", "email": EMAIL,
        "default_form_type": "2551Qv2018", "taxpayer_type": "Individual",
        "business_start_date": "2010-01-01",
    }))
    .unwrap()
}

pub(super) async fn server(limits: ReturnLimits) -> MockAccount {
    let options = MockOptions {
        returns_online: true,
        returns_limits: limits,
        account_origin: Some(bir_submit::tins::account_site()),
        ..MockOptions::default()
    };
    let server = MockAccount::start_with("127.0.0.1:0".parse().unwrap(), options)
        .await
        .unwrap();
    server.add_tin(EMAIL, TIN, TinState::Approved);
    server
}

pub(super) struct Device {
    pub(super) db: Arc<Mutex<Database>>,
    pub(super) account: Submitter,
}

pub(super) const SCOPE: AccountScope<'static> = AccountScope {
    server_url: "https://account.example",
    account_key: "user-1",
};

impl Device {
    pub(super) fn new(server: &MockAccount) -> Self {
        Self::of(server, EMAIL)
    }

    pub(super) fn of(server: &MockAccount, email: &str) -> Self {
        let db = Database::open_in_memory_for_tests().unwrap();
        db.save_profile(profile()).unwrap();
        let account = Submitter::new(
            bir_submit::SubmitConfig::new(&server.url()).unwrap(),
            Box::new(bir_submit::secrets::MemoryStore::default()),
            Arc::new(SignedIn(server.app_token(email))),
        );
        Self {
            db: Arc::new(Mutex::new(db)),
            account,
        }
    }

    /// Says whether the pages have to read again.
    pub(super) async fn sync(&self) -> bool {
        let check = ReturnsCheck {
            server: &self.account,
            scope: SCOPE,
            db: &self.db,
            live: &|| true,
        };
        check.run().await.unwrap()
    }

    pub(super) fn with<T>(&self, work: impl FnOnce(&Database) -> Result<T, DbError>) -> T {
        work(&self.db.lock().unwrap()).unwrap()
    }

    pub(super) fn write(&self, quarter: u8, sales: f64) {
        let mut draft = match self.read(quarter) {
            Some(draft) => draft,
            None => Form2551QDraft::new_from_profile(&profile(), 2026, quarter),
        };
        draft.contact_number = format!("{sales}");
        self.with(|db| db.save_2551q_draft(&draft));
    }

    pub(super) fn read(&self, quarter: u8) -> Option<Form2551QDraft> {
        self.with(|db| db.get_2551q_draft(&profile().tin.full(), 2026, quarter))
    }

    /// What the return of the quarter says, by the field the tests change.
    fn says(&self, quarter: u8) -> Option<String> {
        self.read(quarter).map(|draft| draft.contact_number)
    }

    pub(super) fn set(&self, quarter: u8, changes: &[(&str, serde_json::Value)]) {
        let id = self.id(quarter);
        self.with(|db| {
            for (name, value) in changes {
                db.conn.execute(
                    "UPDATE form_drafts SET data_json = json_set(data_json, '$.' || ?2, json(?3))
                     WHERE id = ?1",
                    rusqlite::params![id, name, value.to_string()],
                )?;
                if *name == "status" {
                    db.conn.execute(
                        "UPDATE form_drafts SET status = ?2 WHERE id = ?1",
                        rusqlite::params![id, value.as_str()],
                    )?;
                }
            }
            Ok(())
        });
    }

    pub(super) fn file(&self, quarter: u8) {
        self.set(
            quarter,
            &[
                ("status", json!("Confirmed")),
                ("submitted_at", json!("2026-04-20T01:02:03+00:00")),
                ("confirmed_at", json!("2026-04-20T02:02:03+00:00")),
                ("submitted_payload", json!("the file")),
                ("relay_ticket_jti", json!("a ticket")),
            ],
        );
    }

    fn id(&self, quarter: u8) -> i64 {
        self.read(quarter).unwrap().id.unwrap()
    }

    fn name(&self, quarter: u8) -> String {
        let id = self.id(quarter);
        self.with(|db| db.return_id(id)).unwrap()
    }

    fn paid(&self, quarter: u8) -> Option<PaidMark> {
        let id = self.id(quarter);
        self.with(|db| db.paid_mark(id))
    }

    fn mark(&self, quarter: u8, mark: &PaidMark) {
        let id = self.id(quarter);
        assert!(self.with(|db| db.keep_paid_mark(id, mark)));
    }

    pub(super) fn waiting(&self) -> Vec<Waiting> {
        let waiting = self.with(|db| db.waiting_returns(SCOPE));
        waiting.into_iter().map(|(_, reason)| reason).collect()
    }

    fn copy(&self) -> ReturnCopy {
        self.with(|db| db.return_copies(SCOPE)).remove(0)
    }
}

async fn two_devices() -> (MockAccount, Device, Device) {
    let server = server(ReturnLimits::default()).await;
    let [one, two] = [Device::new(&server), Device::new(&server)];
    one.account.keep_returns_online(true).await.unwrap();
    (server, one, two)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn nothing_leaves_the_device_before_the_person_wants_it() {
    let server = server(ReturnLimits::default()).await;
    let one = Device::new(&server);
    one.write(1, 1.0);
    one.sync().await;
    assert!(!one.with(|db| db.returns_are_due(i64::MAX)));
    one.account.keep_returns_online(true).await.unwrap();
    let online = one.account.returns_online(None).await.unwrap();
    assert!(online.returns.is_empty());
    one.sync().await;
    let online = one.account.returns_online(None).await.unwrap();
    assert_eq!(online.returns.len(), 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_return_is_on_both_devices_and_so_is_its_next_change() {
    let (_server, one, two) = two_devices().await;
    for quarter in 1..=4 {
        one.write(quarter, 1.0);
    }
    assert!(one.sync().await, "the pages say that it is online now");
    assert!(two.sync().await);
    assert_eq!(two.says(4).as_deref(), Some("1"));
    assert_eq!(one.name(4), two.name(4));

    two.write(4, 2.0);
    two.sync().await;
    one.sync().await;
    assert_eq!(one.says(4).as_deref(), Some("2"));

    // Nothing is left to do on either side.
    for device in [&one, &two] {
        assert!(device.with(|db| db.returns_to_look_at(SCOPE)).is_empty());
        assert!(device.waiting().is_empty());
        assert!(!device.sync().await, "no news");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_return_changed_on_both_devices_waits_for_the_person() {
    let (_server, one, two) = two_devices().await;
    one.write(1, 1.0);
    one.sync().await;
    two.sync().await;
    one.write(1, 2.0);
    two.write(1, 3.0);
    one.sync().await;
    two.sync().await;
    assert_eq!(two.waiting(), [Waiting::Choose]);
    assert_eq!(two.says(1).as_deref(), Some("3"), "nothing is written over");
    // More changes and checks keep the question.
    two.write(1, 4.0);
    two.sync().await;
    assert_eq!(two.waiting(), [Waiting::Choose]);

    // This one stays: the other device takes it.
    let id = two.copy().online.id;
    two.with(|db| db.keep_return_here(SCOPE, &id));
    two.sync().await;
    one.sync().await;
    assert_eq!(one.says(1).as_deref(), Some("4"));

    // The other way round.
    one.write(1, 5.0);
    two.write(1, 6.0);
    one.sync().await;
    two.sync().await;
    let copy = two.copy();
    let waiting = two.with(|db| db.take_return_from_online(SCOPE, &copy, &|_| false));
    assert_eq!(waiting, None);
    assert_eq!(two.says(1).as_deref(), Some("5"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_filed_return_is_filed_on_the_other_device_which_waits_for_nothing() {
    let (_server, one, two) = two_devices().await;
    one.write(1, 1.0);
    one.sync().await;
    two.sync().await;
    one.file(1);
    one.set(
        1,
        &[
            ("status", json!("Submitted")),
            ("confirmed_at", json!(null)),
        ],
    );
    one.sync().await;
    two.sync().await;
    let there = two.read(1).unwrap();
    assert_eq!(there.status, FilingStatus::Submitted);
    assert_eq!(there.submitted_payload.as_deref(), Some("the file"));
    assert_eq!(
        there.relay_ticket_jti, None,
        "the ticket stays where it was used"
    );
    let sent_day = "2026-04-21T00:00:00+00:00".parse().unwrap();
    let waits = |device: &Device| {
        let tin = profile().tin.full();
        device
            .with(|db| db.returns_awaiting_bir_email(&tin, sent_day))
            .len()
    };
    assert_eq!((waits(&one), waits(&two)), (1, 0));

    // The confirmation and the word on the payment come after it, and ask nothing.
    one.file(1);
    let mark = |paid: bool, changed_at: &str| PaidMark {
        paid,
        changed_at: changed_at.into(),
    };
    let paid = mark(true, "2026-04-21T00:00:00+00:00");
    one.mark(1, &paid);
    one.sync().await;
    two.sync().await;
    assert_eq!(two.read(1).unwrap().status, FilingStatus::Confirmed);
    assert_eq!(two.paid(1), Some(paid));

    // Both change the mark: the later word is on both.
    let [first, last] = [
        mark(false, "2026-04-22T00:00:00+00:00"),
        mark(true, "2026-04-23T00:00:00+00:00"),
    ];
    two.mark(1, &last);
    one.mark(1, &first);
    for device in [&one, &two, &one, &two] {
        device.sync().await;
        assert!(device.waiting().is_empty());
    }
    for device in [&one, &two] {
        assert_eq!(device.paid(1).as_ref(), Some(&last));
    }

    // One takes the mark back: the other shows the return as unpaid too.
    let unpaid = mark(false, "2026-04-24T00:00:00+00:00");
    one.mark(1, &unpaid);
    one.sync().await;
    two.sync().await;
    for device in [&one, &two] {
        assert_eq!(device.paid(1).as_ref(), Some(&unpaid));
        assert_eq!(device.read(1).unwrap().status, FilingStatus::Confirmed);
        assert!(device.waiting().is_empty());
        assert!(!device.sync().await, "no news");
    }
    assert_eq!(
        one.read(1).unwrap().relay_ticket_jti.as_deref(),
        Some("a ticket")
    );
}

/// The other device wrote the return again before it knew of the BIR's
/// confirmation, which came here meanwhile.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_confirmation_that_is_only_here_stays_and_goes_to_the_other_device() {
    let (_server, one, two) = two_devices().await;
    one.write(1, 1.0);
    one.file(1);
    one.set(
        1,
        &[
            ("status", json!("Submitted")),
            ("confirmed_at", json!(null)),
        ],
    );
    one.sync().await;
    two.sync().await;
    two.set(1, &[("updated_at", json!("2026-04-20T03:00:00+00:00"))]);
    two.sync().await;

    let confirmed = json!("2026-04-20T04:00:00+00:00");
    one.set(
        1,
        &[
            ("status", json!("Confirmed")),
            ("confirmed_at", confirmed.clone()),
        ],
    );
    let paid = PaidMark {
        paid: true,
        changed_at: "2026-04-21T00:00:00+00:00".into(),
    };
    one.mark(1, &paid);
    one.sync().await;
    two.sync().await;
    for device in [&one, &two] {
        let filed = device.read(1).unwrap();
        assert!(matches!(filed.status, FilingStatus::Confirmed));
        assert_eq!(json!(filed.confirmed_at), confirmed);
        assert_eq!(device.paid(1), Some(paid.clone()));
        assert!(device.waiting().is_empty());
        assert!(!device.sync().await, "no news");
    }
}

/// A row this version cannot read starts no check of its own; the next one
/// after its change takes it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_row_that_cannot_be_read_waits_for_its_next_change() {
    let (_server, one, two) = two_devices().await;
    one.write(1, 1.0);
    let id = one.id(1);
    let tin = |tin: &str| {
        let change = "UPDATE form_drafts SET data_json = json_set(data_json, '$.tin', ?2)
                      WHERE id = ?1";
        one.with(|db| Ok(db.conn.execute(change, rusqlite::params![id, tin])?));
    };
    let written = one.read(1).unwrap().tin;
    tin("?");
    one.sync().await;
    assert_eq!(one.waiting(), [Waiting::Unreadable]);
    assert!(!one.with(|db| db.returns_are_due(i64::MAX)));

    tin(&written);
    one.sync().await;
    assert!(one.waiting().is_empty());
    two.sync().await;
    assert_eq!(two.says(1).as_deref(), Some("1"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_amendment_on_one_device_keeps_the_original_on_the_other() {
    let (_server, one, two) = two_devices().await;
    one.write(1, 1.0);
    one.file(1);
    one.sync().await;
    two.sync().await;
    one.set(
        1,
        &[
            ("status", json!("Draft")),
            ("filing_generation", json!(2)),
            ("is_amended", json!(true)),
            ("submitted_payload", json!(null)),
        ],
    );
    one.sync().await;
    two.sync().await;
    assert_eq!(two.read(1).unwrap().status, FilingStatus::Draft);
    let tin = profile().tin.full();
    let kept = two.with(|db| db.list_amendment_snapshots_for_tin(&tin));
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].submitted_xml.as_deref(), Some("the file"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn deleted_goes_everywhere_and_stopped_leaves_every_device_its_own() {
    let (_server, one, two) = two_devices().await;
    one.write(1, 1.0);
    one.write(2, 1.0);
    one.sync().await;
    two.sync().await;
    let name = one.name(1);
    one.account.delete_return_online(&name, 1).await.unwrap();
    two.sync().await;
    assert_eq!((two.says(1), two.says(2).as_deref()), (None, Some("1")));

    one.account.delete_all_returns_online().await.unwrap();
    two.sync().await;
    assert_eq!(two.says(2).as_deref(), Some("1"));
    two.write(2, 2.0);
    two.sync().await;
    two.account.keep_returns_online(true).await.unwrap();
    two.sync().await;
    one.sync().await;
    assert_eq!(one.says(2).as_deref(), Some("2"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_changed_return_that_was_deleted_elsewhere_waits_for_the_person() {
    let (_server, one, two) = two_devices().await;
    one.write(1, 1.0);
    one.sync().await;
    two.sync().await;
    let name = one.name(1);
    one.account.delete_return_online(&name, 1).await.unwrap();
    two.write(1, 2.0);
    two.sync().await;
    assert_eq!(two.waiting(), [Waiting::Choose]);
    assert_eq!(two.says(1).as_deref(), Some("2"));
    two.with(|db| db.keep_return_here(SCOPE, &name));
    two.sync().await;
    assert!(two.waiting().is_empty());
    let online = one.account.return_online(&name).await.unwrap();
    assert!(matches!(online.kept, OnlineCopy::Here(_)));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_return_in_use_is_not_changed_under_the_person() {
    let (_server, one, two) = two_devices().await;
    one.write(1, 1.0);
    one.sync().await;
    two.sync().await;
    one.write(1, 2.0);
    one.sync().await;

    two.set(1, &[("status", json!("Queued"))]);
    two.sync().await;
    assert_eq!(two.waiting(), [Waiting::Queued]);
    two.set(1, &[("status", json!("Draft"))]);
    let copy = {
        let copies = two.with(|db| db.return_copies(SCOPE));
        copies.into_iter().next().unwrap()
    };
    let open = two.with(|db| db.settle_return_copy(SCOPE, &copy, &|_| true));
    assert_eq!(open, Some(Waiting::OnScreen));
    assert_eq!(two.says(1).as_deref(), Some("1"));
    two.sync().await;
    assert_eq!(two.says(1).as_deref(), Some("2"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn one_period_made_on_two_devices_is_one_return_only_when_it_is_the_same() {
    let (_server, one, two) = two_devices().await;
    one.write(1, 1.0);
    two.write(1, 2.0);
    one.sync().await;
    two.sync().await;
    assert_eq!(two.waiting(), [Waiting::SamePeriod]);
    assert_eq!(two.says(1).as_deref(), Some("2"));

    // The same boxes, written on both.
    one.write(2, 7.0);
    two.write(2, 7.0);
    assert_ne!(one.name(2), two.name(2));
    // The first check reads before it saves, so both devices end with one name.
    one.sync().await;
    two.sync().await;
    assert_eq!(one.name(2), two.name(2));
}

/// An import into a return this device already has leaves the return its own
/// name. The same boxes are one return again with the next check; what the
/// person changed first is a second return, and both stay as they are.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_return_replaced_by_an_import_meets_its_other_name_as_one_period() {
    let (_server, one, two) = two_devices().await;
    for quarter in [1, 2] {
        two.write(quarter, 2.0);
        one.write(quarter, 1.0);
    }
    // An import takes the newer of the two.
    two.with(|db| {
        let older = "UPDATE form_drafts SET updated_at = '2026-01-01T00:00:00Z'";
        Ok(db.conn.execute(older, [])?)
    });
    one.sync().await;
    let folder = tempfile::tempdir().unwrap();
    let archive = folder.path().join("a.zip");
    let tin = profile().tin.full();
    one.with(|db| crate::export::export_profile_data(db, &tin, &archive, None));
    two.with(|db| crate::import::import_profile_data(db, &archive));
    for quarter in [1, 2] {
        assert_eq!(two.says(quarter).as_deref(), Some("1"));
        assert_ne!(two.name(quarter), one.name(quarter));
    }
    two.write(2, 3.0);

    two.sync().await;
    assert_eq!(two.name(1), one.name(1), "one return");
    assert_ne!(two.name(2), one.name(2));
    assert_eq!(two.waiting(), [Waiting::SamePeriod]);
    one.sync().await;
    assert_eq!(one.waiting(), [Waiting::SamePeriod], "asked on both");
    assert_eq!(one.says(2).as_deref(), Some("1"));
    assert_eq!(two.says(2).as_deref(), Some("3"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn what_cannot_go_online_waits_with_its_reason() {
    let limits = ReturnLimits {
        count: 1,
        ..ReturnLimits::default()
    };
    let server = server(limits).await;
    let one = Device::new(&server);
    one.account.keep_returns_online(true).await.unwrap();
    one.write(1, 1.0);
    one.write(2, 1.0);
    one.sync().await;
    assert_eq!(one.waiting(), [Waiting::TooMany]);
    assert!(
        !one.with(|db| db.returns_are_due(i64::MAX)),
        "not at every turn"
    );

    // Busy: the next check is after the pause.
    server.set_returns_busy(true);
    one.write(1, 2.0);
    one.sync().await;
    let feed = one.with(|db| db.return_feed(SCOPE));
    assert!(feed.wait_until.is_some());
    assert_eq!(one.says(1).as_deref(), Some("2"));
}

/// With 200 rows in every schedule each form is below the server's limit; what
/// is larger all the same stays whole on its device, and the others go.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_return_too_large_to_keep_stays_on_its_device() {
    let (_server, one, two) = two_devices().await;
    one.write(1, 1.0);
    one.write(2, 1.0);
    let long = "9".repeat(600 * 1024);
    one.set(1, &[("contact_number", json!(long))]);
    one.sync().await;
    two.sync().await;
    assert_eq!(one.waiting(), [Waiting::TooLarge]);
    assert_eq!(one.says(1).as_deref(), Some(&*long));
    assert_eq!((two.says(1), two.says(2).as_deref()), (None, Some("1")));

    // Shorter again, it goes as any other.
    one.write(1, 2.0);
    one.sync().await;
    two.sync().await;
    assert_eq!((one.waiting(), two.says(1).as_deref()), (vec![], Some("2")));
}

/// What the account server does that no answer of its says.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_list_that_repeats_or_begins_again_changes_nothing() {
    let (server, one, two) = two_devices().await;
    for quarter in 1..=3 {
        one.write(quarter, 1.0);
    }
    one.sync().await;
    two.sync().await;
    let seen = |device: &Device| device.with(|db| db.return_feed(SCOPE));
    let before: Vec<_> = (1..=3)
        .map(|quarter| two.read(quarter).unwrap().updated_at)
        .collect();
    let same = |two: &Device| {
        assert!(two.waiting().is_empty());
        let now: Vec<_> = (1..=3)
            .map(|quarter| two.read(quarter).unwrap().updated_at)
            .collect();
        assert_eq!(now, before);
    };
    two.sync().await;
    same(&two);

    // Another TIN, and the same TIN again as another row.
    server.add_tin(EMAIL, "000123453", TinState::Approved);
    two.sync().await;
    same(&two);
    server.add_tin(EMAIL, TIN, TinState::Approved);
    two.sync().await;
    same(&two);
    two.write(1, 2.0);
    two.sync().await;
    one.sync().await;
    assert_eq!(one.says(1).as_deref(), Some("2"));

    // A marker the server cannot read: the next check begins at the first return.
    let feed = ReturnFeed {
        next: Some("not a marker".into()),
        ..seen(&two)
    };
    two.with(|db| db.store_returns_read(SCOPE, &feed, &[]));
    one.write(2, 3.0);
    one.sync().await;
    two.sync().await;
    assert_eq!(seen(&two).next, None);
    two.sync().await;
    assert_eq!(two.says(2).as_deref(), Some("3"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_return_deleted_here_goes_from_every_device() {
    let (server, one, two) = two_devices().await;
    for quarter in 1..=3 {
        one.write(quarter, 1.0);
    }
    one.sync().await;
    two.sync().await;
    let delete = |device: &Device, quarter: u8| {
        let id = device.id(quarter);
        device.with(|db| db.delete_return(Some(SCOPE), id))
    };
    one.set(1, &[("status", json!("Queued"))]);
    assert_eq!(delete(&one, 1), ReturnDeleted::Queued);
    one.set(1, &[("status", json!("Draft"))]);
    assert!(!one.with(|db| db.returns_are_due(0)));
    assert_eq!(delete(&one, 1), ReturnDeleted::Yes);
    assert_eq!(one.says(1), None);
    assert!(
        one.with(|db| db.returns_are_due(i64::MAX)),
        "with or without a wait"
    );
    one.sync().await;
    two.sync().await;
    assert_eq!((two.says(1), two.says(2).as_deref()), (None, Some("1")));
    assert!(one.with(|db| db.returns_to_delete(SCOPE)).is_empty());

    // Changed on the other device since: it comes back.
    two.write(2, 2.0);
    two.sync().await;
    delete(&one, 2);
    one.sync().await;
    assert_eq!(one.says(2).as_deref(), Some("2"));
    assert_eq!(two.says(2).as_deref(), Some("2"));

    // One that was never online is gone, and nothing is asked of the server.
    let own = Device::new(&server);
    own.write(4, 1.0);
    assert_eq!(delete(&own, 4), ReturnDeleted::Yes);
    assert!(own.with(|db| db.returns_to_delete(SCOPE)).is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_person_picks_one_of_two_versions_and_both_devices_have_it() {
    for keep_here in [true, false] {
        let (_server, one, two) = two_devices().await;
        one.write(1, 1.0);
        one.sync().await;
        two.sync().await;
        one.write(1, 2.0);
        one.sync().await;
        two.write(1, 3.0);
        two.sync().await;
        let differ = two.with(|db| db.returns_that_differ(SCOPE));
        assert_eq!(differ.len(), 1);
        assert_eq!(
            (differ[0].why, differ[0].draft_id),
            (Waiting::Choose, two.id(1))
        );
        let online = differ[0].online.clone().unwrap();
        assert!(!online.filed && online.changed_at > 0);
        assert!(online.total.is_some() && differ[0].total.is_some());

        let answer = |on_screen: bool| {
            two.with(|db| {
                db.settle_difference(
                    SCOPE,
                    &differ[0].return_id,
                    differ[0].version,
                    keep_here,
                    &|_| on_screen,
                )
            })
        };
        if !keep_here {
            assert_eq!(
                answer(true),
                Some(Waiting::OnScreen),
                "not under the person"
            );
            assert_eq!(two.says(1).as_deref(), Some("3"));
            let still = two.with(|db| db.returns_that_differ(SCOPE));
            assert_eq!(still[0].why, Waiting::Choose, "the question stays");
        }
        assert_eq!(answer(false), None);
        two.sync().await;
        one.sync().await;
        let kept = if keep_here { "3" } else { "2" };
        assert_eq!(one.says(1).as_deref(), Some(kept));
        assert_eq!(two.says(1).as_deref(), Some(kept));
        assert!(two.with(|db| db.returns_that_differ(SCOPE)).is_empty());
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_answer_counts_only_for_the_versions_the_person_looked_at() {
    let (_server, one, two) = two_devices().await;
    one.write(1, 1.0);
    one.sync().await;
    two.sync().await;
    one.write(1, 2.0);
    one.sync().await;
    two.write(1, 3.0);
    two.sync().await;
    let seen = two.with(|db| db.returns_that_differ(SCOPE)).remove(0);
    one.write(1, 4.0);
    one.sync().await;
    two.sync().await;
    let answer = |version: i64, keep_here: bool| {
        two.with(|db| db.settle_difference(SCOPE, &seen.return_id, version, keep_here, &|_| false))
    };
    for keep_here in [true, false] {
        assert_eq!(answer(seen.version, keep_here), Some(Waiting::Choose));
        assert_eq!(two.says(1).as_deref(), Some("3"));
    }
    let now = two.with(|db| db.returns_that_differ(SCOPE)).remove(0);
    assert!(now.version > seen.version);
    assert_eq!(answer(now.version, false), None);
    assert_eq!(two.says(1).as_deref(), Some("4"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn of_two_returns_of_one_period_the_picked_one_stays_everywhere() {
    for keep_here in [true, false] {
        let (_server, one, two) = two_devices().await;
        one.write(1, 1.0);
        two.write(1, 2.0);
        one.sync().await;
        two.sync().await;
        let differ = two.with(|db| db.returns_that_differ(SCOPE));
        assert_eq!(differ.len(), 1);
        assert_eq!(
            (differ[0].why, differ[0].draft_id),
            (Waiting::SamePeriod, two.id(1))
        );
        let done = two.with(|db| {
            db.settle_difference(
                SCOPE,
                &differ[0].return_id,
                differ[0].version,
                keep_here,
                &|_| false,
            )
        });
        assert_eq!(done, None);
        two.sync().await;
        one.sync().await;
        two.sync().await;
        let kept = if keep_here { "2" } else { "1" };
        assert_eq!(one.says(1).as_deref(), Some(kept), "keep here: {keep_here}");
        assert_eq!(two.says(1).as_deref(), Some(kept), "keep here: {keep_here}");
        for device in [&one, &two] {
            assert!(device.with(|db| db.returns_that_differ(SCOPE)).is_empty());
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_return_that_is_gone_there_is_kept_or_deleted_here() {
    for keep_here in [true, false] {
        let (_server, one, two) = two_devices().await;
        one.write(1, 1.0);
        one.sync().await;
        two.sync().await;
        let id = one.id(1);
        one.with(|db| db.delete_return(Some(SCOPE), id));
        one.sync().await;
        two.write(1, 2.0);
        two.sync().await;
        let differ = two.with(|db| db.returns_that_differ(SCOPE));
        assert_eq!((differ.len(), differ[0].why), (1, Waiting::Choose));
        assert!(differ[0].online.is_none());
        two.with(|db| {
            db.settle_difference(
                SCOPE,
                &differ[0].return_id,
                differ[0].version,
                keep_here,
                &|_| false,
            )
        });
        two.sync().await;
        one.sync().await;
        let kept = keep_here.then_some("2");
        assert_eq!(
            (one.says(1).as_deref(), two.says(1).as_deref()),
            (kept, kept)
        );
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn settings_say_how_many_are_kept_and_what_waits() {
    let server = server(ReturnLimits {
        count: 1,
        ..ReturnLimits::default()
    })
    .await;
    let one = Device::new(&server);
    one.write(1, 1.0);
    one.write(2, 1.0);
    let state = || one.with(|db| db.returns_online(SCOPE));
    assert_eq!(state(), ReturnsOnline::default());
    one.sync().await;
    assert_eq!((state().on, state().answered), (Some(false), false));
    one.with(|db| db.returns_question_answered(SCOPE));
    one.account.keep_returns_online(true).await.unwrap();
    one.with(|db| db.returns_are_kept(SCOPE, true));
    assert_eq!(
        (state().answered, state().kept, state().to_save),
        (true, 0, 2)
    );
    one.sync().await;
    assert_eq!((state().kept, state().to_save), (1, 0));
    assert_eq!(state().waiting, [Waiting::TooMany]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_yes_on_one_device_answers_for_the_others() {
    let (_server, one, two) = two_devices().await;
    let state = |device: &Device| {
        let state = device.with(|db| db.returns_online(SCOPE));
        (state.on, state.answered)
    };
    two.sync().await;
    assert_eq!(state(&two), (Some(true), true));
    one.account.keep_returns_online(false).await.unwrap();
    two.sync().await;
    assert_eq!(state(&two), (Some(false), true));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_account_that_cannot_start_any_more_keeps_and_deletes_what_is_there() {
    let (server, one, two) = two_devices().await;
    for quarter in 1..=3 {
        one.write(quarter, 1.0);
    }
    one.sync().await;
    two.sync().await;
    let stands = |device: &Device| {
        let state = device.with(|db| db.returns_online(SCOPE));
        (state.on, state.cannot_start)
    };
    assert_eq!(stands(&one), (Some(true), false));

    server.set_returns_covered(EMAIL, false);
    assert!(one.sync().await, "the pages read it again");
    assert_eq!(stands(&one), (Some(false), true));
    assert!(!one.sync().await);
    // Changes stay here; a return deleted here still goes from the account.
    one.write(1, 2.0);
    let id = one.id(2);
    one.with(|db| db.delete_return(Some(SCOPE), id));
    one.sync().await;
    two.sync().await;
    assert_eq!(one.says(1).as_deref(), Some("2"));
    assert_eq!(two.says(1).as_deref(), Some("1"));
    assert_eq!(two.says(2), None);
    // A device that comes now has what is there.
    let new = Device::new(&server);
    new.sync().await;
    assert_eq!(new.says(3).as_deref(), Some("1"));
    assert_eq!(stands(&new), (Some(false), true));
    assert!(!new.with(|db| db.returns_online(SCOPE)).answered);

    // It goes on by itself.
    server.set_returns_covered(EMAIL, true);
    assert!(one.sync().await);
    two.sync().await;
    assert_eq!(stands(&one), (Some(true), false));
    assert_eq!(two.says(1).as_deref(), Some("2"));

    // Once nothing is stored the server offers nothing.
    server.set_returns_covered(EMAIL, false);
    one.sync().await;
    one.account.delete_all_returns_online().await.unwrap();
    assert!(one.sync().await);
    assert_eq!(stands(&one).0, None);
    assert_eq!(one.says(1).as_deref(), Some("2"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_answer_starts_a_check_and_stopping_loses_nothing() {
    let (server, one, two) = two_devices().await;
    one.write(1, 1.0);
    one.sync().await;
    let due = |device: &Device| device.with(|db| db.returns_are_due(1));

    // A device without a return of its own has them after its answer.
    let new = Device::new(&server);
    assert!(!due(&new));
    new.with(|db| db.returns_are_kept(SCOPE, true));
    assert!(due(&new));
    new.sync().await;
    assert_eq!(new.says(1).as_deref(), Some("1"));
    assert!(!due(&new));

    // Stopped and deleted there, then wanted again: unchanged ones go back.
    two.sync().await;
    one.account.delete_all_returns_online().await.unwrap();
    one.with(|db| db.returns_are_kept(SCOPE, false));
    one.sync().await;
    assert_eq!(one.with(|db| db.returns_online(SCOPE)).kept, 0);
    one.account.keep_returns_online(true).await.unwrap();
    one.with(|db| db.returns_are_kept(SCOPE, true));
    one.sync().await;
    two.sync().await;
    assert_eq!(one.with(|db| db.returns_online(SCOPE)).kept, 1);
    let name = one.name(1);
    assert!(one.account.return_online(&name).await.is_ok());
    assert_eq!(two.says(1).as_deref(), Some("1"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_return_that_starts_again_online_reaches_the_other_device() {
    let (server, one, two) = two_devices().await;
    one.write(1, 1.0);
    one.sync().await;
    for sales in [2.0, 3.0] {
        one.write(1, sales);
        one.sync().await;
    }
    two.sync().await;
    server.forget_returns();
    one.write(1, 4.0);
    one.sync().await;
    assert_eq!(one.waiting(), [Waiting::NotStored]);
    let name = one.name(1);
    one.with(|db| db.keep_return_here(SCOPE, &name));
    one.sync().await;
    let online = one.account.return_online(&name).await.unwrap();
    assert_eq!(online.version, 1);
    two.sync().await;
    assert_eq!(two.says(1).as_deref(), Some("4"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_server_that_offers_none_of_this_gets_and_changes_nothing() {
    let options = MockOptions {
        account_origin: Some(bir_submit::tins::account_site()),
        ..MockOptions::default()
    };
    let server = MockAccount::start_with("127.0.0.1:0".parse().unwrap(), options)
        .await
        .unwrap();
    server.add_tin(EMAIL, TIN, TinState::Approved);
    let one = Device::new(&server);
    one.write(1, 1.0);
    one.file(1);
    let before = one.read(1).unwrap().updated_at;
    one.sync().await;
    let feed = one.with(|db| db.return_feed(SCOPE));
    assert_eq!((feed.on, feed.next, feed.wait_until), (None, None, None));
    assert!(!one.with(|db| db.returns_are_due(i64::MAX)));
    assert!(one.waiting().is_empty());
    assert_eq!(one.read(1).unwrap().updated_at, before);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_save_whose_answer_never_came_is_no_question() {
    let (_server, one, _) = two_devices().await;
    one.write(1, 1.0);
    one.sync().await;
    one.write(1, 2.0);
    // Saved, but this device never heard of it.
    let mine = {
        let id = one.id(1);
        one.with(|db| db.return_to_save(SCOPE, id)).unwrap()
    };
    let tins = one.account.account_tins(0).await.unwrap();
    let kept = mine.kept.as_ref().unwrap();
    let save = SaveReturn {
        id: &mine.return_id,
        profile_id: &tins
            .rows
            .iter()
            .find(|row| row.key.root() == TIN)
            .unwrap()
            .id,
        form: &mine.form,
        period: &mine.period,
        state: kept.state,
        version: mine.version,
        content: &kept.content,
    };
    one.account.save_return_online(&save).await.unwrap();
    one.sync().await;
    assert!(one.waiting().is_empty());
    assert_eq!(one.says(1).as_deref(), Some("2"));
    assert!(one.with(|db| db.returns_to_look_at(SCOPE)).is_empty());
}

/// The file name of every form says the form again, so its rows are found.
#[test]
fn every_form_is_known_by_the_name_it_is_saved_under() {
    use crate::forms::agent::AgentFormKind;
    for kind in AgentFormKind::all() {
        let code = kind.form_code();
        let versioned = format!("{code}v2018");
        let family = crate::filings::without_version(&versioned);
        assert_eq!(AgentFormKind::from_code(family), Some(kind), "{code}");
    }
}
