//! The returns that the owner of a shared TIN lets this account open and print
//! (relay-protocol.md, section 5.6). They are read from the account each time
//! and never kept on this device.

use std::collections::BTreeMap;

use bir_core::bir_submit::{OnlineCopy, ReturnsError};
use bir_core::forms::FilingStatus;
use bir_core::forms::agent::AgentFormKind;
use gpui_shell::{HostArguments, HostError, HostModule, HostResult};
use serde_json::{Value, json};

use crate::bir_module::json as host_json;
use crate::tax_profile_module::{account_room_snapshot, account_submitter, on_account_thread};

pub const DECLARATIONS: &str = r#"
/** A return that the owner of a shared TIN shows to this account. */
export interface OwnerReturn {
    id: string;
    /** The form without its version: "1701Q". */
    form: string;
    /** As a file name writes it: "2026Q1", "062026", "2025", "03152026". */
    period: string;
    state: "draft" | "queued" | "filed";
    /** Unix seconds. */
    changed_at: number;
}
/** What the owner of a shared TIN shows. `profile_id` is the row's of account_tins. Read from the account; nothing of it stays on this device. */
export function owner_returns(profile_id: string): Promise<OwnerReturn[]>;
/** One of them, for the form page: it can be printed and nothing in it can be changed. */
export function owner_return_open(profile_id: string, tin: string, return_id: string): Promise<ScreenFormOpened>;
"#;

/// More than any TIN may have online.
const PAGES: usize = 1000;

pub fn register(module: HostModule) -> HostModule {
    module
        .async_function("owner_returns", owner_returns)
        .async_function("owner_return_open", owner_return_open)
}

fn owner_returns(
    arguments: &HostArguments,
) -> Result<impl std::future::Future<Output = HostResult> + Send + use<>, HostError> {
    let profile_id = arguments.string(0)?.to_owned();
    let (snap, _) = account_room_snapshot()?;
    let submitter = account_submitter()?;
    let read = async move {
        let mut shown = BTreeMap::new();
        let mut since = None;
        for _ in 0..PAGES {
            let page = submitter
                .owner_returns(&profile_id, since.as_deref())
                .await?;
            // One that changed is listed again: the last word counts.
            for one in page.returns {
                shown.insert(one.id.clone(), one);
            }
            since = page.next;
            if !page.more || since.is_none() {
                break;
            }
        }
        Ok(shown)
    };
    on_account_thread("owner-returns", snap, read, |shown| {
        let shown: Vec<Value> = (shown.map_err(refused)?.into_values())
            .filter_map(|one| match one.kept {
                OnlineCopy::Here(here) => Some(json!({
                    "id": one.id,
                    "form": here.form.split('v').next(),
                    "period": here.period,
                    "state": here.state.as_str(),
                    "changed_at": one.changed_at,
                })),
                OnlineCopy::Deleted | OnlineCopy::Stopped => None,
            })
            .collect();
        Ok(host_json(json!(shown)))
    })
}

fn owner_return_open(
    arguments: &HostArguments,
) -> Result<impl std::future::Future<Output = HostResult> + Send + use<>, HostError> {
    let profile_id = arguments.string(0)?.to_owned();
    let tin: String = (arguments.string(1)?.chars())
        .filter(char::is_ascii_digit)
        .collect();
    let return_id = arguments.string(2)?.to_owned();
    let (snap, _) = account_room_snapshot()?;
    let submitter = account_submitter()?;
    on_account_thread(
        "owner-return",
        snap,
        async move { submitter.owner_return(&profile_id, &return_id).await },
        move |one| {
            let unreadable = || {
                HostError::new("This version of the app cannot show this return. Update the app.")
            };
            let OnlineCopy::Here(here) = one.map_err(refused)?.kept else {
                return Err(refused(ReturnsError::NotFound));
            };
            let form = here.form.split('v').next().unwrap_or_default();
            let kind = AgentFormKind::from_code(form).ok_or_else(unreadable)?;
            let content = here.content.ok_or_else(unreadable)?;
            let paid = bir_core::returns::paid_mark_of(&content).is_some_and(|mark| mark.paid);
            let opened = crate::screen_form_module::open_to_view(kind, move || {
                let saved = saved(kind, &content)?;
                // Shown under this taxpayer, so it has to be this taxpayer's.
                let place = bir_core::returns::return_place(kind, &saved)?;
                (place.tin == tin).then_some(saved)
            })?;
            let mut opened = opened.ok_or_else(unreadable)?;
            if paid && opened["status"] == "Confirmed" {
                opened["status"] = json!("Paid");
            }
            Ok(host_json(opened))
        },
    )
}

