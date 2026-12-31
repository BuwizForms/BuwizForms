//! The years of a taxpayer on two devices of one account, and the development
//! account server.

use bir_submit::YearList;
use serde_json::json;

use super::super::tests::{Device, EMAIL, SCOPE, TIN};
use crate::integration::form_suggestions_for_profile_year;
use crate::mock_account::{MockAccount, MockOptions, TinState};
use crate::profile::{
    ComplianceSourceMode, EoptTier, IncomeTaxElection, RegisteredTaxType, TaxProfileVersion,
    TaxProfileVersionSource, TaxProfileVersionStatus,
};
use crate::tax_profile::{Fact, YearFacts, YearFactsPatch};

const HEAD: &str = "12345678800000";
const BRANCH: &str = "12345678800001";

async fn server() -> MockAccount {
    let options = MockOptions {
        returns_online: true,
        year_facts: true,
        account_origin: Some(bir_submit::tins::account_site()),
        ..MockOptions::default()
    };
    let server = MockAccount::start_with("127.0.0.1:0".parse().unwrap(), options)
        .await
        .unwrap();
    server.add_tin(EMAIL, TIN, TinState::Approved);
    server
}

/// Two devices of an account that keeps the years too.
async fn two_devices() -> (MockAccount, Device, Device) {
    let server = server().await;
    let [one, two] = [Device::new(&server), Device::new(&server)];
    one.account.keep_years_online(true).await.unwrap();
    (server, one, two)
}

impl Device {
    /// A check that reads the lists again, however lately they were read.
    async fn meet(&self) -> bool {
        self.account.invalidate_account_tins();
        self.with(|db| {
            Ok(db
                .conn
                .execute("UPDATE year_lists SET read_at_unix = 0", [])?)
        });
        self.sync().await
    }

    fn set_facts(&self, tin: &str, year: u16, facts: serde_json::Value) {
        let patch = YearFactsPatch::from_json(&facts).unwrap();
        let db = self.db.lock().unwrap();
        db.set_year_facts(tin, year, &patch).unwrap();
    }

    fn facts(&self, year: u16) -> YearFacts {
        let db = self.db.lock().unwrap();
        db.effective_year_facts(HEAD, year).unwrap().facts
    }

    fn set_forms(&self, year: u16, forms: &[&str]) {
        let db = self.db.lock().unwrap();
        db.set_yearly_forms(HEAD, year, forms).unwrap();
    }

    fn forms(&self, year: u16) -> Vec<String> {
        self.with(|db| db.active_form_codes_for_year(HEAD, year))
    }

    fn years(&self) -> Vec<u16> {
        self.db.lock().unwrap().list_tax_years(HEAD).unwrap()
    }

    /// Whether a fact or form waits for the person.
    fn is_open(&self) -> bool {
        let open = self.with(|db| {
            let sql = "SELECT count(*) FROM year_lists WHERE open_json <> '[]'";
            Ok(db.conn.query_row(sql, [], |row| row.get::<_, i64>(0))?)
        });
        open > 0
    }

