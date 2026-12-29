//! The returns an account keeps online, so that each of its devices has them
//! (relay-protocol.md, section 5.6). These are the calls alone: when a return
//! is saved, and what an answer means for the one on the device, is the
//! caller's.

use std::time::Duration;

use chrono::{DateTime, Utc};
use reqwest::Method;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::client::{ClientError, RawAnswer, Submitter, server_error};

const RETURNS_PATH: &str = "/api/returns";

/// A return is up to 512 KB, and the server lets the changes of an account
/// wait for each other.
const TIME: Duration = Duration::from_secs(60);

/// A refused save brings the whole stored return along.
const ERROR_LIMIT: usize = 1024 * 1024;

/// How a kept return stands, for the lists of other devices. Nothing is ever
/// sent because of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeptState {
    Draft,
    Queued,
    Filed,
}

impl KeptState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Queued => "queued",
            Self::Filed => "filed",
        }
    }

    pub fn from_wire(word: &str) -> Option<Self> {
        [Self::Draft, Self::Queued, Self::Filed]
            .into_iter()
            .find(|state| state.as_str() == word)
    }
}

/// A return as it is online. Times are Unix seconds.
#[derive(Clone, PartialEq)]
pub struct OnlineReturn {
    pub id: String,
    pub version: i64,
    pub changed_at: i64,
    pub kept: OnlineCopy,
}

#[derive(Clone, PartialEq)]
pub enum OnlineCopy {
    Here(HereOnline),
    /// Deleted by the person: it goes from every device.
    Deleted,
    /// The person stopped keeping returns online: the devices keep theirs.
    Stopped,
}

#[derive(Clone, PartialEq)]
pub struct HereOnline {
    /// The account's own row of the TIN.
    pub profile_id: String,
    pub form: String,
    pub period: String,
    pub state: KeptState,
    pub size: i64,
    /// Another account filed it for this one and handed it over.
    pub handed_over: bool,
    /// Only where one return was asked for, never in a list.
    pub content: Option<Value>,
}

impl std::fmt::Debug for OnlineReturn {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let kept = match &self.kept {
            OnlineCopy::Here(here) => here.state.as_str(),
            OnlineCopy::Deleted => "deleted",
            OnlineCopy::Stopped => "stopped",
        };
        f.debug_struct("OnlineReturn")
            .field("version", &self.version)
            .field("kept", &kept)
            .finish_non_exhaustive()
    }
}

/// One page of the list, the oldest change first.
#[derive(Clone, Debug, PartialEq)]
pub struct ReturnPage {
    /// Whether the account keeps returns online.
    pub on: bool,
    pub returns: Vec<OnlineReturn>,
    /// Where the next read begins.
    pub next: Option<String>,
    pub more: bool,
}

/// A return to be saved. `version` is the one it was made from, 0 for a new
/// return.
pub struct SaveReturn<'a> {
    pub id: &'a str,
    pub profile_id: &'a str,
    pub form: &'a str,
    pub period: &'a str,
    pub state: KeptState,
    pub version: i64,
    pub content: &'a Value,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SavedReturn {
    pub version: i64,
    /// Other returns online of the same TIN, form and period: the person
    /// chooses between them.
    pub same_return: Vec<String>,
}

/// Why a call about returns online did nothing.
#[derive(Debug, thiserror::Error)]
pub enum ReturnsError {
    #[error("returns are not kept online for this account")]
    Off,
    #[error("the account does not keep its returns online")]
    NotOn,
    #[error("the account has no such return or TIN")]
    NotFound,
    #[error("the TIN is not verified on the account")]
    TinNotVerified,
    /// Saved from another device meanwhile: what is online now, where the
    /// server says it.
    #[error("the return changed on another device")]
    Changed(Option<Box<OnlineReturn>>),
    /// The version saved before is not online any more: this device may have
    /// the only copy.
    #[error("the return is not online any more")]
    NotStored,
    /// The id is another TIN's or form's.
    #[error("the id belongs to another return")]
    AnotherReturn,
    #[error("the TIN has as many returns online as it can")]
    TooMany,
    #[error("the account's space for returns is full")]
    Full,
    #[error("the return is too large to keep online")]
    TooLarge,
    /// The owner of the TIN does not get this return: the server's code.
    #[error("the return was not handed over: {0}")]
    NotTaken(String),
    /// Not now: too many calls, or the server is busy.
    #[error("the server asks to wait")]
    Wait(Option<DateTime<Utc>>),
    /// The server does not take what this app sent, whenever it is sent.
    #[error("the server refused the return: {code} {field}")]
    Refused { code: String, field: String },
    #[error(transparent)]
    Client(ClientError),
}