/// The return as its form reads it. One that waits in the owner's queue is a
/// draft here: nothing of its send is this account's.
fn saved(kind: AgentFormKind, content: &Value) -> Option<Value> {
    let status = match &content["filed"] {
        Value::Null => FilingStatus::Draft,
        filed if filed["confirmed_at"].is_string() => FilingStatus::Confirmed,
        _ => FilingStatus::Submitted,
    };
    bir_core::returns::saved_from_kept(kind, content, status, 1)
}

fn refused(error: ReturnsError) -> HostError {
    HostError::new(match error {
        ReturnsError::NotFound | ReturnsError::Off => {
            "The owner of this TIN no longer shows this to you.".to_owned()
        }
        ReturnsError::Wait(_) | ReturnsError::Client(_) => {
            "Buwiz is busy or could not be reached. Try again.".to_owned()
        }
        error => error.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use bir_core::mock_account::{MockAccount, MockOptions, TinState};
    use futures::executor::block_on;

    use super::*;
    use crate::bir_module::to_json;

    const FIRM: &str = "filer@example.test";
    const OWNER: &str = "owner@example.test";
    const TIN: &str = "00012345300000";

    fn call(name: &str, values: Vec<Value>) -> Result<Value, String> {
        let arguments = HostArguments::new(values.into_iter().map(host_json));
        let asked = crate::bir_module::module().begin(name, &arguments);
        let answer = asked.and_then(block_on);
        (answer.map(|value| to_json(&value))).map_err(|error| error.message().to_owned())
    }

    /// A TIN of the owner that the signed-in account may view, and the row it has of it.
    fn shared(mock: &MockAccount) -> String {
        mock.add_tin(OWNER, "000-123-453-00000", TinState::Approved);
        mock.add_share(OWNER, "000123453", "00000", "view", FIRM);
        let row = mock.add_tin(FIRM, "000-123-453-00000", TinState::Unverified);
        row
    }

    /// A return of the owner as it is online: 2551Q of the first quarter.
    fn content(filed: Value) -> Value {
        let profile = serde_json::from_value(json!({
            "id": null, "full_name": "Juana Santos", "rdo_code": "040",
            "tin": {"segment1": "000", "segment2": "123", "segment3": "453", "branch": "00000"},
            "line_of_business": "Retail", "registered_address": "1 Example Street, Pasig",
            "zip_code": "1600", "phone": "0280000000", "email": "juana@example.com",
            "default_form_type": "2551Qv2018", "taxpayer_type": "Individual",
            "business_start_date": "2010-01-01",
        }))
        .unwrap();
        let draft =
            bir_core::forms::form_2551q::Form2551QDraft::new_from_profile(&profile, 2026, 1);
        let kind = AgentFormKind::from_code("2551Q").unwrap();
        let saved = serde_json::to_value(&draft).unwrap();
        let mut content = bir_core::returns::kept_return(kind, &saved, None)
            .unwrap()
            .content;
        if !filed.is_null() {
            content["filed"] = filed;
        }
        content
    }

    #[test]
    fn an_owner_s_return_opens_and_prints_and_leaves_nothing_here() {
        if crate::test_isolation::isolate() {
            return;
        }
        let _folder = crate::mail_module::tests::sign_in();
        let options = MockOptions {
            returns_online: true,
            ..MockOptions::default()
        };
        crate::tax_profile_module::tests::against_the_account_with(options, |mock| {
            let row = shared(mock);
            assert!(
                call("owner_returns", vec![json!(row)])
                    .unwrap_err()
                    .contains("no longer")
            );
            let show = |state: &str, content: Value, view: Value| {
                mock.show_return(
                    OWNER,
                    FIRM,
                    ["2551Qv2018", "122026Q1", state],
                    content,
                    view,
                )
            };
            let all = json!({"view": "all", "forms": []});
            let draft = show("queued", content(Value::Null), all.clone());
            let sent = json!({
                "submitted_payload": "the file", "submission_filename": "a name",
                "submitted_at": "2026-04-20T01:00:00+00:00",
                "confirmed_at": "2026-04-20T02:00:00+00:00",
                "paid": {"paid": true, "changed_at": "2026-04-21T02:00:00+00:00"},
            });
            let filed = show("filed", content(sent), all.clone());
            let list = call("owner_returns", vec![json!(row)]).unwrap();
            assert_eq!(list.as_array().unwrap().len(), 2);
            assert_eq!(
                (&list[0]["form"], &list[0]["period"]),
                (&json!("2551Q"), &json!("122026Q1"))
            );

            let open = |tin: &str, id: &str| {
                call("owner_return_open", vec![json!(row), json!(tin), json!(id)])
            };
            for (id, status) in [(&draft, "Draft"), (&filed, "Paid")] {
                let opened = open("000-123-453-00000", id).unwrap();
                assert_eq!(opened["status"], status);
                assert_eq!(
                    (
                        &opened["editable"],
                        &opened["owner_return_view"],
                        &opened["errors"]
                    ),
                    (&json!(false), &json!(true), &json!([]))
                );
                assert_eq!(
                    (&opened["year"], &opened["period"]),
                    (&json!(2026), &json!(1))
                );
                let kind = AgentFormKind::from_code("2551Q").unwrap();
                let print = |db: &bir_core::db::Database| {
                    crate::screen_form_module::print_map(db, kind, &opened["draft"])
                };
                let (fields, ..) = crate::bir_module::with_database(print).unwrap();
                assert!(fields.values().any(|value| value.contains("SANTOS")));
            }
            // Under another taxpayer it is not shown.
            assert!(
                open("00099988800000", &draft)
                    .unwrap_err()
                    .contains("cannot show")
            );
            let kept: i64 = crate::bir_module::with_database(|db| {
                let count = "SELECT (SELECT count(*) FROM form_drafts)
                                  + (SELECT count(*) FROM saved_returns)";
                Ok(db
                    .connection()
                    .query_row(count, [], |row| row.get(0))
                    .unwrap())
            })
            .unwrap();
            assert_eq!(kept, 0);

            // The owner takes it back.
            show(
                "draft",
                content(Value::Null),
                json!({"view": "none", "forms": []}),
            );
            assert!(open(TIN, &filed).unwrap_err().contains("no longer"));
        });
    }

    /// Every form that is filed, as its owner's draft and as the filed return.
    #[test]
    fn every_form_of_an_owner_opens_and_prints() {
        if crate::test_isolation::isolate() {
            return;
        }
        let samples: Vec<(String, Vec<Value>)> = serde_json::from_str(include_str!(
            "../../bir-core/tests/sample_payloads/fixtures/one-of-every-form.json"
        ))
        .unwrap();
        let _folder = crate::mail_module::tests::sign_in();
        let options = MockOptions {
            returns_online: true,
            ..MockOptions::default()
        };
        crate::tax_profile_module::tests::against_the_account_with(options, |mock| {
            const TIN: &str = "123-456-788-00000";
            mock.add_tin(OWNER, TIN, TinState::Approved);
            mock.add_share(OWNER, "123456788", "00000", "view", FIRM);
            let row = mock.add_tin(FIRM, TIN, TinState::Unverified);
            let mut forms = 0;
            for (form, samples) in samples {
                let kind = AgentFormKind::from_code(&form).unwrap();
                let Some(kept) = bir_core::returns::kept_return(kind, &samples[0], None) else {
                    assert_eq!(form, "2307", "the only one that is never filed");
                    continue;
                };
                let place = bir_core::returns::return_place(kind, &samples[0]).unwrap();
                let filed = json!({
                    "submitted_payload": "the file", "submission_filename": "a name",
                    "submitted_at": "2026-04-20T01:00:00+00:00",
                    "confirmed_at": "2026-04-20T02:00:00+00:00",
                });
                for (state, status, filed) in [
                    ("draft", "Draft", None),
                    ("filed", "Confirmed", Some(filed)),
                ] {
                    let mut content = kept.content.clone();
                    content.as_object_mut().unwrap().remove("filed");
                    if let Some(filed) = filed {
                        content["filed"] = filed;
                    }
                    let id = mock.show_return(
                        OWNER,
                        FIRM,
                        [&place.form, &place.period, state],
                        content,
                        json!({"view": "all", "forms": []}),
                    );
                    let asked = vec![json!(row), json!(TIN), json!(id)];
                    let opened = call("owner_return_open", asked)
                        .unwrap_or_else(|error| panic!("{form}, {state}: {error}"));
                    assert_eq!(opened["status"], status, "{form}");
                    assert_eq!(opened["editable"], false, "{form}");
                    let print = |db: &bir_core::db::Database| {
                        crate::screen_form_module::print_map(db, kind, &opened["draft"])
                    };
                    let (fields, ..) = crate::bir_module::with_database(print).unwrap();
                    assert!(!fields.is_empty(), "{form} prints");
                }
                forms += 1;
            }
            assert_eq!(forms, 43);
        });
    }
}
