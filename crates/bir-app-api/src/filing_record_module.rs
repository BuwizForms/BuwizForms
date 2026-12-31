//! The account's filing record on the screens: what another device or account
//! filed, the question before a return is queued that is on record, and the
//! person's word that a send never arrived.

use bir_core::db::Database;
use bir_core::filings::ReturnName;
use bir_core::forms::agent::AgentFormKind;
use bir_core::forms::form_1601c::Form1601CDraft;
use bir_core::forms::form_2551q::Form2551QDraft;
use bir_core::forms::queueable::QueueableForm;
use bir_core::forms::registry::find_form;
use gpui_shell::{HostArguments, HostError, HostModule, HostResult, HostValue};
use serde_json::{Value, json};

use crate::account_confirmations_module::current_scope;
use crate::bir_module::{to_json, with_database, with_reader};
use crate::tax_profile_module::{account_room_snapshot, account_submitter, on_account_thread};

pub const DECLARATIONS: &str = r#"
/** One return of a TIN that Buwiz has on record and that this device did not send. */
export interface AccountFiling {
    id: string;
    /** The form without its version: "1701Q". */
    form: string;
    form_name: string;
    /** As a file name writes it: "2026Q1", "062026", "2025", "03152026". */
    period: string;
    /** null when Buwiz does not know. */
    amended: boolean | null;
    /** "unknown": a state this app does not know. */
    state: "being_filed" | "maybe_filed" | "filed" | "confirmed" | "unknown";
    by: "you" | "owner" | "another_account";
    /** Unix seconds. */
    filed_at: number | null;
    /** The return came from the account that filed it, and its boxes are not what the BIR has: only the file is shown (boxes_of_filing). */
    file: boolean;
}
/** What was filed for one branch's TIN from another device or account, the newest change first; empty while Buwiz keeps no such record. */
export function list_account_filings(tin: string): AccountFiling[];
/** The person was told that the saved return is on record and queues it all the same. Said once, right before Queue. */
export function queue_although_on_record(form_code: string, draft: object): void;
/** The person says that a send that broke off ("maybe_filed") never reached the BIR. */
export function filing_not_arrived(id: string): Promise<void>;
"#;

pub fn register(module: HostModule) -> HostModule {
    module
        .function("list_account_filings", list_account_filings)
        .function("queue_although_on_record", queue_although_on_record)
        .async_function("filing_not_arrived", filing_not_arrived)
}

fn host_error(error: impl std::fmt::Display) -> HostError {
    HostError::new(error.to_string())
}

/// The name a draft is sent under, and its answer to "Amended Return?".
fn return_name(kind: AgentFormKind, draft: &Value) -> Option<(ReturnName, Option<bool>)> {
    let (file, amended) = match kind {
        AgentFormKind::Form1601C => {
            let typed: Form1601CDraft = serde_json::from_value(draft.clone()).ok()?;
            (typed.default_submission_filename(), Some(typed.is_amended))
        }
        AgentFormKind::Form2551Q => {
            let typed: Form2551QDraft = serde_json::from_value(draft.clone()).ok()?;
            (typed.default_submission_filename(), Some(typed.is_amended))
        }
        AgentFormKind::Queueable(queueable) => {
            bir_core::with_queueable_kind!(queueable, F => {
                let typed: F = serde_json::from_value(draft.clone()).ok()?;
                (typed.submission_filename(), typed.amended_on_record())
            })
        }
    };
    Some((ReturnName::of_file(&file)?, amended))
}

/// What the person is asked before `draft` is queued; `None` when Buwiz has
/// nothing on record of it, or keeps no record.
pub(crate) fn question(db: &Database, kind: AgentFormKind, draft: &Value) -> Option<String> {
    let scope = current_scope().ok().flatten()?;
    let (name, amended) = return_name(kind, draft)?;
    let now = chrono::Utc::now().timestamp();
    db.filing_question(&scope.server_url, &scope.account_key, &name, amended, now)
        .unwrap_or_else(|error| {
            tracing::warn!("the filing record could not be read: {error}");
            None
        })
}