impl ReturnsError {
    fn answered(status: u16, retry_after: Option<i64>, body: &Value) -> Self {
        let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
        let code = text(&body["error"]["code"]);
        match (status, code.as_str()) {
            (_, "returns_off") => Self::Off,
            (_, "returns_not_on") => Self::NotOn,
            (_, "tin_not_verified") => Self::TinNotVerified,
            (_, "version_conflict") => {
                Self::Changed(OnlineReturn::read(&body["current"]).map(Box::new))
            }
            (_, "not_stored") => Self::NotStored,
            (_, "another_return") => Self::AnotherReturn,
            (_, "owner_takes_none" | "not_filed" | "not_what_was_sent") => Self::NotTaken(code),
            (_, "too_many_returns") => Self::TooMany,
            (_, "storage_full") => Self::Full,
            (413, _) => Self::TooLarge,
            (404 | 405, _) => Self::NotFound,
            (429 | 500.., _) => match server_error(status, retry_after, body, Utc::now()) {
                ClientError::NotATry { wait_until, .. } => Self::Wait(wait_until),
                ClientError::Server { retry_after, .. } => Self::Wait(retry_after),
                other => Self::Client(other),
            },
            (400, _) => Self::Refused {
                code,
                field: text(&body["field"]),
            },
            _ => Self::Client(server_error(status, retry_after, body, Utc::now())),
        }
    }

    pub(crate) fn unreadable() -> Self {
        Self::Client(ClientError::Other("unreadable answer".into()))
    }
}

impl From<RawAnswer> for ReturnsError {
    fn from(answer: RawAnswer) -> Self {
        match answer {
            RawAnswer::Transport(error) => Self::Client(error),
            RawAnswer::Server {
                status,
                retry_after,
                body,
            } => Self::answered(status, retry_after, &body),
        }
    }
}

#[derive(Deserialize)]
struct WireReturn {
    id: String,
    version: i64,
    changed_at: i64,
    #[serde(default)]
    deleted: bool,
    #[serde(default)]
    stopped: bool,
}

#[derive(Deserialize)]
struct WireHere {
    tax_profile_id: String,
    form: String,
    period: String,
    state: String,
    #[serde(default)]
    size: i64,
    #[serde(default)]
    handed_over: bool,
    #[serde(default)]
    content: Option<Value>,
}

impl OnlineReturn {
    /// `None` for one this app cannot read, a state it does not know too.
    fn read(value: &Value) -> Option<Self> {
        let wire = WireReturn::deserialize(value).ok()?;
        let kept = match (wire.deleted, wire.stopped) {
            (true, true) => OnlineCopy::Stopped,
            (true, false) => OnlineCopy::Deleted,
            (false, _) => {
                let here = WireHere::deserialize(value).ok()?;
                OnlineCopy::Here(HereOnline {
                    state: KeptState::from_wire(&here.state)?,
                    profile_id: here.tax_profile_id,
                    form: here.form,
                    period: here.period,
                    size: here.size,
                    handed_over: here.handed_over,
                    content: here.content,
                })
            }
        };
        Some(Self {
            id: wire.id,
            version: wire.version,
            changed_at: wire.changed_at,
            kept,
        })
    }
}

impl ReturnPage {
    fn read(body: &Value) -> Option<Self> {
        let items = body["returns"].as_array()?;
        let returns: Vec<OnlineReturn> = items.iter().filter_map(OnlineReturn::read).collect();
        if returns.len() < items.len() {
            tracing::warn!(
                left_out = items.len() - returns.len(),
                "the returns online have entries this app cannot read"
            );
        }
        Some(Self {
            on: body["on"].as_bool().unwrap_or(false),
            returns,
            next: body["next"].as_str().map(str::to_owned),
            more: body["more"].as_bool().unwrap_or(false),
        })
    }
}

