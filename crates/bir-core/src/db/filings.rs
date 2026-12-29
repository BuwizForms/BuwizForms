//! What this device keeps of the account's filing record, and the returns that
//! wait for the person because they are on it.

use std::collections::{BTreeSet, HashSet};

use bir_submit::{FiledBy, Filing, FilingState};
use rusqlite::{Connection, OptionalExtension, params};

use super::{Database, DbError};
use crate::filings::{FilingStop, ReturnName};

/// Where the read of one account's record on one server stands.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FilingFeed {
    /// The cursor the next read begins at.
    pub next: Option<String>,
    /// The rows of the account whose filings were read from the first one on.
    pub rows: BTreeSet<String>,
    /// The server wants no question before this, in Unix seconds.
    pub retry_after: Option<i64>,
}

/// A filing with the TIN of its row.
#[derive(Clone, PartialEq, Eq)]
pub struct AccountFiling {
    /// Fourteen digits.
    pub tin: String,
    pub filing: Filing,
}

impl std::fmt::Debug for AccountFiling {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AccountFiling")
            .field("filing", &self.filing)
            .finish_non_exhaustive()
    }
}

impl AccountFiling {
    /// How it stands at `now`: a ticket nothing came of is not a filing.
    pub fn state_at(&self, now: i64) -> FilingState {
        match (self.filing.state, self.filing.until) {
            (FilingState::BeingFiled, Some(until)) if until <= now => FilingState::NotFiled,
            (state, _) => state,
        }
    }
}

const COLUMNS: &str = "tin, id, profile_id, form, period, amended, state, filed_by, until_unix,
    filed_at, changed_at";

fn filing_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<AccountFiling> {
    Ok(AccountFiling {
        tin: row.get(0)?,
        filing: Filing {
            id: row.get(1)?,
            profile_id: row.get(2)?,
            form: row.get(3)?,
            period: row.get(4)?,
            amended: row.get(5)?,
            state: FilingState::from_wire(&row.get::<_, String>(6)?),
            by: FiledBy::from_wire(&row.get::<_, String>(7)?),
            until: row.get(8)?,
            filed_at: row.get(9)?,
            changed_at: row.get(10)?,
        },
    })
}

impl Database {
    pub fn filing_feed(&self, server_url: &str, account_key: &str) -> Result<FilingFeed, DbError> {
        let feed = (self.conn)
            .query_row(
                "SELECT next, rows_json, retry_after_unix FROM account_filing_feed
                 WHERE server_url = ?1 AND account_key = ?2",
                params![server_url, account_key],
                |row| {
                    Ok(FilingFeed {
                        next: row.get(0)?,
                        rows: serde_json::from_str(&row.get::<_, String>(1)?).unwrap_or_default(),
                        retry_after: row.get(2)?,
                    })
                },
            )
            .optional()?;
        Ok(feed.unwrap_or_default())
    }

    /// Keep one page and where the read stands, in one commit. `filings` come
    /// oldest change first; the filings of rows that are not in `feed.rows`
    /// leave this device. Says whether anything of it is new here.
    pub fn store_filings(
        &self,
        server_url: &str,
        account_key: &str,
        feed: &FilingFeed,
        filings: &[AccountFiling],
    ) -> Result<bool, DbError> {
        self.keep_filings(server_url, account_key, feed, filings, false)
    }

    /// The first page of the whole record: what was held of the account before
    /// it leaves this device in the same commit. The pages after it go to
    /// [`Self::store_filings`].
    pub fn replace_filings(
        &self,
        server_url: &str,
        account_key: &str,
        feed: &FilingFeed,
        filings: &[AccountFiling],
    ) -> Result<bool, DbError> {
        self.keep_filings(server_url, account_key, feed, filings, true)
    }

