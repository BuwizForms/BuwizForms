//! Made-up people only. Each step says whether the released version took it.
use super::{BRANCH, FIRM, HEAD, KEY, R, SERVER};
use bir_core::db::{AccountConfirmationFeedState, AlertAction, AlertSeverity, Database, Job, LegacyFiledReturn, Submission};
use bir_core::forms::form_2551q::Item13Election;
use bir_core::forms::{FilingStatus, Form1601CDraft, Form2551QDraft, FormSetSource, PerYearFormsSet};
use bir_core::profile::{TaxpayerProfile, TaxpayerType};
use bir_core::receipt::BirReceiptConfirmation;
use bir_core::tax_profile::{BranchFacts, BranchField, FieldSetting, NewBranch, NewTaxpayer, YearFactsPatch};
use serde_json::json;
use std::collections::BTreeMap;

fn step(refused: &mut u32, name: &str, work: impl FnOnce() -> R) {
    match work() {
        Ok(()) => println!("  written: {name}"),
        Err(e) => { *refused += 1; println!("  NOT WRITTEN: {name}: {e}"); }
    }
}
fn office(address: &str, zip: &str, email: &str) -> BranchFacts {
    BranchFacts { rdo_code: "039".into(), registered_address: address.into(), zip_code: zip.into(), phone: "0281234567".into(), email: email.into() }
}
fn person(db: &Database, tin: &str) -> R<TaxpayerProfile> {
    let mut p = db.get_profile(tin)?.ok_or("no profile")?;
    p.ensure_profile_version_ledger();
    Ok(p)
}
fn sales(db: &Database, tin: &str, year: u16, quarter: u8, amount: f64) -> R<Form2551QDraft> {
    let mut d = Form2551QDraft::new_from_effective_profile(&db.get_profile_for_year(tin, year)?.ok_or("no profile")?, year, quarter);
    d.schedule_1[0].taxable_amount = amount;
    if quarter == 1 { d.item_13_election = Item13Election::Graduated; }
    d.recompute(None);
    db.save_2551q_draft(&d)?;
    Ok(db.get_2551q_draft(tin, year, quarter)?.ok_or("the draft is not there")?)
}
fn queue(db: &Database, mut d: Form2551QDraft) -> R<Form2551QDraft> {
    d.transition_to_queued().map_err(|e| format!("{e:?}"))?;
    db.save_queued_2551q_draft_and_election(&d)?;
    Ok(db.get_2551q_draft(&d.tin, d.taxable_year, d.quarter)?.ok_or("gone")?)
}
fn send(db: &Database, year: u16, quarter: u8, amount: f64) -> R<Form2551QDraft> {
    let d = queue(db, sales(db, HEAD, year, quarter, amount)?)?;
    let name = d.default_submission_filename();
    Ok(bir_core::test_fixtures::stage_submitted_2551q_for_test(db, &d.tin, year, quarter, name, "made-up receipt".into(), format!("ticket-{year}-{quarter}"))?)
}
fn later() -> String { (chrono::Utc::now() + chrono::Duration::minutes(2)).to_rfc3339() }

macro_rules! drafts {
    ($refused:ident, $db:ident, $tin:expr, $year:expr, $($code:literal $module:ident $kind:ident ($($slot:expr)?) $q:expr;)*) => {$(
        step(&mut $refused, &format!("{} {}: draft of {}", $tin, $year, $code), || {
            let d = bir_core::forms::$module::$kind::new_from_profile(&person(&$db, $tin)?, $year $(, $slot)?);
            $db.save_form_draft($tin, $code, $year, $q, &FilingStatus::Draft, &d)?;
            Ok(())
        });
    )*};
}