/// An id is one part of a path and nothing else.
pub(crate) fn is_plain_id(id: &str) -> bool {
    let plain = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'-';
    !id.is_empty() && id.bytes().all(plain)
}

fn return_path(id: &str) -> Result<String, ReturnsError> {
    match is_plain_id(id) {
        true => Ok(format!("{RETURNS_PATH}/{id}")),
        false => Err(ReturnsError::NotFound),
    }
}

fn owner_path(profile_id: &str) -> Result<String, ReturnsError> {
    match is_plain_id(profile_id) {
        true => Ok(format!(
            "{}/{profile_id}/owner-returns",
            crate::sharing::PROFILE_PATH
        )),
        false => Err(ReturnsError::NotFound),
    }
}

/// `path` from the marker of the page before.
fn after(path: &str, since: Option<&str>) -> String {
    let Some(since) = since else {
        return path.to_owned();
    };
    let query = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("since", since)
        .finish();
    format!("{path}?{query}")
}

impl Submitter {
    /// The person starts to keep returns online, or stops and leaves what is
    /// stored.
    pub async fn keep_returns_online(&self, on: bool) -> Result<(), ReturnsError> {
        let choice = json!({ "on": on });
        let answer = self
            .returns_call(Method::PUT, RETURNS_PATH, Some(&choice))
            .await;
        match on {
            true => answer.map(|_| ()),
            false => nothing_there(answer),
        }
    }

    /// What changed after `since`, without the content. A server from before
    /// this keeps no returns online: [`ReturnsError::Off`].
    pub async fn returns_online(&self, since: Option<&str>) -> Result<ReturnPage, ReturnsError> {
        let path = after(RETURNS_PATH, since);
        match self.returns_call(Method::GET, &path, None).await {
            Ok(body) => ReturnPage::read(&body).ok_or_else(ReturnsError::unreadable),
            Err(ReturnsError::NotFound) => Err(ReturnsError::Off),
            Err(error) => Err(error),
        }
    }

    /// The owner's returns that the account of the shared row `profile_id` may
    /// open, as [`Self::returns_online`] lists one's own.
    pub async fn owner_returns(
        &self,
        profile_id: &str,
        since: Option<&str>,
    ) -> Result<ReturnPage, ReturnsError> {
        let path = after(&owner_path(profile_id)?, since);
        let answer = self.returns_call(Method::GET, &path, None).await?;
        ReturnPage::read(&answer).ok_or_else(ReturnsError::unreadable)
    }

    /// One of them with its content.
    pub async fn owner_return(
        &self,
        profile_id: &str,
        id: &str,
    ) -> Result<OnlineReturn, ReturnsError> {
        if !is_plain_id(id) {
            return Err(ReturnsError::NotFound);
        }
        let path = format!("{}/{id}", owner_path(profile_id)?);
        let answer = self.returns_call(Method::GET, &path, None).await?;
        OnlineReturn::read(&answer["return"]).ok_or_else(ReturnsError::unreadable)
    }

    /// One return with its content.
    pub async fn return_online(&self, id: &str) -> Result<OnlineReturn, ReturnsError> {
        let answer = self
            .returns_call(Method::GET, &return_path(id)?, None)
            .await?;
        OnlineReturn::read(&answer["return"]).ok_or_else(ReturnsError::unreadable)
    }

    pub async fn save_return_online(
        &self,
        save: &SaveReturn<'_>,
    ) -> Result<SavedReturn, ReturnsError> {
        let body = json!({
            "tax_profile_id": save.profile_id,
            "form": save.form,
            "period": save.period,
            "state": save.state.as_str(),
            "version": save.version,
            "content": save.content,
        });
        let answer = self
            .returns_call(Method::PUT, &return_path(save.id)?, Some(&body))
            .await?;
        let version = answer["return"]["version"].as_i64();
        let same = answer["same_return"].as_array().into_iter().flatten();
        Ok(SavedReturn {
            version: version.ok_or_else(ReturnsError::unreadable)?,
            same_return: same.filter_map(Value::as_str).map(str::to_owned).collect(),
        })
    }