fn queue_although_on_record(arguments: &HostArguments) -> HostResult {
    crate::account_gate::ensure_unlocked()?;
    let code = arguments.string(0)?;
    let kind =
        AgentFormKind::from_code(code).ok_or_else(|| host_error(format!("unknown form {code}")))?;
    let draft = to_json(arguments.value(1)?);
    let (name, _) = return_name(kind, &draft)
        .ok_or_else(|| host_error("this return has no name to be sent under yet"))?;
    with_database(|db| {
        db.send_although_on_record(&name).map_err(host_error)?;
        Ok(HostValue::Null)
    })
}

fn list_account_filings(arguments: &HostArguments) -> HostResult {
    let tin = bir_core::bir_submit::TinKey::parse(arguments.string(0)?)
        .map(|key| format!("{}{}", key.root(), key.branch()));
    let scope = current_scope()?;
    with_reader(|db| {
        let (Some(tin), Some(scope)) = (tin, scope) else {
            return Ok(crate::bir_module::json(json!([])));
        };
        let now = chrono::Utc::now().timestamp();
        let filings = db
            .account_filings(&scope.server_url, &scope.account_key, now)
            .map_err(host_error)?;
        let here = db.names_sent_here().map_err(host_error)?;
        let account = bir_core::db::AccountScope {
            server_url: &scope.server_url,
            account_key: &scope.account_key,
        };
        let waiting = db.waiting_returns(account).map_err(host_error)?;
        let has_file = |id: &str| {
            (waiting.iter()).any(|(of, why)| of == id && *why == bir_core::db::Waiting::HandedOver)
        };
        let rows: Vec<Value> = (filings.iter())
            .filter(|known| known.tin == tin)
            .filter(|known| {
                // A send that broke off is shown wherever it began: here the person can say that it never arrived.
                let name = ReturnName {
                    tin: known.tin.clone(),
                    form: known.filing.form.clone(),
                    period: known.filing.period.clone(),
                };
                known.filing.state == bir_core::bir_submit::FilingState::MaybeFiled
                    || !here.contains(&name)
            })
            .map(|known| {
                let filing = &known.filing;
                json!({
                    "id": filing.id,
                    "form": filing.form,
                    "form_name": find_form(&filing.form).map_or("", |form| form.title),
                    "period": filing.period,
                    "amended": filing.amended,
                    "state": filing.state.as_str(),
                    "by": filing.by.as_str(),
                    "filed_at": filing.filed_at,
                    "file": has_file(&filing.id),
                })
            })
            .collect();
        Ok(crate::bir_module::json(Value::Array(rows)))
    })
}

fn filing_not_arrived(
    arguments: &HostArguments,
) -> Result<impl std::future::Future<Output = HostResult> + Send + use<>, HostError> {
    let id = arguments.string(0)?.to_owned();
    let (snap, db) = account_room_snapshot()?;
    let submitter = account_submitter()?;
    on_account_thread(
        "filing-not-arrived",
        snap,
        async move {
            submitter.filing_not_arrived(&id).await?;
            // The list says so after one more read.
            bir_core::confirmation_sync::sync_account_confirmations(
                db,
                bir_core::confirmation_sync::AccountConfirmationSyncCause::Mail,
            )
            .await;
            Ok(())
        },
        |sent: Result<(), bir_core::bir_submit::ClientError>| match sent {
            Ok(()) => Ok(HostValue::Null),
            Err(error) => Err(host_error(not_arrived_text(&error))),
        },
    )
}