    fn keep_filings(
        &self,
        server_url: &str,
        account_key: &str,
        feed: &FilingFeed,
        filings: &[AccountFiling],
        replace: bool,
    ) -> Result<bool, DbError> {
        let tx = self.conn.unchecked_transaction()?;
        let mut changed = false;
        if replace {
            changed |= tx.execute(
                "DELETE FROM account_filings WHERE server_url = ?1 AND account_key = ?2",
                params![server_url, account_key],
            )? > 0;
        }
        for AccountFiling { tin, filing } in filings {
            changed |= tx.execute(
                &format!(
                    "INSERT INTO account_filings (server_url, account_key, {COLUMNS})
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
                     ON CONFLICT (server_url, account_key, id) DO UPDATE SET
                        tin = excluded.tin, profile_id = excluded.profile_id,
                        form = excluded.form, period = excluded.period,
                        amended = excluded.amended, state = excluded.state,
                        filed_by = excluded.filed_by, until_unix = excluded.until_unix,
                        filed_at = excluded.filed_at, changed_at = excluded.changed_at
                     WHERE excluded.changed_at > account_filings.changed_at
                        OR (excluded.changed_at = account_filings.changed_at
                            AND excluded.state <> account_filings.state)"
                ),
                params![
                    server_url,
                    account_key,
                    tin,
                    filing.id,
                    filing.profile_id,
                    filing.form,
                    filing.period,
                    filing.amended,
                    filing.state.as_str(),
                    filing.by.as_str(),
                    filing.until,
                    filing.filed_at,
                    filing.changed_at,
                ],
            )? > 0;
            if filing.state == FilingState::NotFiled {
                forget_stop(&tx, tin, &filing.form, &filing.period)?;
            }
        }
        let rows_json = serde_json::to_string(&feed.rows)?;
        changed |= tx.execute(
            "DELETE FROM account_filings WHERE server_url = ?1 AND account_key = ?2
             AND profile_id NOT IN (SELECT value FROM json_each(?3))",
            params![server_url, account_key, rows_json],
        )? > 0;
        tx.execute(
            "INSERT OR REPLACE INTO account_filing_feed
                (server_url, account_key, next, rows_json, retry_after_unix)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                server_url,
                account_key,
                feed.next,
                rows_json,
                feed.retry_after
            ],
        )?;
        tx.commit()?;
        Ok(changed)
    }

    /// The account's filings that count at `now`, the newest change first.
    pub fn account_filings(
        &self,
        server_url: &str,
        account_key: &str,
        now: i64,
    ) -> Result<Vec<AccountFiling>, DbError> {
        let mut statement = self.conn.prepare(&format!(
            "SELECT {COLUMNS} FROM account_filings WHERE server_url = ?1 AND account_key = ?2
             ORDER BY changed_at DESC, id"
        ))?;
        let filings = statement
            .query_map(params![server_url, account_key], filing_from_row)?
            .collect::<Result<Vec<_>, _>>()?;
        Ok((filings.into_iter())
            .filter(|filing| filing.state_at(now) != FilingState::NotFiled)
            .collect())
    }

    /// What the person is asked before this return is queued: Buwiz stopped
    /// it once, or the record has another original of it. `amended` is the
    /// return's own answer; an amended return is asked nothing.
    pub fn filing_question(
        &self,
        server_url: &str,
        account_key: &str,
        name: &ReturnName,
        amended: Option<bool>,
        now: i64,
    ) -> Result<Option<String>, DbError> {
        if amended == Some(true) {
            return Ok(None);
        }
        let filings = self.account_filings(server_url, account_key, now)?;
        let mut known: Vec<&AccountFiling> = (filings.iter())
            .filter(|known| {
                known.tin == name.tin
                    && known.filing.form == name.form
                    && known.filing.period == name.period
                    && known.filing.amended != Some(true)
            })
            .collect();
        known.sort_by_key(|known| match known.filing.state {
            FilingState::Confirmed => 0,
            FilingState::Filed => 1,
            FilingState::MaybeFiled => 2,
            FilingState::Unknown => 3,
            FilingState::BeingFiled | FilingState::NotFiled => 4,
        });
        if let Some(known) = known.first() {
            return Ok(crate::filings::question(
                known.filing.state,
                known.filing.by,
            ));
        }
        let stop = self.filing_stop(name)?.filter(|stop| !stop.known);
        Ok(stop.map(|stop| {
            let message = match stop.reason.rsplit_once(" (") {
                Some((message, _)) => message,
                None => &stop.reason,
            };
            format!("{message} Continue only if this return is right all the same.")
        }))
    }

    /// The names of the returns that this device sent itself.
    pub fn names_sent_here(&self) -> Result<HashSet<ReturnName>, DbError> {
        let mut statement = self.conn.prepare(
            "SELECT json_extract(data_json, '$.submission_filename') FROM form_drafts
             WHERE status IN ('Submitted', 'Confirmed', 'Paid')",
        )?;
        let files = statement
            .query_map([], |row| row.get::<_, Option<String>>(0))?
            .collect::<Result<Vec<_>, _>>()?;
        Ok((files.into_iter().flatten())
            .filter_map(|file| ReturnName::of_file(&file))
            .collect())
    }

    /// The return waits for the person: Buwiz said that it is on record.
    pub fn keep_filing_stop(&self, name: &ReturnName, reason: &str) -> Result<(), DbError> {
        self.conn.execute(
            "INSERT OR REPLACE INTO filing_stops (tin, form, period, reason, known)
             VALUES (?1, ?2, ?3, ?4, 0)",
            params![name.tin, name.form, name.period, reason],
        )?;
        Ok(())
    }

    pub fn filing_stop(&self, name: &ReturnName) -> Result<Option<FilingStop>, DbError> {
        let stop = (self.conn)
            .query_row(
                "SELECT reason, known FROM filing_stops
                 WHERE tin = ?1 AND form = ?2 AND period = ?3",
                params![name.tin, name.form, name.period],
                |row| {
                    Ok(FilingStop {
                        reason: row.get(0)?,
                        known: row.get(1)?,
                    })
                },
            )
            .optional()?;
        Ok(stop)
    }

    /// The person was told that the return is on record and sends it all the
    /// same. No assistant may call this for them.
    pub fn send_although_on_record(&self, name: &ReturnName) -> Result<(), DbError> {
        self.conn.execute(
            "INSERT INTO filing_stops (tin, form, period, reason, known)
             VALUES (?1, ?2, ?3, '', 1)
             ON CONFLICT (tin, form, period) DO UPDATE SET known = 1",
            params![name.tin, name.form, name.period],
        )?;
        Ok(())
    }

    /// The return went, or its filing is off the record.
    pub fn forget_filing_stop(&self, name: &ReturnName) -> Result<(), DbError> {
        forget_stop(&self.conn, &name.tin, &name.form, &name.period)
    }
}

