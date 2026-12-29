//! A firm that files for the owner of a TIN shared with it, and the owner.

use serde_json::{Value, json};

use super::tests::{Device, EMAIL, SCOPE, TIN, server};
use crate::mock_account::{MockAccount, ReturnLimits};

const FIRM: &str = "firm@example.com";
const FILING: &str = "5b1e0001-0000-4000-8000-000000000001";
const FILE_NAME: &str = "123456788000-2551Qv2018-122026Q1#juana@example.com#.xml";

/// The firm's device with a return of the first quarter that it filed, and the
/// server's record of that filing.
async fn a_firm(role: &str) -> (MockAccount, Device, Device) {
    let server = server(ReturnLimits::default()).await;
    let owner = Device::new(&server);
    server.add_share(EMAIL, TIN, "00000", role, FIRM);
    let firm = Device::of(&server, FIRM);
    firm.write(1, 1.0);
    firm.file(1);
    let tins = firm.account.account_tins(0).await.unwrap();
    let row = tins.rows.iter().find(|row| row.key.root() == TIN).unwrap();
    server.set_filings(FIRM, vec![filing(&row.id, "filed")]);
    (server, owner, firm)
}

fn filing(row: &str, state: &str) -> Value {
    json!({"id": FILING, "ticket": "a ticket", "tax_profile_id": row, "form": "2551Q",
           "period": "2026Q1", "amended": false, "state": state, "by": "you", "until": null,
           "filed_at": 1777777777, "changed_at": 1777777778, "sent_file": "the file",
           "sent_as": FILE_NAME})
}

/// What the owner's account has, whole.
async fn owners(owner: &Device) -> Vec<bir_submit::OnlineReturn> {
    let mut whole = Vec::new();
    for listed in owner.account.returns_online(None).await.unwrap().returns {
        whole.push(owner.account.return_online(&listed.id).await.unwrap());
    }
    whole
}