fn not_arrived_text(error: &bir_core::bir_submit::ClientError) -> String {
    use bir_core::bir_submit::ClientError;
    match error {
        ClientError::Server {
            status: 409 | 404, ..
        } => "Buwiz has other news of this return by now. Look at the list again.".into(),
        ClientError::Network(_) => {
            "Buwiz could not be reached. Check the connection and try again.".into()
        }
        error => error.to_string(),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use bir_core::bir_submit::{FiledBy, Filing, FilingState};
    use bir_core::db::{AccountFiling, FilingFeed};

    use super::*;
    use crate::mail_module::tests::{ACCOUNT, SERVER, sign_in};

    fn draft() -> Value {
        let profile: bir_core::profile::TaxpayerProfile = serde_json::from_value(json!({
            "id": null, "full_name": "Juana Santos", "rdo_code": "040",
            "tin": {"segment1": "000", "segment2": "123", "segment3": "453", "branch": "00000"},
            "line_of_business": "Retail", "registered_address": "1 Example Street, Pasig",
            "zip_code": "1600", "phone": "0280000000", "email": "juana@example.com",
            "default_form_type": "2551Qv2018", "taxpayer_type": "Individual",
            "business_start_date": "2010-01-01",
        }))
        .unwrap();
        serde_json::to_value(Form2551QDraft::new_from_profile(&profile, 2026, 1)).unwrap()
    }

    fn arguments(values: Vec<Value>) -> HostArguments {
        HostArguments::new(values.into_iter().map(crate::bir_module::json))
    }

    fn listed(tin: &str) -> Value {
        to_json(&list_account_filings(&arguments(vec![json!(tin)])).unwrap())
    }

    /// Buwiz has the return `draft` on record.
    pub(crate) fn put_on_record(db: &Database, kind: AgentFormKind, draft: &Value) -> ReturnName {
        let (name, _) = return_name(kind, draft).unwrap();
        let filing = AccountFiling {
            tin: name.tin.clone(),
            filing: Filing {
                id: "f-1".into(),
                profile_id: "row-1".into(),
                form: name.form.clone(),
                period: name.period.clone(),
                amended: Some(false),
                state: FilingState::MaybeFiled,
                by: FiledBy::You,
                until: None,
                filed_at: Some(1_772_500_000),
                changed_at: 1_772_500_000,
            },
        };
        let feed = FilingFeed {
            rows: ["row-1".to_owned()].into(),
            ..FilingFeed::default()
        };
        db.store_filings(SERVER, ACCOUNT, &feed, &[filing]).unwrap();
        name
    }

    fn asked(draft: &Value) -> Option<String> {
        with_database(|db| Ok(question(db, AgentFormKind::Form2551Q, draft))).unwrap()
    }

    #[test]
    fn a_return_on_record_is_listed_and_asked_about_until_the_person_answered() {
        if crate::test_isolation::isolate() {
            return;
        }
        let _folder = sign_in();
        let mut draft = draft();
        let (name, _) = return_name(AgentFormKind::Form2551Q, &draft).unwrap();
        // A server without the record: nothing to show and nothing to ask.
        assert_eq!(listed(&name.tin), json!([]));
        assert_eq!(asked(&draft), None);

        with_database(|db| {
            put_on_record(db, AgentFormKind::Form2551Q, &draft);
            Ok(())
        })
        .unwrap();
        let rows = listed(&name.tin);
        assert_eq!(rows.as_array().unwrap().len(), 1, "{rows}");
        assert_eq!(rows[0]["state"], "maybe_filed");
        assert_eq!(rows[0]["form_name"], find_form("2551Q").unwrap().title);
        assert_eq!(listed("000-111-225-00000"), json!([]), "another taxpayer");

        assert!(asked(&draft).is_some());
        draft["is_amended"] = json!(true);
        assert_eq!(asked(&draft), None, "an amended return replaces the first");
        draft["is_amended"] = json!(false);

        queue_although_on_record(&arguments(vec![json!("2551Q"), draft])).unwrap();
        let stop = with_database(|db| Ok(db.filing_stop(&name).unwrap())).unwrap();
        assert!(
            stop.unwrap().known,
            "the send tells the server that the person knows"
        );
    }
}
