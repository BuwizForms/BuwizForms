//! What the accounts that a TIN is shared with may view of its returns, for the
//! sharing page. The calls are `bir_submit::shares`.

use bir_core::bir_submit::{ReturnsError, ReturnsView, TinShare};
use gpui_shell::{HostArguments, HostError, HostModule, HostResult};
use serde_json::{Value, json};

use crate::tax_profile_module::{account_room_snapshot, account_submitter, on_account_thread};

pub const DECLARATIONS: &str = r#"
/** An account that a TIN is shared with now. */
export interface TinShare {
    id: string;
    email: string;
    role: "view" | "file";
    /** Unix time. */
    since: number;
    /** What it may open and print of the returns kept online. null: the server does not offer the choice. */
    view: ReturnsView | null;
    /** With "forms": their codes. */
    forms: string[];
}
export type ReturnsView = "none" | "forms" | "all";
/** The accounts that the owner's TIN is shared with, and the forms whose returns can be shown. `profile_id` is the row's of account_tins. */
export function tin_shares(profile_id: string): Promise<{ shares: TinShare[]; forms: string[] }>;
/** The owner chooses what one of them may view. Answers the share as it stands then. */
export function show_returns(profile_id: string, share_id: string, view: ReturnsView, forms: string[]): Promise<TinShare>;
"#;

pub fn register(module: HostModule) -> HostModule {
    module
        .async_function("tin_shares", tin_shares)
        .async_function("show_returns", show_returns)
}

fn share_json(share: &TinShare) -> Value {
    let view = share.returns.as_ref();
    json!({
        "id": share.id,
        "email": share.email,
        "role": share.role,
        "since": share.since,
        "view": view.map(ReturnsView::as_str),
        "forms": view.map(ReturnsView::forms).unwrap_or_default(),
    })
}

fn tin_shares(
    arguments: &HostArguments,
) -> Result<impl std::future::Future<Output = HostResult> + Send + use<>, HostError> {
    let profile_id = arguments.string(0)?.to_owned();
    let (snap, _) = account_room_snapshot()?;
    let submitter = account_submitter()?;
    on_account_thread(
        "tin-shares",
        snap,
        async move { submitter.tin_shares(&profile_id).await },
        |shares| {
            let shares: Vec<Value> = shares.map_err(refused)?.iter().map(share_json).collect();
            let forms = bir_core::returns::filed_forms();
            Ok(crate::bir_module::json(
                json!({ "shares": shares, "forms": forms }),
            ))
        },
    )
}

fn show_returns(
    arguments: &HostArguments,
) -> Result<impl std::future::Future<Output = HostResult> + Send + use<>, HostError> {
    let profile_id = arguments.string(0)?.to_owned();
    let share_id = arguments.string(1)?.to_owned();
    let forms: Vec<String> =
        serde_json::from_value(crate::bir_module::to_json(arguments.value(3)?))
            .map_err(|_| HostError::new("The forms must be a list of codes."))?;
    let view = ReturnsView::from_wire(arguments.string(2)?, forms)
        .ok_or_else(|| HostError::new("Choose at least one form."))?;
    let (snap, _) = account_room_snapshot()?;
    let submitter = account_submitter()?;
    on_account_thread(
        "show-returns",
        snap,
        async move { submitter.show_returns(&profile_id, &share_id, &view).await },
        |share| {
            Ok(crate::bir_module::json(share_json(
                &share.map_err(refused)?,
            )))
        },
    )
}

fn refused(error: ReturnsError) -> HostError {
    HostError::new(match error {
        ReturnsError::Off => "Buwiz does not keep returns for this account.".into(),
        ReturnsError::NotOn => {
            "Your returns are not on your account. Turn that on in Settings, under Account.".into()
        }
        ReturnsError::NotFound => "This TIN is no longer shared with that account.".into(),
        ReturnsError::Wait(_) | ReturnsError::Client(_) => {
            "Buwiz is busy or could not be reached. Nothing was changed.".to_owned()
        }
        error => error.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use bir_core::mock_account::{MockOptions, TinState};
    use futures::executor::block_on;

    use super::*;
    use crate::bir_module::to_json;

    fn call(name: &str, values: Vec<Value>) -> Result<Value, String> {
        let arguments = HostArguments::new(values.into_iter().map(crate::bir_module::json));
        let asked = crate::bir_module::module().begin(name, &arguments);
        let answer = asked.and_then(block_on);
        (answer.map(|value| to_json(&value))).map_err(|error| error.message().to_owned())
    }

    #[test]
    fn the_owner_chooses_what_a_firm_may_view_once_returns_are_kept_online() {
        if crate::test_isolation::isolate() {
            return;
        }
        let _folder = crate::mail_module::tests::sign_in();
        let options = MockOptions {
            returns_online: true,
            ..MockOptions::default()
        };
        crate::tax_profile_module::tests::against_the_account_with(options, |mock| {
            let (owner, firm) = ("filer@example.test", "firm@example.test");
            let row = mock.add_tin(owner, "000-123-453-00000", TinState::Approved);
            mock.add_share(owner, "000-123-453", "00000", "file", firm);
            let shares = || call("tin_shares", vec![json!(row)]).unwrap();
            let first = shares();
            let share = first["shares"][0].clone();
            assert_eq!(
                (&share["email"], &share["role"], &share["view"]),
                (&json!(firm), &json!("file"), &json!("none"))
            );
            let forms = first["forms"].as_array().unwrap();
            assert!(forms.contains(&json!("1701Q")) && !forms.contains(&json!("2307")));

            let show = |view: &str, forms: Value| {
                call(
                    "show_returns",
                    vec![json!(row), share["id"].clone(), json!(view), forms],
                )
            };
            assert!(show("all", json!([])).unwrap_err().contains("Settings"));
            call("keep_returns_online", vec![json!(true), json!(false)]).unwrap();
            assert!(show("forms", json!([])).is_err());
            let shown = show("forms", json!(["2550Q", "1701Q"])).unwrap();
            assert_eq!(shown["forms"], json!(["1701Q", "2550Q"]));
            assert_eq!(shares()["shares"][0], shown);
            assert_eq!(show("all", json!([])).unwrap()["view"], "all");
            // Who stops keeping returns online shows nothing any more.
            call("keep_returns_online", vec![json!(false), json!(false)]).unwrap();
            assert_eq!(shares()["shares"][0]["view"], "none");
        });
    }

    #[test]
    fn a_server_that_does_not_offer_it_names_the_shares_without_a_choice() {
        if crate::test_isolation::isolate() {
            return;
        }
        let _folder = crate::mail_module::tests::sign_in();
        let options = MockOptions::default();
        crate::tax_profile_module::tests::against_the_account_with(options, |mock| {
            let row = mock.add_tin(
                "filer@example.test",
                "000-123-453-00000",
                TinState::Approved,
            );
            mock.add_share(
                "filer@example.test",
                "000-123-453",
                "00000",
                "view",
                "firm@example.test",
            );
            let shares = call("tin_shares", vec![json!(row)]).unwrap();
            assert_eq!(shares["shares"][0]["view"], Value::Null);
        });
    }
}
