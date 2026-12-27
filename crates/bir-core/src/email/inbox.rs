//! One mailbox shared by several taxpayer profiles: which app passwords read it, and whether it is worth checking.

use crate::db::Database;
use crate::profile::{TaxpayerProfile, inbox_emails_match};

/// Which profile to authenticate as, and whether any sibling still has a
/// Submitted draft the poller should keep waiting on.
#[derive(Debug, Clone)]
pub struct EmailPollPlan {
    pub auth_profile: Option<TaxpayerProfile>,
    /// A return on this inbox waits for the BIR's email (sent within the search window): the inbox is worth checking.
    pub still_pending: bool,
    /// A return on this inbox was sent before the window and is still Submitted: no longer looked for.
    pub past_window: bool,
    pub matching_tins: Vec<String>,
}

/// The profile whose app password is tried first for `inbox_email`.
pub fn resolve_inbox_fetch_profile(
    db: &Database,
    inbox_email: &str,
) -> Result<Option<TaxpayerProfile>, crate::db::DbError> {
    Ok(resolve_inbox_fetch_profiles(db, inbox_email)?
        .into_iter()
        .next())
}

/// Every credential the check may try for `inbox_email`, in order. App passwords are per-profile:
/// the most recently verified exact credential first, then the others.
pub(crate) fn resolve_inbox_fetch_profiles(
    db: &Database,
    inbox_email: &str,
) -> Result<Vec<TaxpayerProfile>, crate::db::DbError> {
    let profiles = db.list_profiles()?;
    Ok(ordered_app_password_profiles(&profiles, inbox_email)
        .into_iter()
        .cloned()
        .collect())
}

/// Every verified app-password profile on `inbox_email`, in the order the check tries them.
/// Verification is per mailbox and host: an unverified secret or another host is never tried.
fn ordered_app_password_profiles<'a>(
    profiles: &'a [TaxpayerProfile],
    inbox_email: &str,
) -> Vec<&'a TaxpayerProfile> {
    let host_port = |profile: &TaxpayerProfile| {
        (
            profile
                .imap_host
                .as_deref()
                .unwrap_or("imap.gmail.com")
                .trim()
                .to_ascii_lowercase(),
            profile.imap_port.unwrap_or(993),
        )
    };
    let mut candidates: Vec<(usize, &TaxpayerProfile)> = profiles
        .iter()
        .enumerate()
        .filter(|(_, profile)| inbox_emails_match(profile.inbox_email(), inbox_email))
        .filter(|(_, profile)| {
            profile.email_tracking_enabled && profile.has_verified_imap_app_password()
        })
        .collect();
    candidates.sort_by(|(left_index, left), (right_index, right)| {
        right
            .imap_app_password_verified_at
            .as_deref()
            .cmp(&left.imap_app_password_verified_at.as_deref())
            .then_with(|| left_index.cmp(right_index))
    });
    if let Some((_, first)) = candidates.first() {
        let selected_host_port = host_port(first);
        candidates.retain(|(_, profile)| host_port(profile) == selected_host_port);
    }
    candidates.into_iter().map(|(_, profile)| profile).collect()
}

/// Decide whether the cron job should keep running, and which credentials
/// to use. Confirmation matching itself is TIN/form/period from the receipt,
/// so Jane is confirmed even when Juan's app password reads the inbox.
pub fn plan_email_poll_for_address(
    db: &Database,
    email_address: &str,
    now: chrono::DateTime<chrono::Utc>,
) -> EmailPollPlan {
    plan_email_poll_for_address_scoped(db, email_address, now, None)
}

