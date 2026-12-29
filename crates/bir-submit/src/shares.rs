//! What the accounts that a TIN is shared with may view of the returns its
//! owner keeps online (relay-protocol.md, sections 5.6 and 10).

use reqwest::Method;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::client::Submitter;
use crate::returns::{ReturnsError, is_plain_id};
use crate::sharing::PROFILE_PATH;

/// The returns that another account may open and print. It never changes them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReturnsView {
    Nothing,
    /// Of these forms, by their codes without a version.
    Forms(Vec<String>),
    Everything,
}

impl ReturnsView {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Nothing => "none",
            Self::Forms(_) => "forms",
            Self::Everything => "all",
        }
    }

    pub fn forms(&self) -> &[String] {
        match self {
            Self::Forms(forms) => forms,
            _ => &[],
        }
    }

    /// `None` for a word this app does not know, and for "forms" without one.
    pub fn from_wire(view: &str, forms: Vec<String>) -> Option<Self> {
        match view {
            "none" => Some(Self::Nothing),
            "all" => Some(Self::Everything),
            "forms" if !forms.is_empty() => Some(Self::Forms(forms)),
            _ => None,
        }
    }
}

/// Another account that an owner's TIN is shared with now.
#[derive(Clone, PartialEq, Eq)]
pub struct TinShare {
    pub id: String,
    pub email: String,
    /// "view" or "file".
    pub role: String,
    /// Unix seconds.
    pub since: i64,
    /// `None` where the server does not offer the choice.
    pub returns: Option<ReturnsView>,
}

impl std::fmt::Debug for TinShare {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TinShare")
            .field("role", &self.role)
            .field("returns", &self.returns)
            .finish_non_exhaustive()
    }
}

#[derive(Deserialize)]
struct WireShare {
    id: String,
    grantee_email: String,
    role: String,
    since: i64,
    #[serde(default)]
    returns: Option<WireView>,
}

#[derive(Deserialize)]
struct WireView {
    view: String,
    #[serde(default)]
    forms: Vec<String>,
}

impl TinShare {
    fn read(value: &Value) -> Option<Self> {
        let wire = WireShare::deserialize(value).ok()?;
        Some(Self {
            id: wire.id,
            email: wire.grantee_email,
            role: wire.role,
            since: wire.since,
            returns: wire
                .returns
                .and_then(|choice| ReturnsView::from_wire(&choice.view, choice.forms)),
        })
    }
}

fn shares_path(profile_id: &str) -> Result<String, ReturnsError> {
    match is_plain_id(profile_id) {
        true => Ok(format!("{PROFILE_PATH}/{profile_id}/grants")),
        false => Err(ReturnsError::NotFound),
    }
}

impl Submitter {
    /// Every account that the owner's TIN `profile_id` is shared with now.
    pub async fn tin_shares(&self, profile_id: &str) -> Result<Vec<TinShare>, ReturnsError> {
        let path = shares_path(profile_id)?;
        let answer = self.returns_call(Method::GET, &path, None).await?;
        let shares = answer["grants"].as_array();
        // One left out would look like a share that is not there.
        (shares.and_then(|shares| shares.iter().map(TinShare::read).collect()))
            .ok_or_else(ReturnsError::unreadable)
    }

    /// The owner chooses what the account of a share may view, and how the
    /// share stands then.
    pub async fn show_returns(
        &self,
        profile_id: &str,
        share_id: &str,
        view: &ReturnsView,
    ) -> Result<TinShare, ReturnsError> {
        if !is_plain_id(share_id) {
            return Err(ReturnsError::NotFound);
        }
        let path = format!("{}/{share_id}/returns", shares_path(profile_id)?);
        let choice = json!({ "view": view.as_str(), "forms": view.forms() });
        let answer = self.returns_call(Method::PUT, &path, Some(&choice)).await?;
        TinShare::read(&answer["grant"]).ok_or_else(ReturnsError::unreadable)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::{Answer, serve, submitter};

    fn share(returns: Value) -> Value {
        let mut share = json!({"id": "g-1", "role": "view", "since": 1777777777,
            "grantee_email": "firm@example.test", "grantee_tax_profile_id": "row-2",
            "tin_masked": "***-***-453"});
        if !returns.is_null() {
            share["returns"] = returns;
        }
        share
    }

    #[test]
    fn a_share_says_what_may_be_viewed_only_where_the_choice_is_offered() {
        let view = |returns: Value| TinShare::read(&share(returns)).unwrap().returns;
        assert_eq!(view(Value::Null), None);
        assert_eq!(view(json!({"view": "none"})), Some(ReturnsView::Nothing));
        assert_eq!(
            view(json!({"view": "all", "forms": []})),
            Some(ReturnsView::Everything)
        );
        assert_eq!(
            view(json!({"view": "forms", "forms": ["1701Q"]})),
            Some(ReturnsView::Forms(vec!["1701Q".into()]))
        );
        assert_eq!(view(json!({"view": "a later word"})), None);
        let shown = format!("{:?}", TinShare::read(&share(Value::Null)).unwrap());
        assert!(!shown.contains("firm@"), "{shown}");
    }

    #[tokio::test]
    async fn the_shares_are_read_and_a_choice_is_sent_whole() {
        let (url, seen) = serve(|request| match request.method.as_str() {
            "GET" => Answer::json(200, &json!({"grants": [share(json!({"view": "none"}))]})),
            _ => {
                let choice: Value = serde_json::from_str(&request.body).unwrap();
                Answer::json(200, &json!({"grant": share(choice)}))
            }
        });
        let account = submitter(&url, true, Vec::new());
        let shares = account.tin_shares("row-1").await.unwrap();
        assert_eq!(shares[0].email, "firm@example.test");
        let chosen = ReturnsView::Forms(vec!["1701Q".into(), "2550Q".into()]);
        let after = account.show_returns("row-1", "g-1", &chosen).await.unwrap();
        assert_eq!(after.returns, Some(chosen));
        let taken = account.show_returns("row-1", "g-1", &ReturnsView::Nothing);
        assert_eq!(taken.await.unwrap().returns, Some(ReturnsView::Nothing));
        // An id is one part of the path and nothing else.
        for (row, share) in [("../me", "g-1"), ("row-1", "g/1")] {
            let refused = account
                .show_returns(row, share, &ReturnsView::Nothing)
                .await;
            assert!(matches!(refused, Err(ReturnsError::NotFound)));
        }
        let paths: Vec<String> = (seen.lock().unwrap().iter())
            .map(|request| format!("{} {}", request.method, request.path))
            .collect();
        let shares = "/api/tax-profiles/row-1/grants";
        let returns = format!("PUT {shares}/g-1/returns");
        assert_eq!(paths, [format!("GET {shares}"), returns.clone(), returns]);
    }

    #[tokio::test]
    async fn a_list_with_a_share_that_cannot_be_read_is_not_shown_as_whole() {
        let (url, _) = serve(|_| Answer::json(200, &json!({"grants": [{"id": 5}]})));
        let list = submitter(&url, true, Vec::new()).tin_shares("row-1").await;
        assert!(matches!(list, Err(ReturnsError::Client(_))));
    }
}