    /// Delete one return for every device, and the version its mark has.
    pub async fn delete_return_online(&self, id: &str, version: i64) -> Result<i64, ReturnsError> {
        let path = format!("{}?version={version}", return_path(id)?);
        let answer = self.returns_call(Method::DELETE, &path, None).await?;
        let version = answer["return"]["version"].as_i64();
        version.ok_or_else(ReturnsError::unreadable)
    }

    /// Stop keeping returns online and delete all that is stored there. The
    /// devices keep their copies.
    pub async fn delete_all_returns_online(&self) -> Result<(), ReturnsError> {
        nothing_there(self.returns_call(Method::DELETE, RETURNS_PATH, None).await)
    }

    pub(crate) async fn returns_call(
        &self,
        method: Method,
        path: &str,
        body: Option<&Value>,
    ) -> Result<Value, ReturnsError> {
        Ok(self
            .bearer_send_within(method, path, body, TIME, ERROR_LIMIT)
            .await?)
    }
}

/// A server from before this keeps no returns: stopping there is done.
fn nothing_there(answer: Result<Value, ReturnsError>) -> Result<(), ReturnsError> {
    match answer {
        Ok(_) | Err(ReturnsError::NotFound) => Ok(()),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::{Answer, serve, submitter};

    fn online(state: &str) -> Value {
        json!({"id": "r-1", "deleted": false, "tax_profile_id": "row-1", "form": "1701Qv2018",
               "period": "2026Q1", "state": state, "version": 3, "size": 20, "handed_over": false,
               "changed_at": 1777777777})
    }

    fn here(online: &OnlineReturn) -> &HereOnline {
        match &online.kept {
            OnlineCopy::Here(here) => here,
            _ => panic!("the return is here"),
        }
    }

    #[test]
    fn a_page_is_read_and_a_mark_says_whether_the_devices_keep_the_return() {
        let gone = |stopped: bool| {
            json!({"id": "r-2", "deleted": true, "stopped": stopped, "version": 4,
                                          "changed_at": 1777777778})
        };
        let page = ReturnPage::read(&json!({
            "returns": [online("filed"), gone(false), gone(true), online("looked at"), {"id": 5}],
            "next": "c-1", "more": true, "on": true
        }))
        .unwrap();
        assert!(page.on && page.more);
        assert_eq!(page.next.as_deref(), Some("c-1"));
        assert_eq!(page.returns.len(), 3, "what it cannot read is left out");
        assert_eq!(here(&page.returns[0]).state, KeptState::Filed);
        assert!(page.returns[1].kept == OnlineCopy::Deleted);
        assert!(page.returns[2].kept == OnlineCopy::Stopped);
        assert!(ReturnPage::read(&json!({"error": "no"})).is_none());
    }

    #[test]
    fn debug_shows_nothing_of_the_return() {
        let mut with_content = online("draft");
        with_content["content"] = json!({"form": {"taxpayer_name": "Juana Santos"}});
        let shown = format!("{:?}", OnlineReturn::read(&with_content).unwrap());
        for hidden in ["r-1", "2026Q1", "Juana"] {
            assert!(!shown.contains(hidden), "{shown}");
        }
    }

    #[tokio::test]
    async fn each_call_asks_what_the_protocol_says() {
        let (url, seen) = serve(|asked| {
            let body = match asked.method.as_str() {
                "GET" if asked.path.contains("since") => json!({"returns": [], "on": true}),
                "GET" => json!({"return": online("draft")}),
                "PUT" if asked.path.ends_with("r-1") => {
                    json!({"return": online("draft"), "same_return": ["r-9"]})
                }
                _ => json!({"return": {"id": "r-1", "deleted": true, "version": 4}}),
            };
            Answer::json(200, &body)
        });
        let account = submitter(&url, true, Vec::new());
        account.keep_returns_online(true).await.unwrap();
        account.returns_online(Some("a&b")).await.unwrap();
        account.return_online("r-1").await.unwrap();
        let content = json!({"record": {}, "form": {}});
        let save = SaveReturn {
            id: "r-1",
            profile_id: "row-1",
            form: "1701Qv2018",
            period: "2026Q1",
            state: KeptState::Draft,
            version: 2,
            content: &content,
        };
        let saved = account.save_return_online(&save).await.unwrap();
        assert_eq!(
            (saved.version, saved.same_return),
            (3, vec!["r-9".to_owned()])
        );
        assert_eq!(account.delete_return_online("r-1", 3).await.unwrap(), 4);
        account.delete_all_returns_online().await.unwrap();
        // An id is never more than one part of the path.
        let elsewhere = account.return_online("../me").await;
        assert!(matches!(elsewhere, Err(ReturnsError::NotFound)));

        let seen = seen.lock().unwrap();
        let asked: Vec<(&str, &str)> = seen
            .iter()
            .map(|asked| (asked.method.as_str(), asked.path.as_str()))
            .collect();
        assert_eq!(
            asked,
            [
                ("PUT", "/api/returns"),
                ("GET", "/api/returns?since=a%26b"),
                ("GET", "/api/returns/r-1"),
                ("PUT", "/api/returns/r-1"),
                ("DELETE", "/api/returns/r-1?version=3"),
                ("DELETE", "/api/returns"),
            ]
        );
        let body: Value = serde_json::from_str(&seen[3].body).unwrap();
        assert_eq!(
            body,
            json!({"tax_profile_id": "row-1", "form": "1701Qv2018", "period": "2026Q1",
                   "state": "draft", "version": 2, "content": {"record": {}, "form": {}}})
        );
    }

    #[tokio::test]
    async fn a_server_from_before_this_keeps_nothing_and_stopping_there_is_done() {
        let (url, _) = serve(|_| Answer::json(404, &json!({"error": {"code": "not_found"}})));
        let account = submitter(&url, true, Vec::new());
        let list = account.returns_online(None).await;
        assert!(matches!(list, Err(ReturnsError::Off)));
        account.keep_returns_online(false).await.unwrap();
        account.delete_all_returns_online().await.unwrap();
        let started = account.keep_returns_online(true).await;
        assert!(matches!(started, Err(ReturnsError::NotFound)));
    }

    #[tokio::test]
    async fn a_return_that_changed_elsewhere_comes_whole_with_the_refusal() {
        let (url, _) = serve(|_| {
            let mut current = online("draft");
            current["content"] = json!({"form": {"boxes": "x".repeat(500 * 1024)}, "record": {}});
            Answer::json(
                409,
                &json!({"error": {"code": "version_conflict", "message": "It changed."},
                        "current": current}),
            )
        });
        let refused = submitter(&url, true, Vec::new())
            .delete_return_online("r-1", 1)
            .await;
        let Err(ReturnsError::Changed(Some(current))) = refused else {
            panic!("it says what is online now");
        };
        assert_eq!(current.version, 3);
        assert!(here(&current).content.is_some());
    }

    #[test]
    fn a_server_without_returns_online_and_a_busy_one_are_told_apart() {
        let answered = |status: u16, body: Value| ReturnsError::answered(status, Some(7), &body);
        let named = |code: &str| json!({"error": {"code": code, "message": "No."}});
        assert!(matches!(answered(404, Value::Null), ReturnsError::NotFound));
        for (status, code) in [(429, "rate_limited"), (503, "busy"), (502, "")] {
            let ReturnsError::Wait(Some(until)) = answered(status, named(code)) else {
                panic!("{code} is no refusal");
            };
            assert!(until > Utc::now());
        }
        assert!(matches!(answered(413, Value::Null), ReturnsError::TooLarge));
        let mut refused = named("device_field");
        refused["field"] = json!("form.relay_pending");
        let ReturnsError::Refused { code, field } = answered(400, refused) else {
            panic!("the server does not take it");
        };
        assert_eq!(
            (code.as_str(), field.as_str()),
            ("device_field", "form.relay_pending")
        );
        assert!(matches!(
            answered(403, named("device_revoked")),
            ReturnsError::Client(ClientError::Server { .. })
        ));
    }
}
