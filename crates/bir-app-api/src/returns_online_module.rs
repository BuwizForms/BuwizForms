//! The returns the account keeps online, for the question, Settings and
//! "Delete this return". The work is `bir_core::returns_sync`.

use bir_core::bir_submit::ReturnsError;
use bir_core::db::{AccountScope, ReturnDeleted, Waiting};
use gpui_shell::{HostArguments, HostError, HostModule, HostResult, HostValue};
use serde_json::json;

use crate::account_confirmations_module::current_scope;
use crate::bir_module::{with_database, with_reader};
use crate::tax_profile_module::{account_room_snapshot, account_submitter, on_account_thread};

pub const DECLARATIONS: &str = r#"
/** How the signed-in account keeps its returns. */
export interface ReturnsOnline {
    /** The account's server offers it. While false nothing of it is shown. */
    offered: boolean;
    on: boolean;
    /** The account may turn it on. While false the person is not asked. */
    can_start: boolean;
    /** The person was not asked on this device yet. */
    ask: boolean;
    /** Returns that are on the account and on this device. */
    kept: number;
    /** Changed here, and saved with the next check. */
    to_save: number;
    /** What waits, by reason. "choose", "same_period" and "not_stored" wait for the person. */
    waiting: { why: ReturnWaits; count: number }[];
    /** The account can also keep the forms and tax facts of each year. While false nothing says so. */
    facts_offered: boolean;
    facts: boolean;
    /** The returns are kept, and the person was not asked on this device yet whether the tax facts are too. */
    ask_facts: boolean;
}
export type ReturnWaits =
    | "choose" | "same_period" | "on_screen" | "queued" | "no_taxpayer" | "handed_over" | "unreadable" | "not_stored"
    | "tin_not_verified" | "too_many" | "full" | "too_large" | "refused";
export function returns_online(): ReturnsOnline;
/** "Not now", to the returns or, while those are kept, to the tax facts: the question is not shown on this device again. */
export function returns_online_not_now(): void;
/** Turn it on, or stop it; `delete_kept` also deletes what the account keeps. The returns on the devices stay.
 * `facts`, only beside `on`: whether the account keeps the forms and tax facts of each year too; left out, that stays as it is. */
export function keep_returns_online(on: boolean, delete_kept: boolean, facts?: boolean): Promise<void>;
/** Delete a saved or filed return here, and where the account keeps it also there and on every other device. */
export function delete_return(draft_id: number): void;
/** A return that is not the same here and on the account. */
export interface ReturnDiffers {
    return_id: string;
    /** "choose", "same_period" and "not_stored" wait for the person; "on_screen" and "queued" settle by themselves later. */
    why: ReturnWaits;
    /** The return here that it stands against. */
    draft_id: number;
    total: number | null;
    /** The account's version it is held against; 0 for none. The answer names it. */
    version: number;
    /** null: deleted there, or no longer stored. changed_at is a Unix time. */
    online: { changed_at: number; filed: boolean; total: number | null } | null;
}
export function returns_that_differ(): ReturnDiffers[];
/** The person's answer: keep the return here, or the one of the account at `version`. The other one goes from every device. */
export function settle_return(return_id: string, version: number, keep_here: boolean): void;
/** A year's tax facts that two devices changed each in its own way. */
export interface YearDiffers {
    /** The TIN with its branch, 14 digits. */
    tin: string;
    year: number;
    /** The account's version they are held against. The answer names it. */
    version: number;
    facts: (keyof YearFactsView["facts"])[];
    /** Those of them that stay as they are here with either answer: a sent or queued return carries them. */
    fixed: (keyof YearFactsView["facts"])[];
    here: Partial<YearFactsView["facts"]>;
    other: Partial<YearFactsView["facts"]>;
}
export function years_that_differ(): YearDiffers[];
/** The person's answer: keep the tax facts here, or those of the account at `version`. */
export function settle_year(tin: string, year: number, version: number, keep_here: boolean): void;
/** What the BIR has of a filing with `file` (list_account_filings): the filled boxes of the file that was sent, in its order. */
export function boxes_of_filing(filing_id: string): { label: string; value: string }[];
/** The person's word that a return the BIR confirmed is paid, or is not. */
export function set_return_paid(draft_id: number, paid: boolean): void;
/** A return's page opened or closed: a newer version from another device is never put under it. */
export function return_on_screen(draft_id: number, open: boolean): void;
"#;