fn restart(device: &Device) {
    device.with(|db| Ok(db.conn.execute("DELETE FROM temp.asked_to_hand_over", [])?));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_filed_return_goes_to_its_owner_whole_and_once() {
    let (server, owner, firm) = a_firm("file").await;
    owner.account.keep_returns_online(true).await.unwrap();
    firm.with(|db| db.set_paid(1, true));
    firm.sync().await;

    let has = owners(&owner).await;
    assert_eq!((has.len(), has[0].id.as_str()), (1, FILING));
    let bir_submit::OnlineCopy::Here(here) = &has[0].kept else {
        panic!("it is there");
    };
    assert!(here.handed_over);
    assert_eq!(
        (here.form.as_str(), here.period.as_str()),
        ("2551Qv2018", "122026Q1")
    );
    let content = here.content.as_ref().unwrap();
    assert_eq!(content["form"]["contact_number"], "1");
    // Whether the tax was paid stays the owner's to say.
    let sent = json!({"submitted_payload": "the file", "submission_filename": FILE_NAME});
    assert_eq!(content["filed"], sent);
    // The firm keeps none of its own online: nothing else of it left.
    let own = firm.account.returns_online(None).await.unwrap();
    assert!(!own.on && own.returns.is_empty());

    // Asked again after a send, and at the next start, not at every check.
    firm.sync().await;
    assert_eq!(server.hand_over_reads(), 1);
    restart(&firm);
    firm.sync().await;
    assert_eq!(
        (server.hand_over_reads(), owners(&owner).await.len()),
        (2, 1)
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_owner_who_keeps_none_gets_it_once_that_is_turned_on() {
    let (_server, owner, firm) = a_firm("file").await;
    firm.sync().await;
    owner.account.keep_returns_online(true).await.unwrap();
    assert!(owners(&owner).await.is_empty());
    restart(&firm);
    firm.sync().await;
    assert_eq!(owners(&owner).await.len(), 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_original_of_an_amended_return_is_given_too() {
    let (_server, owner, firm) = a_firm("file").await;
    owner.account.keep_returns_online(true).await.unwrap();
    firm.with(|db| {
        Ok(db.conn.execute_batch(
            "INSERT INTO amendment_snapshots (form_code, tin, taxable_year, period_key,
                 status_at_revert, payload_source, draft_json)
             SELECT form_code, tin, taxable_year, '2026Q1', status, 'stored', data_json FROM form_drafts;
             DELETE FROM form_drafts;",
        )?)
    });
    firm.sync().await;
    assert_eq!(owners(&owner).await.len(), 1);
}

/// Neither a TIN that is shared for viewing alone, nor one's own, nor a
/// rehearsal, nor a draft makes the app ask.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn nothing_is_asked_without_a_return_filed_for_an_owner() {
    let (server, owner, firm) = a_firm("view").await;
    owner.account.keep_returns_online(true).await.unwrap();
    firm.sync().await;
    owner.write(2, 2.0);
    owner.file(2);
    owner.sync().await;
    assert_eq!(server.hand_over_reads(), 0);

    let (server, _owner, firm) = a_firm("file").await;
    firm.set(1, &[("submitted_dry_run", json!(true))]);
    firm.write(2, 2.0);
    firm.sync().await;
    assert_eq!(server.hand_over_reads(), 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_return_other_than_the_one_that_was_sent_does_not_land() {
    let (_server, owner, firm) = a_firm("file").await;
    owner.account.keep_returns_online(true).await.unwrap();
    firm.set(1, &[("submitted_payload", json!("another file"))]);
    firm.sync().await;
    assert!(owners(&owner).await.is_empty());
}

/// The firm's device with a filing whose file is the return's own, and the
/// owner, who keeps returns online.
async fn a_real_return(change: impl Fn(&Device)) -> (MockAccount, Device, Device) {
    let (server, owner, firm) = a_firm("file").await;
    owner.account.keep_returns_online(true).await.unwrap();
    let kind = crate::forms::agent::AgentFormKind::Form2551Q;
    let file = || {
        let saved = serde_json::to_value(firm.read(1).unwrap()).unwrap();
        crate::returns_proof::file_of(kind, &saved).unwrap()
    };
    let sent = file();
    let tins = firm.account.account_tins(0).await.unwrap();
    let row = tins.rows.iter().find(|row| row.key.root() == TIN).unwrap();
    let mut filing = filing(&row.id, "filed");
    filing["sent_file"] = json!(sent);
    server.set_filings(FIRM, vec![filing]);
    firm.set(1, &[("submitted_payload", json!(sent))]);
    change(&firm);
    firm.sync().await;
    (server, owner, firm)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_owner_has_a_proved_return_like_any_other() {
    let (_server, owner, _firm) = a_real_return(|_| {}).await;
    owner.sync().await;
    assert!(owner.waiting().is_empty());
    let has = owner.read(1).unwrap();
    assert_eq!(has.status, crate::forms::FilingStatus::Submitted);
    assert_eq!(has.contact_number, "1");
    assert!(owner.with(|db| db.is_filed_by_another_account(1)));
    assert!(owner.with(|db| db.is_filed_elsewhere(1)));

    // The record says that the BIR confirmed it.
    owner.with(|db| {
        Ok(db.conn.execute(
            "INSERT INTO account_filings (server_url, account_key, tin, id, profile_id, form,
                 period, state, filed_by, changed_at)
             VALUES (?1, ?2, '12345678800000', ?3, 'row', '2551Q', '2026Q1', 'confirmed',
                 'another_account', 1777777777)",
            [SCOPE.server_url, SCOPE.account_key, FILING],
        )?)
    });
    owner.sync().await;
    let has = owner.read(1).unwrap();
    assert_eq!(has.status, crate::forms::FilingStatus::Confirmed);
    assert_eq!(
        has.confirmed_at.as_deref(),
        Some("2026-05-03T03:09:37+00:00")
    );
    owner.sync().await;
    assert!(owner.waiting().is_empty());
    let online = owners(&owner).await;
    assert_eq!((online.len(), online[0].version), (1, 2));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_box_that_is_not_as_it_was_filed_keeps_the_return_out() {
    let (_server, owner, _firm) = a_real_return(|firm| {
        firm.set(1, &[("taxpayer_name", json!("SOMEBODY ELSE"))]);
    })
    .await;
    for _ in 0..2 {
        owner.sync().await;
        assert!(owner.read(1).is_none());
        assert_eq!(owner.waiting(), [super::Waiting::HandedOver]);
    }
    let copies = owner.with(|db| db.return_copies(SCOPE));
    let boxes = copies[0].boxes_of_file();
    let name = boxes.iter().find(|(_, value)| value == "JUANA SANTOS");
    assert!(name.is_some(), "{boxes:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn another_account_reads_what_the_owner_shows_and_only_that() {
    use bir_submit::{OnlineCopy, ReturnsError, ReturnsView};
    let (_server, owner, firm) = a_firm("view").await;
    owner.account.keep_returns_online(true).await.unwrap();
    for quarter in 1..=3 {
        owner.write(quarter, 1.0);
    }
    owner.sync().await;
    let row = |tins: &bir_submit::tins::AccountTins| {
        let row = tins.rows.iter().find(|row| row.key.root() == TIN).unwrap();
        (
            row.id.clone(),
            row.shared.as_ref().map(|shared| shared.shows_returns),
        )
    };
    let (theirs, shown) = row(&firm.account.account_tins(0).await.unwrap());
    let list = |since: Option<String>| {
        let (account, theirs) = (&firm.account, &theirs);
        async move { account.owner_returns(theirs, since.as_deref()).await }
    };
    assert_eq!(shown, Some(false));
    assert!(matches!(list(None).await, Err(ReturnsError::NotFound)));

    let (own, _) = row(&owner.account.account_tins(0).await.unwrap());
    let share = owner.account.tin_shares(&own).await.unwrap().remove(0).id;
    let show = |view: ReturnsView| {
        let (account, own, share) = (&owner.account, &own, &share);
        async move { account.show_returns(own, share, &view).await.unwrap() }
    };
    show(ReturnsView::Forms(vec!["2551Q".into()])).await;
    let (_, shown) = row(&firm.account.account_tins(0).await.unwrap());
    assert_eq!(shown, Some(true));
    let first = list(None).await.unwrap();
    assert_eq!((first.returns.len(), first.more), (2, true));
    let rest = list(first.next.clone()).await.unwrap();
    assert_eq!((rest.returns.len(), rest.more), (1, false));

    // One of them has its content; it is the firm's own row that is named.
    let id = &rest.returns[0].id;
    let one = firm.account.owner_return(&theirs, id).await.unwrap();
    let OnlineCopy::Here(here) = one.kept else {
        panic!("it is there");
    };
    assert_eq!(here.profile_id, theirs);
    assert_eq!(here.content.unwrap()["form"]["contact_number"], "1");
    // Nothing of it came into the firm's own returns.
    firm.sync().await;
    assert!(firm.read(3).is_none());

    // Other forms alone, or nothing: it reads as one that does not exist.
    for view in [
        ReturnsView::Forms(vec!["1701Q".into()]),
        ReturnsView::Nothing,
    ] {
        let nothing = view == ReturnsView::Nothing;
        show(view).await;
        assert_eq!(
            list(None)
                .await
                .map_or(true, |page| page.returns.is_empty()),
            true
        );
        assert_eq!(list(None).await.is_err(), nothing);
        let one = firm.account.owner_return(&theirs, id).await;
        assert!(matches!(one, Err(ReturnsError::NotFound)));
    }
    let elsewhere = firm.account.owner_return(&theirs, "../returns").await;
    assert!(matches!(elsewhere, Err(ReturnsError::NotFound)));
}