    fn due(&self) -> bool {
        self.with(|db| db.returns_are_due(chrono::Utc::now().timestamp()))
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn no_year_leaves_the_device_before_the_person_said_yes_to_it() {
    let server = server().await;
    let one = Device::new(&server);
    one.set_facts(HEAD, 2026, json!({"eopt_tier": "Small"}));
    one.account.keep_returns_online(true).await.unwrap();
    one.meet().await;
    assert_eq!(server.year_list_writes(), 0);
    let state = one.with(|db| db.returns_online(SCOPE));
    assert_eq!((state.facts, state.facts_answered), (Some(false), false));
    one.account.keep_years_online(true).await.unwrap();
    one.meet().await;
    assert_eq!(server.year_list_writes(), 1, "the year has no forms yet");
    let state = one.with(|db| db.returns_online(SCOPE));
    assert_eq!((state.facts, state.facts_answered), (Some(true), true));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_server_that_does_not_offer_it_is_never_asked() {
    let server = super::super::tests::server(Default::default()).await;
    let one = Device::new(&server);
    one.set_facts(HEAD, 2026, json!({"eopt_tier": "Small"}));
    one.account.keep_returns_online(true).await.unwrap();
    one.meet().await;
    assert_eq!(one.with(|db| db.returns_online(SCOPE)).facts, None);
    assert_eq!(server.year_list_writes(), 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_years_their_forms_and_facts_are_on_the_second_device() {
    let (server, one, two) = two_devices().await;
    one.set_forms(2025, &[]);
    one.set_forms(2026, &["1701Q", "2551Q", "2307"]);
    one.set_facts(
        HEAD,
        2026,
        json!({"eopt_tier": "Small", "tax_classification": "SelfEmployed",
               "income_tax_election": "EightPercent", "is_government_withholding_entity": false}),
    );
    one.meet().await;
    assert!(two.meet().await, "the pages read again");
    assert_eq!(two.years(), [2025, 2026]);
    assert_eq!(two.forms(2026), ["1701Q", "2551Q"]);
    let (mine, theirs) = (one.facts(2026), two.facts(2026));
    assert!(mine == theirs, "{mine:?} {theirs:?}");
    assert_eq!(theirs.eopt_tier, Some(EoptTier::Small));
    assert_eq!(theirs.is_government_withholding_entity, Some(false));

    // Nothing is left to do on either side.
    let writes = server.year_list_writes();
    for device in [&one, &two] {
        assert!(!device.due());
        assert!(!device.meet().await, "no news");
    }
    assert_eq!(server.year_list_writes(), writes);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_change_goes_out_with_the_next_check_and_one_taken_out_is_out_on_both() {
    let (_server, one, two) = two_devices().await;
    one.set_forms(2026, &["1701Q", "2551Q"]);
    one.set_facts(HEAD, 2026, json!({"eopt_tier": "Small"}));
    one.meet().await;
    two.meet().await;

    two.set_facts(
        HEAD,
        2026,
        json!({"eopt_tier": null, "atc_codes": ["WI010"]}),
    );
    two.set_forms(2026, &["2551Q"]);
    assert!(two.due());
    // Its lists were read a moment ago: only the change goes.
    two.sync().await;
    assert!(!two.due());
    one.meet().await;
    assert_eq!(one.facts(2026).eopt_tier, None);
    assert_eq!(one.facts(2026).atc_codes, ["WI010"]);
    assert_eq!(one.forms(2026), ["2551Q"]);
    assert!(!one.is_open());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn what_both_devices_changed_stays_on_each_and_the_rest_comes_together() {
    let (_server, one, two) = two_devices().await;
    one.set_facts(HEAD, 2026, json!({"eopt_tier": "Small"}));
    one.meet().await;
    two.meet().await;
    one.set_facts(HEAD, 2026, json!({"eopt_tier": "Micro"}));
    two.set_facts(
        HEAD,
        2026,
        json!({"eopt_tier": "Large", "atc_codes": ["WI010"]}),
    );
    one.sync().await;
    // The write of the second one is refused, and brings what is there.
    two.sync().await;
    one.meet().await;
    two.meet().await;
    assert_eq!(one.facts(2026).eopt_tier, Some(EoptTier::Micro));
    assert_eq!(two.facts(2026).eopt_tier, Some(EoptTier::Large));
    assert_eq!(one.facts(2026).atc_codes, ["WI010"]);
    assert!(two.is_open());
    assert!(!two.due(), "it waits for the person");
    // The person makes them the same.
    two.set_facts(HEAD, 2026, json!({"eopt_tier": "Micro"}));
    two.meet().await;
    assert!(!two.is_open());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn after_the_yes_was_taken_back_a_device_keeps_its_own_and_sends_them_again() {
    let (_server, one, two) = two_devices().await;
    one.set_forms(2026, &["2551Q"]);
    one.set_facts(HEAD, 2026, json!({"eopt_tier": "Small"}));
    one.meet().await;
    two.meet().await;
    one.account.keep_returns_online(false).await.unwrap();
    one.meet().await;
    assert_eq!(one.facts(2026).eopt_tier, Some(EoptTier::Small));
    one.account.keep_years_online(true).await.unwrap();
    let tins = one.account.account_tins(0).await.unwrap().rows;
    let row = tins.iter().find(|row| row.year_facts).unwrap();
    let there = one
        .account
        .years_online(&row.id, YearList::Facts)
        .await
        .unwrap();
    assert!(there.stopped && there.years.is_empty() && there.version > 1);
    let there = one
        .account
        .years_online(&row.id, YearList::Forms)
        .await
        .unwrap();
    assert!(there.stopped && there.years.is_empty() && there.version > 1);

    two.meet().await;
    assert_eq!(
        two.facts(2026).eopt_tier,
        Some(EoptTier::Small),
        "not taken out"
    );
    let there = one
        .account
        .years_online(&row.id, YearList::Facts)
        .await
        .unwrap();
    assert!(!there.stopped);
    assert_eq!(there.years[&2026]["eopt_tier"], "small");
    assert_eq!(two.forms(2026), ["2551Q"], "not taken out");
    let there = one
        .account
        .years_online(&row.id, YearList::Forms)
        .await
        .unwrap();
    assert!(!there.stopped);
    assert_eq!(there.years[&2026]["2551Q"], true);
    // One that was taken out after both met the new list is out.
    one.meet().await;
    two.set_facts(HEAD, 2026, json!({"eopt_tier": null}));
    two.sync().await;
    one.meet().await;
    assert_eq!(one.facts(2026).eopt_tier, None);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_device_without_a_fact_writes_an_empty_list_after_a_new_yes() {
    let (_server, one, _two) = two_devices().await;
    let clear = json!({"line_of_business": null, "business_start_date": null});
    one.set_facts(HEAD, 2026, json!({"eopt_tier": "Small"}));
    one.meet().await;
    one.set_facts(HEAD, 2026, json!({"eopt_tier": null}));
    one.set_facts(HEAD, 2026, clear);
    one.sync().await;
    one.account.keep_returns_online(false).await.unwrap();
    one.account.keep_years_online(true).await.unwrap();
    one.meet().await;
    let tins = one.account.account_tins(0).await.unwrap().rows;
    let row = tins.iter().find(|row| row.year_facts).unwrap();
    let there = one
        .account
        .years_online(&row.id, YearList::Facts)
        .await
        .unwrap();
    assert!(!there.stopped && there.years.is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_row_the_account_does_not_keep_any_more_has_nothing_due() {
    let (server, one, two) = two_devices().await;
    one.set_forms(2026, &["2551Q"]);
    one.set_facts(HEAD, 2026, json!({"eopt_tier": "Small"}));
    one.meet().await;
    two.meet().await;
    server.take_tin_off(EMAIL, HEAD);
    one.set_facts(HEAD, 2026, json!({"eopt_tier": "Micro"}));
    one.set_forms(2026, &["1701Q"]);
    assert!(one.due());
    one.sync().await;
    assert!(!one.due());
    assert_eq!(one.facts(2026).eopt_tier, Some(EoptTier::Micro));
    // The TIN is on the account again: its lists are read, and go.
    let writes = server.year_list_writes();
    server.add_tin(EMAIL, TIN, TinState::Approved);
    one.meet().await;
    assert!(server.year_list_writes() > writes);
    assert!(!one.due());
    // The other device did not see it go: it keeps its own too.
    two.meet().await;
    assert_eq!(two.forms(2026), ["1701Q", "2551Q"]);
}

/// The forms that the registration proposes are not in the list of a new device: a list holds what the person chose.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_form_taken_out_does_not_come_back_with_a_new_device_whose_registration_has_it() {
    let (_server, one, two) = two_devices().await;
    two.with(|db| {
        let mut profile = db.get_profile(HEAD)?.unwrap();
        let mut version = TaxProfileVersion::from_profile_backfill(&profile);
        version.status = TaxProfileVersionStatus::Confirmed;
        version.source = TaxProfileVersionSource::OcrCor;
        version.needs_effective_date_review = false;
        version.registered_tax_types = vec![RegisteredTaxType::PercentageTax];
        profile.profile_versions = vec![version];
        profile.compliance_source_mode = ComplianceSourceMode::CorVersioned;
        // Confirmed on the device, without the plan that its pages ask for.
        let data = serde_json::to_string(&profile)?;
        db.conn
            .execute("UPDATE profiles SET data_json = ?1", [data])?;
        let profile = db.save_profile(db.get_profile(HEAD)?.unwrap())?;
        let proposed = form_suggestions_for_profile_year(&profile, 2026);
        assert!((proposed.iter()).any(|form| form.active && form.form_code == "2551Q"));
        Ok(())
    });
    assert!(two.forms(2026).is_empty(), "proposed, and not chosen");

    one.set_forms(2026, &["1701Q", "2551Q"]);
    one.meet().await;
    one.set_forms(2026, &["1701Q"]);
    one.meet().await;
    two.meet().await;
    one.meet().await;
    for device in [&one, &two] {
        assert_eq!(device.forms(2026), ["1701Q"]);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_device_that_missed_the_stop_keeps_its_own_when_another_one_wrote_first() {
    let (_server, one, two) = two_devices().await;
    one.set_forms(2026, &["1701Q", "2551Q"]);
    one.set_facts(
        HEAD,
        2026,
        json!({"eopt_tier": "Small", "atc_codes": ["WI010"]}),
    );
    one.meet().await;
    two.meet().await;
    one.account.keep_returns_online(false).await.unwrap();
    one.account.keep_years_online(true).await.unwrap();
    one.set_forms(2026, &["1701Q"]);
    one.set_facts(HEAD, 2026, json!({"atc_codes": null}));
    one.meet().await;
    one.meet().await;
    two.meet().await;
    one.meet().await;
    for device in [&one, &two] {
        assert_eq!(device.forms(2026), ["1701Q", "2551Q"]);
        assert_eq!(device.facts(2026).eopt_tier, Some(EoptTier::Small));
        assert_eq!(device.facts(2026).atc_codes, ["WI010"]);
        assert!(!device.is_open() && !device.due());
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_choice_that_a_return_carries_is_said_again_after_a_new_yes() {
    let (_server, one, two) = two_devices().await;
    let choice = |election: &str| json!({"tax_classification": "SelfEmployed", "income_tax_election": election});
    one.set_facts(HEAD, 2026, choice("EightPercent"));
    one.meet().await;
    two.meet().await;
    one.write(1, 1.0);
    let carries = ("annual_income_tax_election", json!("eight_percent"));
    one.set(1, &[carries, ("status", json!("Queued"))]);
    for _ in 0..2 {
        // The new yes begins with the list of the device that has another choice.
        two.set_facts(HEAD, 2026, choice("GraduatedOsd"));
        two.meet().await;
        one.meet().await;
        two.meet().await;
        for device in [&one, &two] {
            let chosen = device.facts(2026).income_tax_election;
            assert_eq!(chosen, Some(IncomeTaxElection::EightPercent));
        }
        one.account.keep_returns_online(false).await.unwrap();
        one.meet().await;
        one.account.keep_years_online(true).await.unwrap();
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_filed_return_keeps_its_choice_and_its_facts() {
    let (_server, one, two) = two_devices().await;
    let choice = |election: &str| {
        json!({"tax_classification": "SelfEmployed", "income_tax_election": election,
               "eopt_tier": "Small"})
    };
    one.set_facts(HEAD, 2026, choice("EightPercent"));
    one.write(1, 1.0);
    one.set(1, &[("annual_income_tax_election", json!("eight_percent"))]);
    one.file(1);
    let filed = one
        .read(1)
        .map(|draft| serde_json::to_value(draft).unwrap());
    two.set_facts(HEAD, 2026, choice("GraduatedOsd"));
    two.set_facts(HEAD, 2026, json!({"eopt_tier": "Micro"}));
    two.meet().await;

    // At the first meeting: the account takes the choice of the filed return.
    one.meet().await;
    assert_eq!(
        one.facts(2026).income_tax_election,
        Some(IncomeTaxElection::EightPercent)
    );
    two.meet().await;
    assert_eq!(
        two.facts(2026).income_tax_election,
        Some(IncomeTaxElection::EightPercent)
    );
    // Another fact changes for the year, and nothing in the filed return.
    two.set_facts(HEAD, 2026, json!({"eopt_tier": "Large"}));
    two.sync().await;
    one.meet().await;
    let after = one
        .read(1)
        .map(|draft| serde_json::to_value(draft).unwrap());
    assert_eq!(after, filed);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_choice_changed_elsewhere_does_not_reach_a_device_whose_queued_return_carries_it() {
    let (_server, one, two) = two_devices().await;
    let choice = |election: &str| json!({"tax_classification": "SelfEmployed", "income_tax_election": election});
    one.set_facts(HEAD, 2026, choice("EightPercent"));
    one.meet().await;
    two.meet().await;
    // Its return waits to be sent, and is not on the other device yet.
    one.write(1, 1.0);
    let carries = ("annual_income_tax_election", json!("eight_percent"));
    one.set(1, &[carries, ("status", json!("Queued"))]);
    two.set_facts(HEAD, 2026, choice("GraduatedOsd"));
    two.meet().await;
    one.meet().await;
    two.meet().await;
    for device in [&one, &two] {
        let chosen = device.facts(2026).income_tax_election;
        assert_eq!(chosen, Some(IncomeTaxElection::EightPercent));
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_person_picks_the_facts_of_a_year_and_both_devices_have_them() {
    for keep_here in [true, false] {
        let (_server, one, two) = two_devices().await;
        one.set_facts(
            HEAD,
            2026,
            json!({"eopt_tier": "Small", "atc_codes": ["WI010"]}),
        );
        one.meet().await;
        two.meet().await;
        one.set_facts(HEAD, 2026, json!({"eopt_tier": "Micro"}));
        two.set_facts(HEAD, 2026, json!({"eopt_tier": "Large"}));
        one.meet().await;
        two.meet().await;
        let differ = two.with(|db| db.years_that_differ(SCOPE));
        let [of] = differ.as_slice() else {
            panic!("one year: {differ:?}")
        };
        assert_eq!((of.tin.as_str(), of.year), (HEAD, 2026));
        assert_eq!(of.facts, [(Fact::EoptTier, false)]);
        assert_eq!(of.here.eopt_tier, Some(EoptTier::Large));
        assert_eq!(of.other.eopt_tier, Some(EoptTier::Micro));
        assert!(one.with(|db| db.years_that_differ(SCOPE)).is_empty());

        // An answer to what is no longer so changes nothing.
        let old = of.version - 1;
        assert!(!two.with(|db| db.settle_year(SCOPE, &of.tin, 2026, old, keep_here)));
        assert!(two.with(|db| db.settle_year(SCOPE, &of.tin, 2026, of.version, keep_here)));
        assert!(two.with(|db| db.years_that_differ(SCOPE)).is_empty());
        assert_eq!(two.due(), keep_here, "only what stays here has to go");
        two.sync().await;
        one.meet().await;
        two.meet().await;
        let picked = if keep_here {
            EoptTier::Large
        } else {
            EoptTier::Micro
        };
        for device in [&one, &two] {
            assert_eq!(device.facts(2026).eopt_tier.as_ref(), Some(&picked));
            assert_eq!(device.facts(2026).atc_codes, ["WI010"]);
            assert!(!device.is_open() && !device.due());
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_other_answer_does_not_replace_the_choice_a_queued_return_carries() {
    let (_server, one, two) = two_devices().await;
    let choice = |election: &str| json!({"tax_classification": "SelfEmployed", "income_tax_election": election});
    one.set_facts(HEAD, 2026, choice("EightPercent"));
    one.meet().await;
    two.meet().await;
    one.write(1, 1.0);
    let carries = ("annual_income_tax_election", json!("eight_percent"));
    one.set(1, &[carries, ("status", json!("Queued"))]);
    // The other device changes it twice: the first time it is put back.
    for _ in 0..2 {
        two.set_facts(HEAD, 2026, choice("GraduatedUnspecified"));
        two.meet().await;
        one.meet().await;
        two.meet().await;
    }
    let differ = one.with(|db| db.years_that_differ(SCOPE)).remove(0);
    assert_eq!(differ.facts, [(Fact::IncomeTaxElection, true)]);
    assert!(one.with(|db| db.settle_year(SCOPE, HEAD, 2026, differ.version, false)));
    one.sync().await;
    two.meet().await;
    for device in [&one, &two] {
        let chosen = device.facts(2026).income_tax_election;
        assert_eq!(chosen, Some(IncomeTaxElection::EightPercent));
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_branch_has_its_own_facts_and_those_of_its_head_office() {
    let (server, one, two) = two_devices().await;
    server.add_tin(EMAIL, BRANCH, TinState::Approved);
    for device in [&one, &two] {
        let db = device.db.lock().unwrap();
        let branch = crate::tax_profile::NewBranch {
            branch_code: "00001".into(),
            name: "Branch".into(),
            fields: Default::default(),
        };
        db.create_branch(TIN, branch).unwrap();
    }
    one.set_facts(HEAD, 2026, json!({"eopt_tier": "Small"}));
    one.set_facts(BRANCH, 2026, json!({"line_of_business": "Bakery"}));
    one.meet().await;
    two.meet().await;
    let db = two.db.lock().unwrap();
    let facts = db.effective_year_facts(BRANCH, 2026).unwrap().facts;
    assert_eq!(facts.eopt_tier, Some(EoptTier::Small));
    assert_eq!(facts.line_of_business.as_deref(), Some("Bakery"));
}