pub fn register(module: HostModule) -> HostModule {
    module
        .function("returns_online", returns_online)
        .function("returns_online_not_now", returns_online_not_now)
        .async_function("keep_returns_online", keep_returns_online)
        .function("delete_return", delete_return)
        .function("return_on_screen", return_on_screen)
        .function("returns_that_differ", returns_that_differ)
        .function("years_that_differ", years_that_differ)
        .function("settle_year", settle_year)
        .function("settle_return", settle_return)
        .function("set_return_paid", set_return_paid)
        .function("boxes_of_filing", boxes_of_filing)
}

fn host_error(error: impl std::fmt::Display) -> HostError {
    HostError::new(error.to_string())
}

fn returns_online(_: &HostArguments) -> HostResult {
    let account = current_scope()?;
    with_reader(|db| {
        let state = match &account {
            Some(account) => {
                let scope = AccountScope {
                    server_url: &account.server_url,
                    account_key: &account.account_key,
                };
                db.returns_online(scope).map_err(host_error)?
            }
            None => Default::default(),
        };
        let mut waiting: Vec<(Waiting, usize)> = Vec::new();
        for why in state.waiting {
            match waiting.iter_mut().find(|(other, _)| *other == why) {
                Some((_, count)) => *count += 1,
                None => waiting.push((why, 1)),
            }
        }
        let waiting: Vec<_> = (waiting.iter())
            .map(|(why, count)| json!({ "why": why.as_str(), "count": count }))
            .collect();
        Ok(crate::bir_module::json(json!({
            "offered": state.on.is_some(),
            "on": state.on == Some(true),
            "can_start": !state.cannot_start,
            "ask": state.on == Some(false) && !state.answered && !state.cannot_start,
            "kept": state.kept,
            "to_save": state.to_save,
            "waiting": waiting,
            "facts_offered": state.facts.is_some(),
            "facts": state.facts == Some(true),
            "ask_facts": state.on == Some(true)
                && state.facts == Some(false)
                && !state.facts_answered,
        })))
    })
}

fn returns_online_not_now(_: &HostArguments) -> HostResult {
    crate::account_gate::ensure_unlocked()?;
    let Some(account) = current_scope()? else {
        return Ok(HostValue::Null);
    };
    with_database(|db| {
        let scope = AccountScope {
            server_url: &account.server_url,
            account_key: &account.account_key,
        };
        match db.return_feed(scope).map_err(host_error)?.on {
            Some(true) => db.years_question_answered(scope),
            _ => db.returns_question_answered(scope),
        }
        .map_err(host_error)?;
        Ok(HostValue::Null)
    })
}

fn keep_returns_online(
    arguments: &HostArguments,
) -> Result<impl std::future::Future<Output = HostResult> + Send + use<>, HostError> {
    let (on, delete_kept) = (arguments.boolean(0)?, arguments.boolean(1)?);
    let facts = (arguments.get(2).and_then(HostValue::as_bool)).filter(|_| on);
    let (snap, db) = account_room_snapshot()?;
    let submitter = account_submitter()?;
    let account = current_scope()?.ok_or_else(|| host_error("Sign in to Buwiz first."))?;
    on_account_thread(
        "keep-returns-online",
        snap,
        async move {
            match (on, delete_kept, facts) {
                (false, true, _) => submitter.delete_all_returns_online().await,
                (true, _, Some(facts)) => submitter.keep_years_online(facts).await,
                (on, _, _) => submitter.keep_returns_online(on).await,
            }
            .map_err(|error| refused_text(&error))?;
            {
                let db = db.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                let scope = AccountScope {
                    server_url: &account.server_url,
                    account_key: &account.account_key,
                };
                let kept = match facts {
                    Some(facts) => db.years_are_kept(scope, facts),
                    None => db.returns_are_kept(scope, on),
                };
                kept.and_then(|()| db.returns_question_answered(scope))
                    .map_err(|error| error.to_string())?;
            }
            // The returns go out with the background check: they can be many.
            bir_core::background_cron::wake();
            Ok(())
        },
        |done: Result<(), String>| done.map(|()| HostValue::Null).map_err(host_error),
    )
}