fn forget_stop(conn: &Connection, tin: &str, form: &str, period: &str) -> Result<(), DbError> {
    conn.execute(
        "DELETE FROM filing_stops WHERE tin = ?1 AND form = ?2 AND period = ?3",
        params![tin, form, period],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const TIN: &str = "00022233600000";

    fn filing(id: &str, row: &str, state: FilingState, changed_at: i64) -> AccountFiling {
        AccountFiling {
            tin: TIN.into(),
            filing: Filing {
                id: id.into(),
                profile_id: row.into(),
                form: "1701Q".into(),
                period: "2026Q1".into(),
                amended: Some(false),
                state,
                by: FiledBy::You,
                until: (state == FilingState::BeingFiled).then_some(500),
                filed_at: None,
                changed_at,
            },
        }
    }

    fn name() -> ReturnName {
        ReturnName {
            tin: TIN.into(),
            form: "1701Q".into(),
            period: "2026Q1".into(),
        }
    }

    fn feed(rows: &[&str]) -> FilingFeed {
        FilingFeed {
            next: Some("c-1".into()),
            rows: rows.iter().map(|row| (*row).to_owned()).collect(),
            retry_after: None,
        }
    }

    #[test]
    fn the_newest_change_of_a_filing_stays() {
        let db = Database::open_in_memory_for_tests().unwrap();
        let store = |filings: &[AccountFiling]| {
            db.store_filings("s", "a", &feed(&["row-1", "row-2"]), filings)
                .unwrap()
        };
        assert!(store(&[
            filing("f-1", "row-1", FilingState::Filed, 200),
            filing("f-2", "row-2", FilingState::BeingFiled, 300),
        ]));
        assert!(!store(&[filing(
            "f-1",
            "row-1",
            FilingState::BeingFiled,
            100
        )]));
        let states = |now| -> Vec<FilingState> {
            let kept = db.account_filings("s", "a", now).unwrap();
            kept.iter().map(|filing| filing.filing.state).collect()
        };
        assert_eq!(states(400), [FilingState::BeingFiled, FilingState::Filed]);
        assert_eq!(states(500), [FilingState::Filed], "its ticket ran out");
        assert!(db.account_filings("s", "another", 400).unwrap().is_empty());
        assert_eq!(db.filing_feed("s", "a").unwrap(), feed(&["row-1", "row-2"]));

        // A share that ended takes its filings along.
        assert!(db.store_filings("s", "a", &feed(&["row-2"]), &[]).unwrap());
        assert_eq!(states(400), [FilingState::BeingFiled]);
    }

    #[test]
    fn the_person_is_asked_about_another_original_and_never_about_an_amended_return() {
        let db = Database::open_in_memory_for_tests().unwrap();
        let ask = |amended| db.filing_question("s", "a", &name(), amended, 400).unwrap();
        assert_eq!(ask(Some(false)), None);
        db.keep_filing_stop(&name(), "It was filed. (already_filed)")
            .unwrap();
        assert!(ask(None).unwrap().starts_with("It was filed. Continue"));
        assert_eq!(ask(Some(true)), None);
        db.send_although_on_record(&name()).unwrap();
        assert_eq!(ask(Some(false)), None);

        let filings = [
            filing("f-1", "row-1", FilingState::BeingFiled, 300),
            filing("f-2", "row-1", FilingState::Filed, 200),
        ];
        db.store_filings("s", "a", &feed(&["row-1"]), &filings)
            .unwrap();
        assert!(
            ask(Some(false))
                .unwrap()
                .contains("already filed from your account")
        );
        assert_eq!(ask(Some(true)), None);
        assert_eq!(
            db.filing_question("s", "another", &name(), Some(false), 400)
                .unwrap(),
            None
        );
        let mut amended = filing("f-2", "row-1", FilingState::Filed, 350);
        amended.filing.amended = Some(true);
        db.store_filings("s", "a", &feed(&["row-1"]), &[amended])
            .unwrap();
        assert!(
            ask(None).unwrap().contains("being filed"),
            "the original only"
        );
    }

    #[test]
    fn a_stop_stays_until_the_person_answers_or_the_filing_is_off_the_record() {
        let db = Database::open_in_memory_for_tests().unwrap();
        assert_eq!(db.filing_stop(&name()).unwrap(), None);
        let reason = "It was filed. (already_filed)";
        db.keep_filing_stop(&name(), reason).unwrap();
        let stop = |known| FilingStop {
            reason: reason.into(),
            known,
        };
        assert_eq!(db.filing_stop(&name()).unwrap(), Some(stop(false)));
        db.send_although_on_record(&name()).unwrap();
        assert_eq!(db.filing_stop(&name()).unwrap(), Some(stop(true)));

        let gone = filing("f-1", "row-1", FilingState::NotFiled, 200);
        db.store_filings("s", "a", &feed(&["row-1"]), &[gone])
            .unwrap();
        assert_eq!(db.filing_stop(&name()).unwrap(), None);
    }
}