pub fn write(path: &str) -> R {
    let db = Database::open(path)?;
    let mut no = 0u32;
    let day = |y, m, d| chrono::NaiveDate::from_ymd_opt(y, m, d);
    step(&mut no, "a person, head office", || {
        db.create_taxpayer(NewTaxpayer { tin_root: HEAD[..9].into(), name: "SAMPLE, MARIA TESTER".into(), taxpayer_type: TaxpayerType::Individual, birth_date: day(1980, 2, 29), head_office: office("1 Sample Street, Ñagtest, Manila", "1000", "maria@example.com") })?;
        Ok(())
    });
    step(&mut no, "her branch, its own address, the rest from the head office", || {
        db.create_branch(&HEAD[..9], NewBranch { branch_code: "00001".into(), name: "Sample Branch".into(), fields: BTreeMap::from([(BranchField::RegisteredAddress, FieldSetting::Override("2 Branch Road, Cebu".into())), (BranchField::ZipCode, FieldSetting::Override("6000".into()))]) })?;
        Ok(())
    });
    step(&mut no, "a company", || {
        db.create_taxpayer(NewTaxpayer { tin_root: FIRM[..9].into(), name: "Sample Trading Corp.".into(), taxpayer_type: TaxpayerType::Corporation, birth_date: None, head_office: office("3 Firm Avenue, Makati", "1200", "firm@example.com") })?;
        Ok(())
    });
    for (tin, year, forms) in [
        (HEAD, 2024u16, vec!["1701", "2551Q", "1701Q"]), (HEAD, 2025, vec!["1701", "1701Q", "2551Q", "1601C", "0619E"]), (HEAD, 2026, vec!["1701A", "1701Q", "2551Q", "1601C"]),
        (BRANCH, 2025, vec!["2551Q", "1601C"]), (BRANCH, 2026, vec!["2551Q"]), (FIRM, 2025, vec!["1702RT", "1702Q", "2550Q", "1601EQ"]), (FIRM, 2026, vec!["1702RT", "1702Q", "2550Q"]),
    ] {
        step(&mut no, &format!("{tin} {year}: its forms"), || { db.set_yearly_forms(tin, year, &forms)?; Ok(()) });
    }
    step(&mut no, "2025: 0619E taken out, 1601EQ added by hand", || { db.set_yearly_forms(HEAD, 2025, &["1701", "1701Q", "2551Q", "1601C", "1601EQ"])?; Ok(()) });
    step(&mut no, "2026 of the branch: every form taken out, then 2551Q and 0605 added", || { db.clear_yearly_forms(BRANCH, 2026)?; db.set_yearly_forms(BRANCH, 2026, &["2551Q", "0605"])?; Ok(()) });
    step(&mut no, "2023 with the forms of a registration paper", || { db.save_per_year_forms(HEAD, 2023, &PerYearFormsSet::from_codes(2023, ["1701", "2551Q"], FormSetSource::ReviewedCor))?; Ok(()) });
    step(&mut no, "2022 with no form", || { db.add_tax_year(HEAD, 2022, false)?; Ok(()) });
    for (tin, year, facts) in [
        (HEAD, 2024u16, json!({ "tax_classification": "SelfEmployed", "income_tax_election": "EightPercent", "eopt_tier": "Micro", "business_start_date": "2015-06-01", "line_of_business": "Sari-sari store" })),
        (HEAD, 2025, json!({ "tax_classification": "MixedIncome", "eopt_tier": "Small", "line_of_business": "Bakery & café", "atc_codes": ["PT010"] })),
        (HEAD, 2026, json!({ "tax_classification": "SelfEmployed", "eopt_tier": "Small", "line_of_business": null })),
        (BRANCH, 2026, json!({ "line_of_business": "Branch bakery", "is_government_withholding_entity": false, "business_start_date": "2024-01-15" })),
        (FIRM, 2025, json!({ "tax_classification": "Corporation", "eopt_tier": "Large", "is_government_withholding_entity": true, "atc_codes": ["WC158", "WC160"] })),
    ] {
        step(&mut no, &format!("{tin} {year}: its tax facts"), || { db.set_year_facts(tin, year, &YearFactsPatch::from_json(&facts)?)?; Ok(()) });
    }
    step(&mut no, "2551Q 2023 Q1: filed, confirmed, then opened again for an amendment", || {
        db.set_year_facts(HEAD, 2023, &YearFactsPatch::from_json(&json!({ "tax_classification": "SelfEmployed", "eopt_tier": "Small" }))?)?;
        let mut d = send(&db, 2023, 1, 90_000.0)?;
        d.transition_to_confirmed(later(), None, None); db.save_confirmed_2551q_draft(&d)?;
        let r = db.revert_2551q_for_amendment(HEAD, 2023, 1)?;
        if r.snapshot_id.is_none() { return Err("no copy of the filed return kept".into()); }
        Ok(())
    });
    step(&mut no, "2551Q 2025 Q1: filed, confirmed, paid", || {
        let mut d = send(&db, 2025, 1, 100_000.0)?;
        d.transition_to_confirmed(later(), None, None); db.save_confirmed_2551q_draft(&d)?;
        let mut d = db.get_2551q_draft(HEAD, 2025, 1)?.ok_or("gone")?;
        d.transition_to_paid(); db.save_paid_2551q_draft(&d)?; Ok(())
    });
    step(&mut no, "2551Q 2025 Q2: filed, confirmed", || {
        let mut d = send(&db, 2025, 2, 120_000.0)?;
        d.transition_to_confirmed(later(), None, None); db.save_confirmed_2551q_draft(&d)?; Ok(())
    });
    step(&mut no, "2551Q 2025 Q3: filed, waits for the BIR's mail", || { send(&db, 2025, 3, 130_000.0)?; Ok(()) });
    step(&mut no, "2551Q 2025 Q4: being sent when the app closed", || {
        let d = queue(&db, sales(&db, HEAD, 2025, 4, 140_000.0)?)?;
        match db.claim_queued_2551q_submission(HEAD, 2025, 4, &d.queued_submission_fingerprint, &d.next_retry_at, d.submission_attempts)? {
            bir_core::db::Claim2551QSubmissionResult::Claimed { token, .. } => { if !db.mark_claimed_2551q_put_started(HEAD, 2025, 4, &token)? { return Err("not marked".into()); } Ok(()) }
            _ => Err("not claimed".into()),
        }
    });
    step(&mut no, "2551Q 2026 Q1: queued", || { queue(&db, sales(&db, HEAD, 2026, 1, 111_111.11)?)?; Ok(()) });
    step(&mut no, "2551Q 2026 Q2: draft", || { sales(&db, HEAD, 2026, 2, 98_765.43)?; Ok(()) });
    step(&mut no, "2551Q 2026 Q3 of the branch: draft", || { sales(&db, BRANCH, 2026, 3, 5_000.5)?; Ok(()) });
    step(&mut no, "1601C June 2025: draft", || { db.save_1601c_draft(&Form1601CDraft::new_unanswered_from_profile(&person(&db, HEAD)?, 2025, 6))?; Ok(()) });
    step(&mut no, "1601C May 2025: queued", || {
        let mut d = Form1601CDraft::new_from_profile(&person(&db, HEAD)?, 2025, 5);
        db.save_1601c_draft(&d)?;
        d = db.get_1601c_draft(HEAD, 2025, 5)?.ok_or("gone")?;
        d.set_any_taxes_withheld(false);
        d.transition_to_queued().map_err(|e| format!("{e:?}"))?;
        db.save_queued_1601c_draft(&d)?; Ok(())
    });
    drafts!(no, db, HEAD, 2025,
        "1701Q" form_1701q Form1701QDraft (2) Some(2); "1701" form_1701 Form1701Draft (12) None;
        "1601EQ" form_1601eq Form1601EqDraft (1) Some(1); "0619E" form_0619e Form0619EDraft (7) Some(7); "2307" form_2307 Form2307Draft (1) Some(1); "0605" form_0605 Form0605Draft (1) Some(1););
    drafts!(no, db, HEAD, 2026, "1701A" form_1701a Form1701ADraft () None; "1706" form_1706 Form1706Draft (1) Some(1););
    drafts!(no, db, FIRM, 2025, "2550Q" form_2550q Form2550QDraft (4) Some(4); "1702Q" form_1702q Form1702qDraft (3) Some(3); "1604C" form_1604c Form1604cDraft () None;);
    step(&mut no, "two receipts of the BIR", || {
        for (q, body) in [(2, "Thank you <made up>"), (3, "Second made-up letter: ñ é €")] {
            let d = db.get_2551q_draft(HEAD, 2025, q)?.ok_or("no return")?;
            db.save_submission_receipt_with_email_date(&BirReceiptConfirmation { filename: d.default_submission_filename(), date_received: day(2025, 7, 10 + q as u32).unwrap(), time_received: chrono::NaiveTime::from_hms_opt(9, 30, 0).unwrap(), source_from: Some("ebirforms-noreply@bir.gov.ph".into()), raw_text: body.into(), raw_html: Some(format!("<p>{body}</p>")) }, Some("2025-07-12T01:30:00+00:00"))?;
        }
        Ok(())
    });
    step(&mut no, "where the reading of the letters stands", || {
        let mut s = AccountConfirmationFeedState::new(SERVER, KEY);
        s.newest_stored_at = Some(1_760_000_120); s.walk_in_progress = true; s.walk_cursor = Some("made-up-cursor".into()); s.walk_seen_cursors = vec!["one".into()];
        db.save_account_confirmation_feed_state(&s)?; Ok(())
    });
    step(&mut no, "the mails the receipts came in", || { db.save_receipt_mail_message(1, 123, 7, "maria@example.com")?; db.record_receipt_mail_skip(123, 8, "maria@example.com", "made up", Some(99))?; Ok(()) });
    step(&mut no, "a letter of the account's Mail", || {
        db.insert_account_confirmation(SERVER, KEY, &bir_submit_letter())?;
        db.change_account_mail(SERVER, KEY, |m| { m.on = true; m.walked = vec!["row-1".into()]; m.checked_at = Some(1_790_000_000); m.asked_at = Some(1_790_000_001); })?; Ok(())
    });
    step(&mut no, "a return of the old program", || {
        db.insert_legacy_filed_return(&LegacyFiledReturn { id: None, sha256: "ab".repeat(32), tin: HEAD.into(), form_identity: "1601Cv2018".into(), form_id: Some("1601Cv2018".into()), period: "062024".into(), amendment_version: Some(2), email_copy: None, encrypted: false, source_filename: "made-up-1601Cv2018-062024.xml".into(), raw_file: vec![0, 159, 146, 150, 255], fields_json: "{\"a\":\"1\"}".into(), imported_at: None })?; Ok(())
    });
    step(&mut no, "a template from a return, with a stop", || {
        db.snapshot_template_from_latest_return(HEAD, "1601C")?; Ok(())
    });
    step(&mut no, "a setup of her own", || { db.save_setup(HEAD, 2025, "My made-up setup")?; Ok(()) });
    step(&mut no, "settings", || { db.set_setting("proof_made_up", "ñ 1 = one")?; db.set_setting("proof_empty", "")?; Ok(()) });
    step(&mut no, "an old submission row", || { db.save_submission(Submission { id: None, tin: HEAD.into(), form_type: "2551Q".into(), period: "2023Q1".into(), status: "filed".into(), form_data: BTreeMap::from([("tax".to_string(), "300.00".to_string())]), submitted_at: Some("2023-04-20T00:00:00Z".into()), filename: Some("made-up.xml".into()), created_at: None, updated_at: None })?; Ok(()) });
    step(&mut no, "a job", || { db.save_job(Job { id: None, name: "Made-up job".into(), job_type: "Custom".into(), cron_expr: Some("0 0 1 1 *".into()), command: None, status: "Paused".into(), retries: 1, last_run_at: None, next_run_at: None, created_at: String::new(), output_log: Some("log".into()) })?; Ok(()) });
    step(&mut no, "an alert", || { db.record_alert(Some(HEAD), "proof_made_up", AlertSeverity::Warning, "Made up", "For the proof", AlertAction::None)?; Ok(()) });
    step(&mut no, "holidays", || { db.seed_official_holidays()?; Ok(()) });
    println!("steps not written: {no}");
    db.close()?;
    Ok(())
}

fn bir_submit_letter() -> bir_core::bir_submit::BirConfirmation {
    bir_core::bir_submit::BirConfirmation { id: "letter-1".into(), profile_id: "row-1".into(), tin: HEAD.into(), file_name: Some("made-up-letter.xml".into()), form_type: Some("2551Qv2018".into()), period: Some("2025Q3".into()), bir_received_at: Some(1_760_000_000), received_at: 1_760_000_060, stored_at: 1_760_000_120, size_bytes: 1234, ticket: None, sent_through_share: false, access: Default::default(), test: false, is_new: true }
}