fn refused_text(error: &ReturnsError) -> String {
    match error {
        ReturnsError::Off | ReturnsError::NotFound => {
            "Buwiz does not keep returns for this account.".into()
        }
        ReturnsError::Wait(_) => {
            "Buwiz is busy or could not be reached. Try again in a minute.".into()
        }
        error => error.to_string(),
    }
}

fn delete_return(arguments: &HostArguments) -> HostResult {
    crate::account_gate::ensure_unlocked()?;
    let draft_id = arguments.integer(0)?;
    let account = current_scope()?;
    let deleted = with_database(|db| {
        let scope = account.as_ref().map(|account| AccountScope {
            server_url: &account.server_url,
            account_key: &account.account_key,
        });
        db.delete_return(scope, draft_id).map_err(host_error)
    })?;
    match deleted {
        ReturnDeleted::Yes => {
            bir_core::background_cron::wake();
            Ok(HostValue::Null)
        }
        ReturnDeleted::Queued => Err(host_error(
            "This return is in the queue. Cancel the queue first, then delete it.",
        )),
        ReturnDeleted::NotHere => Err(host_error("This return is no longer on this device.")),
    }
}

fn return_on_screen(arguments: &HostArguments) -> HostResult {
    let (draft_id, open) = (arguments.integer(0)?, arguments.boolean(1)?);
    // A page that goes while the room is locked still lets its return go.
    if open {
        crate::account_gate::ensure_unlocked()?;
    }
    bir_core::returns_sync::return_on_screen(draft_id, open);
    Ok(HostValue::Null)
}

fn returns_that_differ(_: &HostArguments) -> HostResult {
    let account = current_scope()?;
    with_reader(|db| {
        let Some(account) = &account else {
            return Ok(crate::bir_module::json(json!([])));
        };
        let scope = AccountScope {
            server_url: &account.server_url,
            account_key: &account.account_key,
        };
        let differ = db.returns_that_differ(scope).map_err(host_error)?;
        let rows: Vec<_> = (differ.iter())
            .map(|one| {
                json!({
                    "return_id": one.return_id,
                    "why": one.why.as_str(),
                    "draft_id": one.draft_id,
                    "total": one.total,
                    "version": one.version,
                    "online": one.online.as_ref().map(|online| json!({
                        "changed_at": online.changed_at,
                        "filed": online.filed,
                        "total": online.total,
                    })),
                })
            })
            .collect();
        Ok(crate::bir_module::json(json!(rows)))
    })
}

fn years_that_differ(_: &HostArguments) -> HostResult {
    let account = current_scope()?;
    with_reader(|db| {
        let Some(account) = &account else {
            return Ok(crate::bir_module::json(json!([])));
        };
        let scope = AccountScope {
            server_url: &account.server_url,
            account_key: &account.account_key,
        };
        let differ = db.years_that_differ(scope).map_err(host_error)?;
        let rows: Vec<_> = (differ.iter())
            .map(|one| {
                let facts: Vec<_> = one.facts.iter().map(|(fact, _)| fact.key()).collect();
                let fixed = one.facts.iter().filter(|(_, fixed)| *fixed);
                let fixed: Vec<_> = fixed.map(|(fact, _)| fact.key()).collect();
                json!({
                    "tin": one.tin,
                    "year": one.year,
                    "version": one.version,
                    "facts": facts,
                    "fixed": fixed,
                    "here": one.here,
                    "other": one.other,
                })
            })
            .collect();
        Ok(crate::bir_module::json(json!(rows)))
    })
}

