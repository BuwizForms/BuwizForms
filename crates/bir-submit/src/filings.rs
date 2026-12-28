//! The account's filing record: which returns of its TINs were filed, from
//! whichever device or account. A server from before the record (404), or one
//! that answers something else there, has nothing to say, and nothing here
//! holds a return back for it.

use serde::Deserialize;
use serde_json::Value;

use crate::client::{ClientError, Submitter};

const FILINGS_PATH: &str = "/api/filings";

/// How a send stands on the server's record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FilingState {
    BeingFiled,
    /// The send broke off: the BIR may have the return.
    MaybeFiled,
    Filed,
    Confirmed,
    NotFiled,
    /// A state this app does not know: never read as "not filed".
    Unknown,
}

impl FilingState {
    pub fn from_wire(word: &str) -> Self {
        match word {
            "being_filed" => Self::BeingFiled,
            "maybe_filed" => Self::MaybeFiled,
            "filed" => Self::Filed,
            "confirmed" => Self::Confirmed,
            "not_filed" => Self::NotFiled,
            _ => Self::Unknown,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::BeingFiled => "being_filed",
            Self::MaybeFiled => "maybe_filed",
            Self::Filed => "filed",
            Self::Confirmed => "confirmed",
            Self::NotFiled => "not_filed",
            Self::Unknown => "unknown",
        }
    }
}

/// Who sent it, as far as the server says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FiledBy {
    You,
    Owner,
    AnotherAccount,
}

impl FiledBy {
    pub fn from_wire(word: &str) -> Self {
        match word {
            "you" => Self::You,
            "owner" => Self::Owner,
            _ => Self::AnotherAccount,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::You => "you",
            Self::Owner => "owner",
            Self::AnotherAccount => "another_account",
        }
    }
}

/// One return on the record. `form` is without its version. Times are Unix
/// seconds.
#[derive(Clone, PartialEq, Eq)]
pub struct Filing {
    pub id: String,
    /// The reading account's own row of the TIN.
    pub profile_id: String,
    pub form: String,
    pub period: String,
    /// `None` when the server does not know.
    pub amended: Option<bool>,
    pub state: FilingState,
    pub by: FiledBy,
    /// Until when a return counts as being filed.
    pub until: Option<i64>,
    pub filed_at: Option<i64>,
    pub changed_at: i64,
}

impl std::fmt::Debug for Filing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Filing")
            .field("form", &self.form)
            .field("state", &self.state)
            .field("by", &self.by)
            .finish_non_exhaustive()
    }
}

/// One page of the record, the oldest change first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FilingPage {
    pub filings: Vec<Filing>,
    /// Where the next read begins.
    pub next: Option<String>,
    pub more: bool,
    /// This page and the ones after it are the whole record: they replace
    /// what was held before.
    pub from_start: bool,
}

#[derive(Deserialize)]
struct WireFiling {
    id: String,
    tax_profile_id: String,
    form: String,
    period: String,
    #[serde(default)]
    amended: Option<bool>,
    state: String,
    #[serde(default)]
    by: String,
    #[serde(default)]
    until: Option<i64>,
    #[serde(default)]
    filed_at: Option<i64>,
    changed_at: i64,
}

impl From<WireFiling> for Filing {
    fn from(wire: WireFiling) -> Self {
        Self {
            state: FilingState::from_wire(&wire.state),
            by: FiledBy::from_wire(&wire.by),
            id: wire.id,
            profile_id: wire.tax_profile_id,
            form: wire.form,
            period: wire.period,
            amended: wire.amended,
            until: wire.until,
            filed_at: wire.filed_at,
            changed_at: wire.changed_at,
        }
    }
}

impl Submitter {
    /// What changed on the record after `since`; `None` when the server has
    /// no such record.
    pub async fn filings(&self, since: Option<&str>) -> Result<Option<FilingPage>, ClientError> {
        let path = match since {
            None => FILINGS_PATH.to_owned(),
            Some(since) => {
                let query = url::form_urlencoded::Serializer::new(String::new())
                    .append_pair("since", since)
                    .finish();
                format!("{FILINGS_PATH}?{query}")
            }
        };
        match self.bearer_get(&path).await {
            Ok(body) => Ok(parse_page(body)),
            Err(ClientError::Server {
                status: 404 | 405, ..
            }) => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// The person says that a send which broke off never reached the BIR.
    pub async fn filing_not_arrived(&self, id: &str) -> Result<(), ClientError> {
        let plain = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'-';
        if id.is_empty() || !id.bytes().all(plain) {
            return Err(ClientError::Other(
                "this return is not on the record".into(),
            ));
        }
        let path = format!("{FILINGS_PATH}/{id}/not-arrived");
        self.bearer_send(reqwest::Method::POST, &path, None)
            .await
            .map(|_| ())
    }
}

/// `None` for an answer that is not a page of the record. An entry that
/// cannot be read is left out.
fn parse_page(body: Value) -> Option<FilingPage> {
    let items = body.get("filings")?.as_array()?;
    let filings: Vec<Filing> = (items.iter())
        .filter_map(|item| WireFiling::deserialize(item).ok())
        .map(Filing::from)
        .collect();
    if filings.len() < items.len() {
        tracing::warn!(
            left_out = items.len() - filings.len(),
            "the filing record has entries this app cannot read"
        );
    }
    Some(FilingPage {
        filings,
        next: body["next"].as_str().map(str::to_owned),
        more: body["more"].as_bool().unwrap_or(false),
        from_start: body["from_start"].as_bool().unwrap_or(false),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn entry(state: &str) -> Value {
        json!({"id": "f-1", "tax_profile_id": "row-1", "form": "1701Q", "period": "2026Q1",
               "amended": false, "state": state, "by": "you", "until": null,
               "filed_at": 1777777777, "changed_at": 1777777778})
    }

    #[test]
    fn a_page_is_read_and_a_new_state_is_never_not_filed() {
        let page = parse_page(json!({
            "filings": [entry("filed"), entry("looked_at"), {"id": 5}], "next": "c-1", "more": true,
            "from_start": true
        }))
        .unwrap();
        let states: Vec<FilingState> = page.filings.iter().map(|filing| filing.state).collect();
        assert_eq!(states, [FilingState::Filed, FilingState::Unknown]);
        assert_eq!(page.next.as_deref(), Some("c-1"));
        assert!(page.more && page.from_start);
        assert_eq!(page.filings[0].by, FiledBy::You);
    }

    #[test]
    fn an_answer_of_another_shape_is_no_record() {
        for body in [
            json!({}),
            json!([]),
            json!({"filings": null}),
            json!("<html>"),
        ] {
            assert_eq!(parse_page(body), None);
        }
    }

    #[test]
    fn debug_shows_no_id_and_no_period() {
        let page = parse_page(json!({"filings": [entry("filed")]})).unwrap();
        let shown = format!("{page:?}");
        assert!(
            !shown.contains("f-1") && !shown.contains("2026Q1"),
            "{shown}"
        );
    }
}