/// The same plan with the listed TINs and waiting state limited to one TIN
/// root. Credential choice still uses every profile sharing the inbox: one
/// sibling's app password can read mail that confirms another sibling's return.
pub fn plan_email_poll_for_address_scoped(
    db: &Database,
    email_address: &str,
    now: chrono::DateTime<chrono::Utc>,
    visible_tin_root: Option<&str>,
) -> EmailPollPlan {
    let profiles = db.list_profiles().unwrap_or_default();
    let mut matching_tins = Vec::new();
    let mut still_pending = false;
    let mut past_window = false;
    let mut matching_profiles = Vec::new();

    for profile in profiles {
        if !inbox_emails_match(profile.inbox_email(), email_address) {
            continue;
        }
        let visible = visible_tin_root.is_none_or(|root| profile.tin.full().starts_with(root));
        if visible {
            matching_tins.push(profile.tin.full());
            // A dry run waits for no email: only a real send keeps the poll on.
            if db
                .has_return_awaiting_bir_email(&profile.tin.full(), now)
                .unwrap_or(false)
            {
                still_pending = true;
            }
            if db
                .has_return_past_bir_email_window(&profile.tin.full(), now)
                .unwrap_or(false)
            {
                past_window = true;
            }
        }
        matching_profiles.push(profile);
    }

    let auth_profile = ordered_app_password_profiles(&matching_profiles, email_address)
        .first()
        .map(|profile| (*profile).clone());

    EmailPollPlan {
        auth_profile,
        still_pending,
        past_window,
        matching_tins,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{Database, ReceiptConfirmationOutcome};
    use crate::filing_queue::mandatory_lab_1601c_draft;
    use crate::forms::FilingStatus;
    use crate::forms::form_1601c::Form1601CDraft;
    use crate::profile::TaxpayerProfile;
    use crate::receipt::BirReceiptConfirmation;

    const SHARED_INBOX: &str = "filer@example.com";

    fn profile(seg1: &str, name: &str) -> TaxpayerProfile {
        let mut profile: TaxpayerProfile = serde_json::from_value(serde_json::json!({
            "id": null,
            "full_name": name,
            "tin": { "segment1": seg1, "segment2": "000", "segment3": "000", "branch": "00000" },
            "rdo_code": "018",
            "line_of_business": "Retail",
            "registered_address": "Manila",
            "zip_code": "1000",
            "phone": "09170000000",
            "email": SHARED_INBOX,
            "default_form_type": "1601Cv2018",
            "taxpayer_type": "Individual",
            "business_start_date": "2020-01-01"
        }))
        .expect("shared-inbox fixture must deserialize");
        profile.email_tracking_enabled = true;
        profile.imap_email = Some(SHARED_INBOX.to_string());
        profile
    }

    fn save(db: &Database, profile: TaxpayerProfile) -> TaxpayerProfile {
        db.save_profile(profile).expect("profile saves")
    }

    fn mark_receipt_mailbox(db: &Database, receipt: &crate::db::SubmissionReceipt) {
        db.save_receipt_mail_message(
            receipt.id.unwrap(),
            123,
            receipt.id.unwrap() as u32,
            SHARED_INBOX,
        )
        .unwrap();
    }

    fn app_password_profile(
        seg1: &str,
        name: &str,
        password: &str,
        host: &str,
        verified_at: Option<&str>,
    ) -> TaxpayerProfile {
        let mut profile = profile(seg1, name);
        profile.imap_app_password = Some(password.to_string());
        profile.imap_host = Some(host.to_string());
        profile.imap_port = Some(993);
        if let Some(at) = verified_at {
            let key = profile.ensure_imap_app_password_credential_key().unwrap();
            let at = chrono::DateTime::parse_from_rfc3339(at)
                .unwrap()
                .with_timezone(&chrono::Utc);
            profile.mark_imap_app_password_verified(&key, at);
        }
        profile
    }

    /// #611: the newest credential Verify proved for this mailbox and host is the one the check uses first,
    /// even when an earlier profile still holds its replaced password.
    #[test]
    fn the_most_recently_verified_app_password_for_the_mailbox_and_host_wins() {
        let replaced = app_password_profile(
            "111",
            "Alejandro",
            "replaced-fixture-password",
            "imap.example.test",
            Some("2026-01-01T00:00:00Z"),
        );
        let replacement = app_password_profile(
            "222",
            "Jane",
            "replacement-fixture-password",
            "imap.example.test",
            Some("2026-01-02T00:00:00Z"),
        );
        let candidates = [replaced, replacement];
        let selected = ordered_app_password_profiles(&candidates, SHARED_INBOX)
            .first()
            .copied()
            .expect("a verified app-password credential");
        assert_eq!(selected.full_name, "Jane");
    }

    /// Review of #611: only a verified credential for the selected mailbox and host is used;
    /// tracking-off, unverified, and other-host credentials are never fallback material.
    #[test]
    fn unverified_tracking_off_and_other_host_app_passwords_are_not_used() {
        let mut verified = app_password_profile(
            "111",
            "Alejandro",
            "verified-fixture-password",
            "imap.one.test",
            Some("2026-01-02T00:00:00Z"),
        );
        verified.email_tracking_enabled = true;
        let mut tracking_off = verified.clone();
        tracking_off.tin.segment1 = "222".to_string();
        tracking_off.email_tracking_enabled = false;
        let other_host = app_password_profile(
            "333",
            "Other",
            "other-host-fixture-password",
            "imap.two.test",
            Some("2026-01-01T00:00:00Z"),
        );
        let unverified = app_password_profile(
            "444",
            "Unverified",
            "unverified-fixture-password",
            "imap.one.test",
            None,
        );
        let candidates = [tracking_off, other_host, unverified, verified.clone()];
        let selected: Vec<&TaxpayerProfile> =
            ordered_app_password_profiles(&candidates, SHARED_INBOX);
        assert_eq!(selected.len(), 1);
        assert_eq!(selected[0].full_name, verified.full_name);
    }

    /// With no verified app password, there is no credential to try:
    /// the stored-but-untested password is not fallback material.
    #[test]
    fn an_unverified_app_password_is_not_a_poll_credential() {
        let db = Database::open_ephemeral().unwrap();
        save(
            &db,
            app_password_profile(
                "111",
                "Alejandro",
                "unverified-fixture-password",
                "imap.example.test",
                None,
            ),
        );
        assert!(
            resolve_inbox_fetch_profiles(&db, SHARED_INBOX)
                .unwrap()
                .is_empty()
        );
    }

    /// #611: the poll plan itself uses Jane's verified replacement; Alejandro's replaced password does not
    /// win merely because his profile is first.
    #[test]
    fn the_poll_plan_uses_the_verified_replacement_on_one_profile() {
        let db = Database::open_ephemeral().unwrap();
        save(
            &db,
            app_password_profile(
                "111",
                "Alejandro",
                "replaced-fixture-password",
                "imap.example.test",
                Some("2026-01-01T00:00:00Z"),
            ),
        );
        save(
            &db,
            app_password_profile(
                "222",
                "Jane",
                "replacement-fixture-password",
                "imap.example.test",
                Some("2026-01-02T00:00:00Z"),
            ),
        );
        let plan = plan_email_poll_for_address(&db, SHARED_INBOX, chrono::Utc::now());
        let auth = plan.auth_profile.expect("an app-password credential");
        assert_eq!(auth.full_name, "Jane");
        assert!(auth.has_verified_imap_app_password());
    }

    /// #611: verification is for the exact mailbox/host/port/password. Changing any of them
    /// makes the stored verification inapplicable.
    #[test]
    fn verification_is_bound_to_the_exact_host_port_and_password() {
        let mut profile = app_password_profile(
            "111",
            "Alejandro",
            "fixture-password",
            "imap.one.test",
            Some("2026-01-01T00:00:00Z"),
        );
        assert!(profile.has_verified_imap_app_password());
        let original = profile.clone();
        profile.imap_host = Some("imap.two.test".to_string());
        profile.sync_imap_app_password_credential_identity(Some(&original));
        assert!(!profile.has_verified_imap_app_password());
        profile = original.clone();
        profile.imap_port = Some(995);
        profile.sync_imap_app_password_credential_identity(Some(&original));
        assert!(!profile.has_verified_imap_app_password());
        profile = original.clone();
        profile.imap_app_password = Some("other-fixture-password".to_string());
        profile.sync_imap_app_password_credential_identity(Some(&original));
        assert!(!profile.has_verified_imap_app_password());
    }

    /// A lab 1601C of `year`/`month` sent by the worker's own path (for real unless `dry_run`), then given the send
    /// time `sent`, an RFC 3339 time.
    fn sent_1601c(db: &Database, year: u16, month: u8, sent: &str, dry_run: bool) {
        let draft = crate::filing_queue::mandatory_lab_1601c_draft_for(year, month);
        let tin = draft.tin.clone();
        submit_lab_1601c_as(db, draft, dry_run);
        db.set_sent_at_for_tests(&tin, Some(sent));
    }

    fn at(time: &str) -> chrono::DateTime<chrono::Utc> {
        chrono::DateTime::parse_from_rfc3339(time)
            .expect("an RFC 3339 time")
            .with_timezone(&chrono::Utc)
    }

    /// Waiting for the BIR's email goes by the return's own state and send time, never the calendar year: the
    /// taxable year of a December monthly, a fourth quarter or an annual return is last year when it is sent.
    #[test]
    fn a_return_waits_for_its_email_across_the_new_year() {
        let tin = crate::filing_queue::mandatory_lab_1601c_profile()
            .tin
            .full();
        let cases = [
            // (what, taxable year, month, sent, polled)
            (
                "sent 29 December, polled 2 January",
                2025,
                12,
                "2025-12-29T15:00:00+08:00",
                "2026-01-02T01:00:00Z",
            ),
            (
                "a December return sent in January",
                2025,
                12,
                "2026-01-08T10:00:00+08:00",
                "2026-01-10T01:00:00Z",
            ),
            (
                "last year's return sent in April",
                2025,
                12,
                "2026-04-14T09:00:00+08:00",
                "2026-04-20T01:00:00Z",
            ),
        ];
        for (what, year, month, sent, polled) in cases {
            let db = Database::open_ephemeral().unwrap();
            sent_1601c(&db, year, month, sent, false);
            assert!(
                db.has_return_awaiting_bir_email(&tin, at(polled)).unwrap(),
                "{what}: still waiting"
            );
            assert!(
                !db.has_return_past_bir_email_window(&tin, at(polled))
                    .unwrap(),
                "{what}: not past the window"
            );
        }
    }

    /// Past the inbox search's window a return is no longer waited for (the search could not find its email), and it
    /// says so: still Submitted, past the window. A dry run is never waited for.
    #[test]
    fn a_return_past_the_window_is_no_longer_waited_for_and_a_dry_run_never_is() {
        let tin = crate::filing_queue::mandatory_lab_1601c_profile()
            .tin
            .full();
        let db = Database::open_ephemeral().unwrap();
        sent_1601c(&db, 2025, 12, "2026-12-29T15:00:00+08:00", false);
        let window = crate::email::BIR_EMAIL_WINDOW_DAYS;
        let last_day = at("2026-12-29T07:00:00Z") + chrono::Duration::days(window);
        assert!(db.has_return_awaiting_bir_email(&tin, last_day).unwrap());
        let after = last_day + chrono::Duration::days(1);
        assert!(!db.has_return_awaiting_bir_email(&tin, after).unwrap());
        assert!(db.has_return_past_bir_email_window(&tin, after).unwrap());

        let dry = Database::open_ephemeral().unwrap();
        sent_1601c(&dry, 2025, 12, "2026-12-29T15:00:00+08:00", true);
        for polled in ["2027-01-02T01:00:00Z", "2027-03-01T01:00:00Z"] {
            assert!(!dry.has_return_awaiting_bir_email(&tin, at(polled)).unwrap());
            assert!(
                !dry.has_return_past_bir_email_window(&tin, at(polled))
                    .unwrap()
            );
        }
    }

    /// The poll's plan reads the same rule: the inbox is worth checking on 2 January for a return sent on 29 December.
    #[test]
    fn the_poll_plan_checks_the_inbox_across_the_new_year() {
        let db = Database::open_ephemeral().unwrap();
        let mut juan = crate::filing_queue::mandatory_lab_1601c_profile();
        juan.imap_email = Some(SHARED_INBOX.to_string());
        save(&db, juan);
        sent_1601c(&db, 2025, 12, "2026-12-29T15:00:00+08:00", false);
        let plan = plan_email_poll_for_address(&db, SHARED_INBOX, at("2027-01-02T01:00:00Z"));
        assert!(plan.still_pending);
        assert!(!plan.past_window);
        let later = plan_email_poll_for_address(&db, SHARED_INBOX, at("2027-02-15T01:00:00Z"));
        assert!(!later.still_pending);
        assert!(later.past_window);
    }

    fn submit_lab_1601c(db: &Database, queued: Form1601CDraft) -> Form1601CDraft {
        submit_lab_1601c_as(db, queued, false)
    }

    /// The lab 1601C sent by the worker: for real, or only simulated (`dry_run`).
    fn submit_lab_1601c_as(
        db: &Database,
        mut queued: Form1601CDraft,
        dry_run: bool,
    ) -> Form1601CDraft {
        queued.transition_to_queued().unwrap();
        db.save_queued_1601c_draft(&queued).unwrap();
        let fingerprint = queued.queued_submission_fingerprint.clone();
        let retry = queued.next_retry_at.clone();
        let claim = db
            .claim_queued_1601c_submission(
                &queued.tin,
                queued.taxable_year,
                queued.month,
                &fingerprint,
                &retry,
                0,
            )
            .unwrap();
        let crate::db::Claim1601CSubmissionResult::Claimed { mut draft, token } = claim else {
            panic!("expected claim");
        };
        let filename = queued.default_submission_filename();
        draft.transition_to_submitted(filename, dry_run);
        db.finish_claimed_1601c_submission(&draft, &token).unwrap();
        db.get_1601c_draft(&queued.tin, queued.taxable_year, queued.month)
            .unwrap()
            .unwrap()
    }

    fn save_verified_receipt(
        db: &Database,
        confirmation: &BirReceiptConfirmation,
    ) -> crate::db::SubmissionReceipt {
        db.save_submission_receipt_with_email_date_and_authentication(
            confirmation,
            None,
            Some(&crate::receipt_auth::verified_bir_authentication_for_tests()),
        )
        .unwrap()
        .0
    }

    #[test]
    fn receipt_confirms_jane_when_juan_reads_the_inbox() {
        let db = Database::open_in_memory_for_tests().expect("in-memory db");
        let mut juan = profile("000", "Juan");
        save(&db, juan);
        db.verify_mailbox_for_tests(SHARED_INBOX);

        let mut jane = crate::filing_queue::mandatory_lab_1601c_profile();
        jane.tin.branch = "00001".to_string();
        jane.full_name = "Jane".to_string();
        jane.email = SHARED_INBOX.to_string();
        jane.imap_email = Some(SHARED_INBOX.to_string());
        jane.email_tracking_enabled = true;
        save(&db, jane);

        let mut queued = mandatory_lab_1601c_draft();
        queued.tin = "00000000000001".to_string();
        let submitted = submit_lab_1601c(&db, queued);
        assert_eq!(submitted.status, FilingStatus::Submitted);

        let plan = plan_email_poll_for_address(&db, SHARED_INBOX, chrono::Utc::now());
        let auth = plan.auth_profile.expect("Juan's app password");
        assert_eq!(auth.full_name, "Juan");
        assert!(
            plan.still_pending,
            "Jane's Submitted 1601-C must keep the inbox poller running"
        );
        assert!(
            plan.matching_tins.iter().any(|tin| tin == "00000000000001"),
            "Jane must stay in the inbox set so her Submitted draft is polled"
        );

        let confirmation = BirReceiptConfirmation {
            filename: "00000000000001-1601Cv2018-092026.xml".to_string(),
            date_received: chrono::NaiveDate::from_ymd_opt(2099, 12, 31).unwrap(),
            time_received: chrono::NaiveTime::from_hms_opt(15, 0, 0).unwrap(),
            source_from: Some("ebirforms-noreply@bir.gov.ph".to_string()),
            raw_text: "test".to_string(),
            raw_html: None,
        };
        let saved = save_verified_receipt(&db, &confirmation);
        mark_receipt_mailbox(&db, &saved);
        assert_eq!(
            db.confirm_submission_from_receipt(&saved).unwrap(),
            ReceiptConfirmationOutcome::Confirmed
        );
        let confirmed = db
            .get_1601c_draft("00000000000001", submitted.taxable_year, submitted.month)
            .unwrap()
            .unwrap();
        assert_eq!(confirmed.status, FilingStatus::Confirmed);
    }

    /// A dry run reached nobody: it keeps no inbox poll running, and a BIR
    /// email naming its file is Ignored (as one with no return is), while the
    /// same month's real send of the sibling branch is confirmed.
    #[test]
    fn a_bir_email_never_confirms_a_dry_run_and_a_dry_run_waits_for_no_email() {
        let db = Database::open_in_memory_for_tests().expect("in-memory db");
        let mut juan = profile("000", "Juan");
        save(&db, juan);
        db.verify_mailbox_for_tests(SHARED_INBOX);
        let mut jane = crate::filing_queue::mandatory_lab_1601c_profile();
        jane.tin.branch = "00001".to_string();
        jane.full_name = "Jane".to_string();
        jane.email = SHARED_INBOX.to_string();
        jane.imap_email = Some(SHARED_INBOX.to_string());
        jane.email_tracking_enabled = true;
        save(&db, jane);

        // Jane's September 1601C was only a dry run.
        let mut queued = mandatory_lab_1601c_draft();
        queued.tin = "00000000000001".to_string();
        let dry = submit_lab_1601c_as(&db, queued, true);
        assert_eq!(dry.status, FilingStatus::Submitted);
        assert!(dry.submitted_dry_run);
        assert!(
            !plan_email_poll_for_address(&db, SHARED_INBOX, chrono::Utc::now()).still_pending,
            "a dry run waits for no BIR email"
        );
        let email = |tin: &str| BirReceiptConfirmation {
            filename: format!("{tin}-1601Cv2018-092026.xml"),
            date_received: chrono::NaiveDate::from_ymd_opt(2099, 12, 31).unwrap(),
            time_received: chrono::NaiveTime::from_hms_opt(15, 0, 0).unwrap(),
            source_from: Some("ebirforms-noreply@bir.gov.ph".to_string()),
            raw_text: "test".to_string(),
            raw_html: None,
        };
        let saved = save_verified_receipt(&db, &email("00000000000001"));
        mark_receipt_mailbox(&db, &saved);
        assert_eq!(
            db.confirm_submission_from_receipt(&saved).unwrap(),
            ReceiptConfirmationOutcome::Ignored
        );
        let still = db
            .get_1601c_draft("00000000000001", dry.taxable_year, dry.month)
            .unwrap()
            .unwrap();
        assert_eq!(still.status, FilingStatus::Submitted);
        assert_eq!(still.receipt_id, None);
        // The receipt is kept, unmatched, as any receipt with no return is.
        assert!(
            db.get_submission_receipt_by_id(saved.id.unwrap())
                .unwrap()
                .is_some()
        );

        // Juan's head office sent the same month for real: that one is confirmed.
        let real = submit_lab_1601c(&db, mandatory_lab_1601c_draft());
        assert!(!real.submitted_dry_run);
        assert!(plan_email_poll_for_address(&db, SHARED_INBOX, chrono::Utc::now()).still_pending);
        let saved = save_verified_receipt(&db, &email(&real.tin));
        mark_receipt_mailbox(&db, &saved);
        assert_eq!(
            db.confirm_submission_from_receipt(&saved).unwrap(),
            ReceiptConfirmationOutcome::Confirmed
        );
        let dry_after = db
            .get_1601c_draft("00000000000001", dry.taxable_year, dry.month)
            .unwrap()
            .unwrap();
        assert_eq!(dry_after.status, FilingStatus::Submitted);
    }
}