fn settle_year(arguments: &HostArguments) -> HostResult {
    crate::account_gate::ensure_unlocked()?;
    let tin = arguments.string(0)?.to_owned();
    let (year, version) = (arguments.integer(1)?, arguments.integer(2)?);
    let year = u16::try_from(year).map_err(host_error)?;
    let keep_here = arguments.boolean(3)?;
    let account = current_scope()?.ok_or_else(|| host_error("Sign in to Buwiz first."))?;
    let settled = with_database(|db| {
        let scope = AccountScope {
            server_url: &account.server_url,
            account_key: &account.account_key,
        };
        db.settle_year(scope, &tin, year, version, keep_here)
            .map_err(host_error)
    })?;
    bir_core::background_cron::wake();
    match settled {
        true => Ok(HostValue::Null),
        false => Err(host_error(
            "The tax facts changed again. Look at both, then choose.",
        )),
    }
}

fn boxes_of_filing(arguments: &HostArguments) -> HostResult {
    let id = arguments.string(0)?.to_owned();
    let account = current_scope()?;
    with_reader(|db| {
        let copies = match &account {
            Some(account) => db
                .return_copies(AccountScope {
                    server_url: &account.server_url,
                    account_key: &account.account_key,
                })
                .map_err(host_error)?,
            None => Vec::new(),
        };
        let copy = (copies.iter())
            .find(|copy| copy.online.id == id && copy.waiting == Some(Waiting::HandedOver));
        let boxes = copy.map(|copy| copy.boxes_of_file()).unwrap_or_default();
        let boxes: Vec<_> = (boxes.iter())
            .map(|(label, value)| json!({ "label": label, "value": value }))
            .collect();
        Ok(crate::bir_module::json(json!(boxes)))
    })
}

fn settle_return(arguments: &HostArguments) -> HostResult {
    crate::account_gate::ensure_unlocked()?;
    let return_id = arguments.string(0)?.to_owned();
    let (version, keep_here) = (arguments.integer(1)?, arguments.boolean(2)?);
    let account = current_scope()?.ok_or_else(|| host_error("Sign in to Buwiz first."))?;
    let waits = with_database(|db| {
        let scope = AccountScope {
            server_url: &account.server_url,
            account_key: &account.account_key,
        };
        let on_screen = &bir_core::returns_sync::is_on_screen;
        db.settle_difference(scope, &return_id, version, keep_here, on_screen)
            .map_err(host_error)
    })?;
    bir_core::background_cron::wake();
    match waits {
        None => Ok(HostValue::Null),
        Some(Waiting::OnScreen) => Err(host_error("Close the return's page first, then choose.")),
        Some(Waiting::Queued) => Err(host_error(
            "This return is in the queue. Cancel the queue first, then choose.",
        )),
        Some(_) => Err(host_error(
            "The return changed again. Look at both, then choose.",
        )),
    }
}

fn set_return_paid(arguments: &HostArguments) -> HostResult {
    crate::account_gate::ensure_unlocked()?;
    let (draft_id, paid) = (arguments.integer(0)?, arguments.boolean(1)?);
    if !with_database(|db| db.set_paid(draft_id, paid).map_err(host_error))? {
        return Err(host_error(
            "Only a return that the BIR confirmed can be marked as paid.",
        ));
    }
    bir_core::background_cron::wake();
    Ok(HostValue::Null)
}

#[cfg(test)]
mod tests {
    use bir_core::db::ReturnFeed;
    use bir_core::forms::form_2551q::Form2551QDraft;
    use bir_core::mock_account::MockOptions;
    use serde_json::Value;

    use super::*;
    use crate::bir_module::to_json;
    use crate::mail_module::tests::{ACCOUNT, SERVER, sign_in};

