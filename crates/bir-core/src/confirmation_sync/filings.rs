//! The account's filing record, read after each check for Mail. A server that
//! keeps no record, or does not answer, changes nothing on this device and
//! holds no return back.

use std::collections::{BTreeSet, HashMap};

use super::mail::Check;
use super::{feed_error_text, rate_limit_retry_after};
use crate::db::{AccountFiling, DbError, FilingFeed};
use crate::filings::tin_digits;

/// One check reads at most this many pages of a hundred. The rest waits.
const PAGES: usize = 20;
/// No server asks for a longer pause: a later time comes from a clock that was wrong.
const LONGEST_PAUSE: i64 = 60 * 60;

impl Check<'_> {
    pub(super) async fn read_filings(&self) {
        match self.walk_filings().await {
            Ok(true) => crate::ipc::post_db_changed(),
            Ok(false) => {}
            Err(error) => tracing::warn!("the filing record could not be kept: {error}"),
        }
    }

    /// Says whether anything here changed.
    async fn walk_filings(&self) -> Result<bool, DbError> {
        let now = chrono::Utc::now().timestamp();
        let mut feed = self.with_db(|db| db.filing_feed(self.server_url, self.account_key))?;
        let paused =
            (feed.retry_after).is_some_and(|until| (now + 1..now + LONGEST_PAUSE).contains(&until));
        if paused {
            return Ok(false);
        }
        feed.retry_after = None;
        let mut tin_of: Option<HashMap<String, String>> = None;
        let mut changed = false;
        for _ in 0..PAGES {
            let page = match self.reader.filings_page(feed.next.as_deref()).await {
                Ok(Some(page)) => page,
                Ok(None) => return Ok(changed),
                Err(error) => {
                    tracing::info!(
                        "the filing record was not read: {}",
                        feed_error_text(&error)
                    );
                    if self.signed_out() {
                        return Ok(changed);
                    }
                    // The rows of a feed that was never read are not kept as read.
                    if let Some(until) = rate_limit_retry_after(&error, now) {
                        feed.retry_after = until;
                        self.with_db(|db| {
                            db.store_filings(self.server_url, self.account_key, &feed, &[])
                        })?;
                    } else if super::bad_cursor(&error) && feed.next.is_some() {
                        // The next check begins at the first filing.
                        self.with_db(|db| {
                            db.store_filings(
                                self.server_url,
                                self.account_key,
                                &FilingFeed {
                                    next: None,
                                    ..feed.clone()
                                },
                                &[],
                            )
                        })?;
                    }
                    return Ok(changed);
                }
            };
            if self.signed_out() {
                return Ok(changed);
            }
            // Asked only now: a server without the record costs one question.
            if tin_of.is_none() {
                let Ok(tins) = self.reader.account_tins().await else {
                    return Ok(changed);
                };
                // An incomplete or old list does not say which rows are gone.
                if self.signed_out() || !tins.complete || tins.stale {
                    return Ok(changed);
                }
                let of_rows: HashMap<String, String> = (tins.rows.iter())
                    .map(|row| (row.id.clone(), tin_digits(&row.key)))
                    .collect();
                let rows: BTreeSet<String> = of_rows.keys().cloned().collect();
                let new_here = !rows.is_subset(&feed.rows);
                feed.rows = rows;
                tin_of = Some(of_rows);
                if new_here && feed.next.take().is_some() {
                    // The filings of a row that is new here are older than the cursor.
                    continue;
                }
            }
            let stuck = page.more && page.next == feed.next;
            let filings: Vec<AccountFiling> = (page.filings.into_iter())
                .filter_map(|filing| {
                    let tin = tin_of.as_ref()?.get(&filing.profile_id)?.clone();
                    Some(AccountFiling { tin, filing })
                })
                .collect();
            feed.next = page.next.or(feed.next);
            changed |= self.with_db(|db| {
                if page.from_start {
                    db.replace_filings(self.server_url, self.account_key, &feed, &filings)
                } else {
                    db.store_filings(self.server_url, self.account_key, &feed, &filings)
                }
            })?;
            if !page.more || stuck {
                break;
            }
        }
        Ok(changed)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::sync::{Arc, Mutex};

    use bir_submit::{AccountTins, ClientError, FiledBy, Filing, FilingPage, FilingState};

    use super::super::tests::account_tins;
    use super::super::{ConfirmationFeedReader, FeedPageFuture, MailFuture, TinsFuture};
    use super::*;
    use crate::db::Database;

    const SERVER: &str = "https://account.example";
    const ACCOUNT: &str = "user-1";

    /// Answers in their order, then as a server without a filing record.
    struct Server {
        tins: Mutex<AccountTins>,
        answers: Mutex<VecDeque<Result<Option<FilingPage>, ClientError>>>,
        asked: Mutex<Vec<String>>,
    }

    impl Server {
        fn new(answers: Vec<Result<Option<FilingPage>, ClientError>>) -> Self {
            Self {
                tins: Mutex::new(account_tins(true)),
                answers: Mutex::new(answers.into()),
                asked: Mutex::default(),
            }
        }

        fn answer(&self, answers: Vec<Result<Option<FilingPage>, ClientError>>) {
            *self.answers.lock().unwrap() = answers.into();
        }

        fn asked(&self) -> Vec<String> {
            std::mem::take(&mut self.asked.lock().unwrap())
        }
    }

    impl ConfirmationFeedReader for Server {
        fn account_tins<'a>(&'a self) -> TinsFuture<'a> {
            self.asked.lock().unwrap().push("tins".into());
            Box::pin(async move { Ok(self.tins.lock().unwrap().clone()) })
        }

        fn confirmations_page<'a>(&'a self, _cursor: Option<&'a str>) -> FeedPageFuture<'a> {
            unreachable!("only the filing record is read here")
        }

        fn filings_page<'a>(
            &'a self,
            since: Option<&'a str>,
        ) -> MailFuture<'a, Option<FilingPage>> {
            let asked = format!("filings {}", since.unwrap_or("-"));
            self.asked.lock().unwrap().push(asked);
            let answer = self.answers.lock().unwrap().pop_front();
            Box::pin(async move { answer.unwrap_or(Ok(None)) })
        }
    }

    fn page(row: &str, filings: &[(&str, FilingState)], next: &str, more: bool) -> FilingPage {
        let filings = filings.iter().map(|(id, state)| Filing {
            id: (*id).into(),
            profile_id: row.into(),
            form: "1701Q".into(),
            period: "2026Q1".into(),
            amended: Some(false),
            state: *state,
            by: FiledBy::You,
            until: None,
            filed_at: Some(1_772_500_000),
            changed_at: 1_772_500_000,
        });
        FilingPage {
            filings: filings.collect(),
            next: Some(next.into()),
            more,
            from_start: false,
        }
    }

    fn refused(status: u16, code: &str) -> ClientError {
        ClientError::Server {
            status,
            code: code.into(),
            message: "x".into(),
            retry_after: None,
            named: true,
        }
    }

    fn device() -> Arc<Mutex<Database>> {
        Arc::new(Mutex::new(Database::open_in_memory_for_tests().unwrap()))
    }

    async fn check(server: &Server, db: &Arc<Mutex<Database>>) {
        let check = Check {
            reader: server,
            server_url: SERVER,
            account_key: ACCOUNT,
            db,
            session: None,
        };
        check.read_filings().await;
    }

    fn kept(db: &Arc<Mutex<Database>>) -> Vec<(String, FilingState)> {
        let now = chrono::Utc::now().timestamp();
        let db = db.lock().unwrap();
        (db.account_filings(SERVER, ACCOUNT, now)
            .unwrap()
            .into_iter())
        .map(|known| (known.filing.id, known.filing.state))
        .collect()
    }

    #[tokio::test]
    async fn a_server_without_a_filing_record_is_asked_one_thing_and_changes_nothing() {
        let server = Server::new(vec![Ok(None)]);
        let db = device();
        check(&server, &db).await;
        assert_eq!(server.asked(), ["filings -"]);
        assert_eq!(kept(&db), []);
        let db = db.lock().unwrap();
        assert_eq!(
            db.filing_feed(SERVER, ACCOUNT).unwrap(),
            FilingFeed::default()
        );
        let name = crate::filings::ReturnName {
            tin: "12345678800000".into(),
            form: "1701Q".into(),
            period: "2026Q1".into(),
        };
        let question = db.filing_question(SERVER, ACCOUNT, &name, Some(false), 0);
        assert_eq!(question.unwrap(), None);
    }

    #[tokio::test]
    async fn every_page_is_read_once_and_the_next_check_goes_on_from_there() {
        let server = Server::new(vec![
            Ok(Some(page(
                "profile-1",
                &[("f-1", FilingState::Filed)],
                "c1",
                true,
            ))),
            Ok(Some(page(
                "profile-1",
                &[("f-2", FilingState::MaybeFiled)],
                "c2",
                false,
            ))),
        ]);
        let db = device();
        check(&server, &db).await;
        assert_eq!(server.asked(), ["filings -", "tins", "filings c1"]);
        assert_eq!(kept(&db).len(), 2);

        server.answer(vec![Ok(Some(page(
            "profile-1",
            &[("f-2", FilingState::Confirmed)],
            "c3",
            false,
        )))]);
        check(&server, &db).await;
        assert_eq!(server.asked(), ["filings c2", "tins"]);
        assert!(kept(&db).contains(&("f-2".into(), FilingState::Confirmed)));
        assert_eq!(kept(&db).len(), 2);
    }

    #[tokio::test]
    async fn a_new_tin_of_the_account_is_read_from_its_first_filing() {
        let server = Server::new(vec![Ok(Some(page("profile-1", &[], "c1", false)))]);
        let db = device();
        check(&server, &db).await;
        server.asked();

        server.tins.lock().unwrap().rows[0].id = "profile-2".into();
        server.answer(vec![
            Ok(Some(page("profile-2", &[], "c1", false))),
            Ok(Some(page(
                "profile-2",
                &[("f-1", FilingState::Filed)],
                "c1",
                false,
            ))),
        ]);
        check(&server, &db).await;
        assert_eq!(server.asked(), ["filings c1", "tins", "filings -"]);
        assert_eq!(kept(&db).len(), 1);
    }

    #[tokio::test]
    async fn a_page_from_the_start_replaces_what_was_held_and_the_next_ones_add_to_it() {
        let (filed, row) = (FilingState::Filed, "profile-1");
        let server = Server::new(vec![Ok(Some(page(
            row,
            &[("f-1", filed), ("f-2", filed)],
            "c1",
            false,
        )))]);
        let db = device();
        check(&server, &db).await;
        assert_eq!(kept(&db).len(), 2);

        let whole = FilingPage {
            from_start: true,
            ..page(row, &[("f-2", filed)], "d1", true)
        };
        server.answer(vec![
            Ok(Some(whole)),
            Ok(Some(page(row, &[("f-3", filed)], "d2", false))),
        ]);
        server.asked();
        check(&server, &db).await;
        assert_eq!(server.asked(), ["filings c1", "tins", "filings d1"]);
        assert_eq!(kept(&db), [("f-2".into(), filed), ("f-3".into(), filed)]);
    }

    #[tokio::test]
    async fn a_busy_server_is_left_alone_for_a_while() {
        let server = Server::new(vec![Err(refused(429, "rate_limited"))]);
        let db = device();
        check(&server, &db).await;
        check(&server, &db).await;
        assert_eq!(server.asked(), ["filings -"]);
        assert_eq!(kept(&db), []);
    }

    #[tokio::test]
    async fn a_page_marker_the_server_does_not_take_begins_again_at_the_first_filing() {
        let server = Server::new(vec![Ok(Some(page("profile-1", &[], "c1", false)))]);
        let db = device();
        check(&server, &db).await;
        server.answer(vec![Err(refused(400, "bad_request"))]);
        check(&server, &db).await;
        server.asked();
        check(&server, &db).await;
        assert_eq!(server.asked(), ["filings -"]);
    }

    #[tokio::test]
    async fn a_server_that_always_has_more_is_left_after_twenty_pages() {
        let pages = (0..30).map(|n| Ok(Some(page("profile-1", &[], &format!("c{n}"), true))));
        let server = Server::new(pages.collect());
        check(&server, &device()).await;
        assert_eq!(server.asked().len(), PAGES + 1);
    }
}
