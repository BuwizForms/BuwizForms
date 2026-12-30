//! A return that this account filed for the owner of a TIN shared with it goes
//! to the owner whole (relay-protocol.md, section 5.6). The server names the
//! filings that wait for it and takes only the return that was sent.

use reqwest::Method;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::client::Submitter;
use crate::returns::{ReturnsError, is_plain_id};

const WAITING_PATH: &str = "/api/filings/to-hand-over";

/// A filing whose owner takes the return and does not have it yet.
#[derive(Clone, PartialEq, Eq, Deserialize)]
pub struct ToHandOver {
    pub id: String,
    /// The send's ticket: by it this device finds the return.
    pub ticket: String,
}

/// One page, the oldest change first.
#[derive(Clone, PartialEq, Eq)]
pub struct HandOverPage {
    pub filings: Vec<ToHandOver>,
    /// Where the next read begins.
    pub next: Option<String>,
    pub more: bool,
}

impl HandOverPage {
    fn read(body: &Value) -> Option<Self> {
        let items = body["filings"].as_array()?;
        Some(Self {
            // One without a ticket is of a send that is gone: nothing finds it.
            filings: (items.iter())
                .filter_map(|item| ToHandOver::deserialize(item).ok())
                .collect(),
            next: body["next"].as_str().map(str::to_owned),
            more: body["more"].as_bool().unwrap_or(false),
        })
    }
}

impl Submitter {
    /// The filings that wait to be handed over. A server from before this
    /// has none: [`ReturnsError::NotFound`].
    pub async fn filings_to_hand_over(
        &self,
        since: Option<&str>,
    ) -> Result<HandOverPage, ReturnsError> {
        let path = match since {
            None => WAITING_PATH.to_owned(),
            Some(since) => {
                let query = url::form_urlencoded::Serializer::new(String::new())
                    .append_pair("since", since)
                    .finish();
                format!("{WAITING_PATH}?{query}")
            }
        };
        let answer = self.returns_call(Method::GET, &path, None).await?;
        HandOverPage::read(&answer).ok_or_else(ReturnsError::unreadable)
    }

    /// Give the owner the return of filing `id`. Said again, it is done
    /// already.
    pub async fn hand_filing_over(&self, id: &str, content: &Value) -> Result<(), ReturnsError> {
        if !is_plain_id(id) {
            return Err(ReturnsError::NotFound);
        }
        let path = format!("/api/filings/{id}/return");
        let body = json!({ "content": content });
        self.returns_call(Method::PUT, &path, Some(&body))
            .await
            .map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::{Answer, serve, submitter};

    #[tokio::test]
    async fn what_waits_is_read_and_a_return_is_given_whole() {
        let (url, seen) = serve(|request| match request.method.as_str() {
            "GET" => Answer::json(
                200,
                &json!({"filings": [{"id": "f-1", "ticket": "t-1", "form": "1701Q"}, {"id": "f-2", "ticket": null}],
                        "next": "a b", "more": true}),
            ),
            _ => Answer::json(200, &json!({"handed_over": true})),
        });
        let account = submitter(&url, true, Vec::new());
        let page = account.filings_to_hand_over(None).await.unwrap();
        assert_eq!((page.filings.len(), page.more), (1, true));
        assert_eq!(page.filings[0].ticket, "t-1");
        account
            .filings_to_hand_over(page.next.as_deref())
            .await
            .unwrap();
        let content = json!({"record": {}, "filed": {"submitted_payload": "the file"}, "form": {}});
        account.hand_filing_over("f-1", &content).await.unwrap();
        let refused = account.hand_filing_over("f/1", &content).await;
        assert!(matches!(refused, Err(ReturnsError::NotFound)));

        let seen = seen.lock().unwrap();
        let paths: Vec<&str> = seen.iter().map(|request| request.path.as_str()).collect();
        assert_eq!(
            paths,
            [
                "/api/filings/to-hand-over",
                "/api/filings/to-hand-over?since=a+b",
                "/api/filings/f-1/return"
            ]
        );
        let sent: Value = serde_json::from_str(&seen[2].body).unwrap();
        assert_eq!(sent, json!({ "content": content }));
    }

    #[tokio::test]
    async fn a_return_the_owner_does_not_get_is_told_from_a_server_that_is_busy() {
        for (status, code, not_taken) in [
            (403, "owner_takes_none", true),
            (409, "not_filed", true),
            (409, "not_what_was_sent", true),
            (503, "busy", false),
        ] {
            let error = json!({"error": {"code": code, "message": "No."}});
            let (url, _) = serve(move |_| Answer::json(status, &error));
            let account = submitter(&url, true, Vec::new());
            let refused = account.hand_filing_over("f-1", &json!({})).await;
            assert_eq!(
                matches!(refused, Err(ReturnsError::NotTaken(said)) if said == code),
                not_taken,
                "{code}"
            );
        }
    }
}