    const SCOPE: AccountScope<'static> = AccountScope {
        server_url: SERVER,
        account_key: ACCOUNT,
    };

    fn arguments(values: Vec<Value>) -> HostArguments {
        HostArguments::new(values.into_iter().map(crate::bir_module::json))
    }

    fn state() -> Value {
        to_json(&returns_online(&arguments(vec![])).unwrap())
    }

    fn offer(on: bool) {
        let feed = ReturnFeed {
            on: Some(on),
            ..ReturnFeed::default()
        };
        with_database(|db| Ok(db.store_returns_read(SCOPE, &feed, &[]).unwrap())).unwrap();
    }

    #[test]
    fn an_account_that_cannot_start_is_not_asked() {
        if crate::test_isolation::isolate() {
            return;
        }
        let _folder = sign_in();
        for (cannot_start, asks) in [(true, false), (false, true)] {
            let feed = ReturnFeed {
                on: Some(false),
                cannot_start,
                ..ReturnFeed::default()
            };
            with_database(|db| Ok(db.store_returns_read(SCOPE, &feed, &[]).unwrap())).unwrap();
            let state = state();
            assert_eq!(state["offered"], json!(true));
            assert_eq!(state["can_start"], json!(!cannot_start));
            assert_eq!(state["ask"], json!(asks));
        }
    }

    fn a_draft() -> i64 {
        let profile: bir_core::profile::TaxpayerProfile = serde_json::from_value(json!({
            "id": null, "full_name": "Juana Santos", "rdo_code": "040",
            "tin": {"segment1": "000", "segment2": "123", "segment3": "453", "branch": "00000"},
            "line_of_business": "Retail", "registered_address": "1 Example Street, Pasig",
            "zip_code": "1600", "phone": "0280000000", "email": "juana@example.com",
            "default_form_type": "2551Qv2018", "taxpayer_type": "Individual",
            "business_start_date": "2010-01-01",
        }))
        .unwrap();
        with_database(|db| {
            let saved = db.save_profile(profile).unwrap();
            let draft = Form2551QDraft::new_from_profile(&saved, 2026, 1);
            db.save_2551q_draft(&draft).unwrap();
            let kept = db.get_2551q_draft(&saved.tin.full(), 2026, 1).unwrap();
            Ok(kept.unwrap().id.unwrap())
        })
        .unwrap()
    }

    #[test]
    fn the_question_shows_once_and_only_where_the_server_offers_it() {
        if crate::test_isolation::isolate() {
            return;
        }
        let _folder = sign_in();
        assert_eq!(
            (&state()["offered"], &state()["ask"]),
            (&json!(false), &json!(false))
        );
        offer(false);
        assert_eq!(
            (&state()["offered"], &state()["ask"]),
            (&json!(true), &json!(true))
        );
        returns_online_not_now(&arguments(vec![])).unwrap();
        assert_eq!(
            (&state()["on"], &state()["ask"]),
            (&json!(false), &json!(false))
        );
        // Turned on with another device.
        offer(true);
        assert_eq!(
            (&state()["on"], &state()["ask"]),
            (&json!(true), &json!(false))
        );
    }

    #[test]
    fn nothing_is_offered_while_nobody_is_signed_in() {
        if crate::test_isolation::isolate() {
            return;
        }
        let _folder = sign_in();
        offer(true);
        assert_eq!(
            (&state()["offered"], &state()["on"]),
            (&json!(true), &json!(true))
        );
        bir_core::account_session::clear_stored().unwrap();
        assert_eq!(
            (&state()["offered"], &state()["on"]),
            (&json!(false), &json!(false))
        );
    }

    #[test]
    fn a_return_is_deleted_here_and_waits_to_go_from_the_account() {
        if crate::test_isolation::isolate() {
            return;
        }
        let _folder = sign_in();
        offer(true);
        let id = a_draft();
        assert_eq!(state()["to_save"], 1);
        with_database(|db| {
            let mine = db.return_to_save(SCOPE, id).unwrap().unwrap();
            Ok(db.return_is_saved(SCOPE, &mine, 1).unwrap())
        })
        .unwrap();
        assert_eq!(
            (&state()["kept"], &state()["to_save"]),
            (&json!(1), &json!(0))
        );
        delete_return(&arguments(vec![json!(id)])).unwrap();
        let gone = with_database(|db| Ok(db.returns_to_delete(SCOPE).unwrap())).unwrap();
        assert_eq!(gone.len(), 1);
        assert_eq!(state()["kept"], 0);
        let again = delete_return(&arguments(vec![json!(id)]));
        assert!(again.unwrap_err().message().contains("no longer"));
    }

    #[test]
    fn only_a_confirmed_return_is_marked_and_lists_and_page_say_paid() {
        if crate::test_isolation::isolate() {
            return;
        }
        let _folder = sign_in();
        let id = a_draft();
        let mark = |paid: bool| set_return_paid(&arguments(vec![json!(id), json!(paid)]));
        let set_status = |status: &str| {
            with_database(|db| {
                let sql = "UPDATE form_drafts SET status = ?1,
                           data_json = json_set(data_json, '$.status', ?1) WHERE id = ?2";
                Ok(db.conn_for_tests().execute(sql, (status, id)).unwrap())
            })
            .unwrap()
        };
        for status in ["Draft", "Queued", "Submitted"] {
            set_status(status);
            assert!(mark(true).is_err(), "{status}");
        }
        set_status("Confirmed");
        // What Filings lists and what the form page opens say the same.
        let shown = || {
            let rows = crate::dashboard_module::list_returns(&arguments(vec![json!("filed")]));
            let listed = to_json(&rows.unwrap())[0]["status"].clone();
            let which = vec![
                json!("00012345300000"),
                json!("2551Q"),
                json!(2026),
                json!(1),
            ];
            let page = crate::bir_module::module().begin("screen_form_open", &arguments(which));
            let page = to_json(&futures::executor::block_on(page.unwrap()).unwrap());
            assert_eq!(page["status"], listed);
            assert_eq!(page["editable"], false);
            listed
        };
        assert_eq!(shown(), "Confirmed");
        mark(true).unwrap();
        assert_eq!(shown(), "Paid");
        mark(false).unwrap();
        assert_eq!(shown(), "Confirmed");
    }

    #[test]
    fn the_tax_facts_are_asked_for_once_and_the_answer_reaches_the_account() {
        if crate::test_isolation::isolate() {
            return;
        }
        let _folder = sign_in();
        let options = MockOptions {
            returns_online: true,
            year_facts: true,
            ..MockOptions::default()
        };
        crate::tax_profile_module::tests::against_the_account_with(options, |_| {
            let says = || {
                let state = state();
                ["facts_offered", "facts", "ask", "ask_facts"].map(|name| state[name] == true)
            };
            let keep = |asked: Vec<serde_json::Value>| {
                let answer = keep_returns_online(&arguments(asked));
                futures::executor::block_on(answer.unwrap()).unwrap();
            };
            offer(false);
            assert_eq!(says(), [false, false, true, false]);
            let feed = ReturnFeed {
                on: Some(true),
                facts: Some(false),
                ..ReturnFeed::default()
            };
            with_database(|db| Ok(db.store_returns_read(SCOPE, &feed, &[]).unwrap())).unwrap();
            assert_eq!(says(), [true, false, false, true]);
            returns_online_not_now(&arguments(vec![])).unwrap();
            assert_eq!(says(), [true, false, false, false]);
            keep(vec![json!(true), json!(false), json!(true)]);
            assert_eq!(says(), [true, true, false, false]);
            // Stopping takes that yes back too, and asks for nothing again.
            keep(vec![json!(false), json!(false)]);
            assert_eq!(says(), [true, false, false, false]);
        });
    }

    #[test]
    fn the_answer_reaches_the_account() {
        if crate::test_isolation::isolate() {
            return;
        }
        let _folder = sign_in();
        let options = MockOptions {
            returns_online: true,
            ..MockOptions::default()
        };
        crate::tax_profile_module::tests::against_the_account_with(options, |_| {
            offer(false);
            let keep = |on: bool, delete: bool| {
                let answer = keep_returns_online(&arguments(vec![json!(on), json!(delete)]));
                futures::executor::block_on(answer.unwrap())
            };
            keep(true, false).unwrap();
            assert_eq!(
                (&state()["on"], &state()["ask"]),
                (&json!(true), &json!(false))
            );
            keep(false, true).unwrap();
            assert_eq!(
                (&state()["on"], &state()["ask"]),
                (&json!(false), &json!(false))
            );
        });
    }
}
