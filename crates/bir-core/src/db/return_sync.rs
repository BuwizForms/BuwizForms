//! How the returns here and those the account keeps online stand to each other:
//! what was read last, which versions of them are the same, and the copies from
//! online that are not in the rows yet. A copy is stored before the reading
//! moves on, and leaves only when it is in the rows, so nothing is lost when
//! the app ends in between.

use bir_submit::{KeptState, OnlineCopy, OnlineReturn, TinKey};
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params};
use serde_json::Value;

use super::amendment_snapshots::{
    NewAmendmentSnapshot, SnapshotPayloadSource, insert_amendment_snapshot,
};
use super::{Database, DbError};
use crate::filings::{tin_digits, without_version};
use crate::forms::FilingStatus;
use crate::forms::agent::AgentFormKind;
use crate::forms::queueable::period_column;
use crate::returns::{
    KeptReturn, PaidMark, ReturnPlace, device_part, fingerprint, is_numbered, kept_return,
    number_of, paid_mark_of, return_place, same_return, saved_from_kept, typed,
};
use crate::returns_proof::{boxes_of_file, proved};

/// A row of `form_drafts` whose filing another device sent: nothing here waits
/// for its confirmation.
pub(super) const FILED_ELSEWHERE_SQL: &str = "(id IN (SELECT draft_id FROM saved_returns
    WHERE draft_id IS NOT NULL AND filed_elsewhere = (CASE WHEN json_valid(data_json)
        THEN coalesce(json_extract(data_json, '$.filing_generation'), 1) END)))";

/// The account on its server, whose returns these are.
#[derive(Clone, Copy)]
pub struct AccountScope<'a> {
    pub server_url: &'a str,
    pub account_key: &'a str,
}

/// Where the reading stands.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReturnFeed {
    /// Whether the account keeps returns online; `None` where the server does
    /// not offer it.
    pub on: Option<bool>,
    /// The server says that the account cannot turn it on now.
    pub cannot_start: bool,
    /// Whether it keeps the forms and tax facts of the years too; `None` where
    /// the server does not offer it.
    pub facts: Option<bool>,
    pub next: Option<String>,
    /// The server wants no question before this, in Unix seconds.
    pub wait_until: Option<i64>,
}

/// Why a return is not the same here and online.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Waiting {
    /// Changed here and on another device: the person chooses.
    Choose,
    /// Another return of the same form and period is here: the person chooses.
    SamePeriod,
    /// It is on the screen now.
    OnScreen,
    /// It is queued here.
    Queued,
    /// Its taxpayer is not on this device yet.
    NoTaxpayer,
    /// Another account filed it for this one, and what it says is not what
    /// the BIR has: only the file that was sent is shown.
    HandedOver,
    /// This version of the app cannot read it.
    Unreadable,
    /// Online it is gone, and this may be the only copy.
    NotStored,
    TinNotVerified,
    TooMany,
    Full,
    TooLarge,
    /// The server does not take what this version of the app sends.
    Refused,
}

impl Waiting {
    const ALL: [Self; 13] = [
        Self::Choose,
        Self::SamePeriod,
        Self::OnScreen,
        Self::Queued,
        Self::NoTaxpayer,
        Self::HandedOver,
        Self::Unreadable,
        Self::NotStored,
        Self::TinNotVerified,
        Self::TooMany,
        Self::Full,
        Self::TooLarge,
        Self::Refused,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Choose => "choose",
            Self::SamePeriod => "same_period",
            Self::OnScreen => "on_screen",
            Self::Queued => "queued",
            Self::NoTaxpayer => "no_taxpayer",
            Self::HandedOver => "handed_over",
            Self::Unreadable => "unreadable",
            Self::NotStored => "not_stored",
            Self::TinNotVerified => "tin_not_verified",
            Self::TooMany => "too_many",
            Self::Full => "full",
            Self::TooLarge => "too_large",
            Self::Refused => "refused",
        }
    }

    fn read(word: Option<String>) -> Option<Self> {
        let word = word?;
        Self::ALL
            .into_iter()
            .find(|waiting| waiting.as_str() == word)
    }
}

/// A return from online that is not in the rows yet. No `Debug`: it holds the
/// return.
#[derive(Clone)]
pub struct ReturnCopy {
    pub online: OnlineReturn,
    /// Of the account's row it belongs to, fourteen digits.
    pub tin: String,
    pub waiting: Option<Waiting>,
}

impl ReturnCopy {
    /// What another account handed over, until the owner changed it: only the
    /// owner's own devices say when a return was sent.
    fn is_from_another_account(&self) -> bool {
        let OnlineCopy::Here(here) = &self.online.kept else {
            return false;
        };
        let unsaid = |content: &Value| content["filed"]["submitted_at"].is_null();
        here.handed_over
            && here.state == KeptState::Filed
            && here.content.as_ref().is_some_and(unsaid)
    }

    /// What the BIR has of a return that waits as [`Waiting::HandedOver`].
    pub fn boxes_of_file(&self) -> Vec<(String, String)> {
        let OnlineCopy::Here(here) = &self.online.kept else {
            return Vec::new();
        };
        let file = (here.content.as_ref())
            .and_then(|content| content["filed"]["submitted_payload"].as_str());
        match (AgentFormKind::from_code(without_version(&here.form)), file) {
            (Some(kind), Some(file)) => boxes_of_file(kind, file),
            _ => Vec::new(),
        }
    }
}

/// A return here that may differ from online. No `Debug`: it holds the return.
pub struct ToSave {
    pub return_id: String,
    pub tin: String,
    /// With its version, as its file name has it.
    pub form: String,
    pub period: String,
    /// Of the one online that it was made from.
    pub version: i64,
    /// `None`: this return is never kept online.
    pub kept: Option<KeptReturn>,
    /// The same as online already.
    pub same: bool,
    pub waiting: Option<Waiting>,
    changes: i64,
}

struct Row {
    id: i64,
    kind: AgentFormKind,
    status: String,
    saved: Value,
    paid: Option<PaidMark>,
    changes: i64,
}

impl Row {
    fn kept(&self) -> Option<KeptReturn> {
        kept_return(self.kind, &self.saved, self.paid.as_ref())
    }

    fn is_filed(&self) -> bool {
        (self.kept()).is_some_and(|kept| kept.state == KeptState::Filed)
    }
}

#[derive(Default)]
struct Link {
    version: i64,
    fingerprint: Option<String>,
}

/// How the account keeps its returns, for Settings.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReturnsOnline {
    /// `None`: the server does not offer it.
    pub on: Option<bool>,
    /// The account cannot turn it on now.
    pub cannot_start: bool,
    /// The person answered the question, here or on another device.
    pub answered: bool,
    /// Whether it keeps the forms and tax facts of the years; `None` where the
    /// server does not offer it.
    pub facts: Option<bool>,
    /// The person answered the question for those alone.
    pub facts_answered: bool,
    /// Returns that are online and here.
    pub kept: usize,
    /// Changed here, and not looked at yet.
    pub to_save: usize,
    /// Every return that waits, by its reason.
    pub waiting: Vec<Waiting>,
}

/// What became of a return the person wants gone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReturnDeleted {
    Yes,
    /// It is queued: that is taken back first.
    Queued,
    NotHere,
}

/// A return that is not the same here and on the account, for the person.
#[derive(Clone, Debug, PartialEq)]
pub struct ReturnDiffers {
    pub return_id: String,
    pub why: Waiting,
    /// The row here that it stands against.
    pub draft_id: i64,
    pub total: Option<f64>,
    /// The account's version that this one is held against; 0 for none.
    pub version: i64,
    /// `None`: it was deleted there, or is no longer stored.
    pub online: Option<ReturnElsewhere>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ReturnElsewhere {
    /// Unix time.
    pub changed_at: i64,
    pub filed: bool,
    pub total: Option<f64>,
}

/// A link's mark: the return is gone here, and goes online with the next check.
const DELETING: &str = "deleting";

fn answered_key(scope: AccountScope) -> String {
    format!(
        "returns_online_answered:{}:{}",
        scope.server_url, scope.account_key
    )
}

fn facts_answered_key(scope: AccountScope) -> String {
    format!(
        "year_facts_online_answered:{}:{}",
        scope.server_url, scope.account_key
    )
}

impl Database {
    pub fn returns_online(&self, scope: AccountScope) -> Result<ReturnsOnline, DbError> {
        let ReturnFeed {
            on,
            cannot_start,
            facts,
            ..
        } = self.return_feed(scope)?;
        let kept: i64 = self.conn.query_row(
            "SELECT count(*) FROM return_links l JOIN saved_returns s ON s.return_id = l.return_id
             WHERE l.server_url = ?1 AND l.account_key = ?2 AND l.fingerprint IS NOT NULL
               AND l.version > 0 AND s.draft_id IS NOT NULL",
            params![scope.server_url, scope.account_key],
            |row| row.get(0),
        )?;
        let waiting = self.waiting_returns(scope)?;
        let mut to_save = 0;
        if on == Some(true) {
            for row in self.returns_to_look_at(scope)? {
                let saved = self.return_to_save(scope, row)?;
                let waits = |id: &String| waiting.iter().any(|(waits, _)| waits == id);
                to_save += usize::from(saved.is_some_and(|saved| {
                    saved.kept.is_some() && !saved.same && !waits(&saved.return_id)
                }));
            }
        }
        Ok(ReturnsOnline {
            on,
            cannot_start,
            answered: self.get_setting(&answered_key(scope))?.is_some(),
            facts,
            facts_answered: self.get_setting(&facts_answered_key(scope))?.is_some(),
            kept: usize::try_from(kept).unwrap_or_default(),
            to_save,
            waiting: waiting.into_iter().map(|(_, waiting)| waiting).collect(),
        })
    }

    /// The person answered the question; it is not asked here again.
    pub fn returns_question_answered(&self, scope: AccountScope) -> Result<(), DbError> {
        self.set_setting(&answered_key(scope), "1")
    }

    /// The person answered whether the years' tax facts are kept too.
    pub fn years_question_answered(&self, scope: AccountScope) -> Result<(), DbError> {
        self.set_setting(&facts_answered_key(scope), "1")
    }

    /// The server was told whether it keeps the forms and tax facts of the
    /// years, beside the returns.
    pub fn years_are_kept(&self, scope: AccountScope, facts: bool) -> Result<(), DbError> {
        self.returns_are_kept(scope, true)?;
        let feed = ReturnFeed {
            facts: Some(facts),
            ..self.return_feed(scope)?
        };
        self.store_returns_read(scope, &feed, &[])?;
        self.years_question_answered(scope)?;
        // Read again with the next check, however lately they were.
        self.conn.execute(
            "UPDATE year_lists SET read_at_unix = 0 WHERE server_url = ?1 AND account_key = ?2",
            params![scope.server_url, scope.account_key],
        )?;
        Ok(())
    }

    /// The server was told whether it keeps the returns.
    pub fn returns_are_kept(&self, scope: AccountScope, on: bool) -> Result<(), DbError> {
        let before = self.return_feed(scope)?;
        let feed = ReturnFeed {
            on: Some(on),
            // Stopping takes that yes back too.
            facts: before.facts.map(|facts| facts && on),
            // A check is due at once: another device may have returns there.
            wait_until: Some(0),
            ..before
        };
        self.store_returns_read(scope, &feed, &[])
    }

    /// Delete one return here. Where it is online too, it goes there and from
    /// every other device with the next check. The filed original of an
    /// amended return stays in the history of its period.
    pub fn delete_return(
        &self,
        scope: Option<AccountScope>,
        draft_id: i64,
    ) -> Result<ReturnDeleted, DbError> {
        let Some(row) = self.row(draft_id)? else {
            return Ok(ReturnDeleted::NotHere);
        };
        if row.status == "Queued" {
            return Ok(ReturnDeleted::Queued);
        }
        let id = self.return_id(draft_id)?;
        let tx = Transaction::new_unchecked(&self.conn, TransactionBehavior::Immediate)?;
        if let (Some(scope), Some(id)) = (scope, &id) {
            let version = self.known_return_version(scope, id)?;
            if version > 0 {
                agree(&tx, scope, id, version, None, None)?;
                mark_deleting(&tx, scope, id)?;
            }
            forget_copy(&tx, scope, id)?;
        }
        tx.execute("DELETE FROM form_drafts WHERE id = ?1", [draft_id])?;
        tx.commit()?;
        Ok(ReturnDeleted::Yes)
    }

    /// The returns that are gone here and not yet online, with the version the
    /// person deleted.
    pub fn returns_to_delete(&self, scope: AccountScope) -> Result<Vec<(String, i64)>, DbError> {
        let mut statement = self.conn.prepare(
            "SELECT return_id, version FROM return_links
             WHERE server_url = ?1 AND account_key = ?2 AND waiting = ?3 ORDER BY return_id",
        )?;
        let of = params![scope.server_url, scope.account_key, DELETING];
        let rows = statement.query_map(of, |row| Ok((row.get(0)?, row.get(1)?)))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn return_is_deleted(
        &self,
        scope: AccountScope,
        id: &str,
        version: i64,
    ) -> Result<(), DbError> {
        agree(&self.conn, scope, id, version, None, None)
    }

    pub fn return_feed(&self, scope: AccountScope) -> Result<ReturnFeed, DbError> {
        let feed = (self.conn)
            .query_row(
                "SELECT kept_online, next, wait_until_unix, cannot_start, facts FROM return_feed
                 WHERE server_url = ?1 AND account_key = ?2",
                params![scope.server_url, scope.account_key],
                |row| {
                    Ok(ReturnFeed {
                        on: row.get(0)?,
                        next: row.get(1)?,
                        wait_until: row.get(2)?,
                        cannot_start: row.get(3)?,
                        facts: row.get(4)?,
                    })
                },
            )
            .optional()?;
        Ok(feed.unwrap_or_default())
    }

    /// Keep where the reading stands together with what it brought. While the
    /// account keeps the returns, the person has answered, on whatever device.
    pub fn store_returns_read(
        &self,
        scope: AccountScope,
        feed: &ReturnFeed,
        copies: &[ReturnCopy],
    ) -> Result<(), DbError> {
        let tx = Transaction::new_unchecked(&self.conn, TransactionBehavior::Immediate)?;
        tx.execute(
            "INSERT OR REPLACE INTO return_feed
                (server_url, account_key, kept_online, next, wait_until_unix, cannot_start, facts)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                scope.server_url,
                scope.account_key,
                feed.on,
                feed.next,
                feed.wait_until,
                feed.cannot_start,
                feed.facts
            ],
        )?;
        if feed.on == Some(true) {
            self.returns_question_answered(scope)?;
        }
        if feed.facts == Some(true) {
            self.years_question_answered(scope)?;
        }
        for copy in copies {
            keep_copy(&tx, scope, copy)?;
        }
        tx.commit()?;
        Ok(())
    }

    /// The version online that this device read last of a return, waiting
    /// beside its row or in it; 0 for one it never saw.
    pub fn known_return_version(&self, scope: AccountScope, id: &str) -> Result<i64, DbError> {
        let sql = "SELECT coalesce(
            (SELECT version FROM return_copies
             WHERE server_url = ?1 AND account_key = ?2 AND return_id = ?3),
            (SELECT version FROM return_links
             WHERE server_url = ?1 AND account_key = ?2 AND return_id = ?3), 0)";
        let of = params![scope.server_url, scope.account_key, id];
        Ok(self.conn.query_row(sql, of, |row| row.get(0))?)
    }

    pub fn return_copies(&self, scope: AccountScope) -> Result<Vec<ReturnCopy>, DbError> {
        let mut statement = self.conn.prepare(
            "SELECT return_id, version, changed_at, mark, form, state, handed_over, content_json,
                    tin, waiting
             FROM return_copies WHERE server_url = ?1 AND account_key = ?2
             ORDER BY changed_at, return_id",
        )?;
        let copies = statement.query_map(params![scope.server_url, scope.account_key], |row| {
            let mark: Option<String> = row.get(3)?;
            let state: String = row.get(5)?;
            let content: Option<String> = row.get(7)?;
            let kept = match mark.as_deref() {
                Some("stopped") => OnlineCopy::Stopped,
                Some(_) => OnlineCopy::Deleted,
                None => OnlineCopy::Here(bir_submit::HereOnline {
                    profile_id: String::new(),
                    form: row.get(4)?,
                    period: String::new(),
                    state: KeptState::from_wire(&state).unwrap_or(KeptState::Draft),
                    size: 0,
                    handed_over: row.get(6)?,
                    content: content.and_then(|content| serde_json::from_str(&content).ok()),
                }),
            };
            Ok(ReturnCopy {
                online: OnlineReturn {
                    id: row.get(0)?,
                    version: row.get(1)?,
                    changed_at: row.get(2)?,
                    kept,
                },
                tin: row.get(8)?,
                waiting: Waiting::read(row.get(9)?),
            })
        })?;
        Ok(copies.collect::<Result<_, _>>()?)
    }

    /// Bring one copy into the rows, or say why it waits beside them.
    /// `on_screen` says whether the person has a row open.
    pub fn settle_return_copy(
        &self,
        scope: AccountScope,
        copy: &ReturnCopy,
        on_screen: &dyn Fn(i64) -> bool,
    ) -> Result<Option<Waiting>, DbError> {
        if copy.is_from_another_account() && self.row_of_return(&copy.online.id)?.is_none() {
            if copy.waiting == Some(Waiting::HandedOver) {
                return Ok(copy.waiting);
            }
            // Written first: a return that ends the app is not worked out
            // again at its next start.
            self.conn.execute(
                "UPDATE return_copies SET waiting = ?4
                 WHERE server_url = ?1 AND account_key = ?2 AND return_id = ?3",
                params![
                    scope.server_url,
                    scope.account_key,
                    copy.online.id,
                    Waiting::HandedOver.as_str()
                ],
            )?;
        }
        let tx = Transaction::new_unchecked(&self.conn, TransactionBehavior::Immediate)?;
        let waiting = self.settle(&tx, scope, copy, on_screen)?;
        match waiting {
            None => forget_copy(&tx, scope, &copy.online.id)?,
            Some(waiting) => {
                tx.execute(
                    "UPDATE return_copies SET waiting = ?4
                     WHERE server_url = ?1 AND account_key = ?2 AND return_id = ?3",
                    params![
                        scope.server_url,
                        scope.account_key,
                        copy.online.id,
                        waiting.as_str()
                    ],
                )?;
            }
        }
        tx.commit()?;
        Ok(waiting)
    }

    fn settle(
        &self,
        tx: &Transaction<'_>,
        scope: AccountScope,
        copy: &ReturnCopy,
        on_screen: &dyn Fn(i64) -> bool,
    ) -> Result<Option<Waiting>, DbError> {
        let id = copy.online.id.as_str();
        let link = self.return_link(scope, id)?;
        let row = self.row_of_return(id)?;
        let here = match &copy.online.kept {
            OnlineCopy::Stopped => {
                // The row stays, and goes online again on this version once
                // the person wants that.
                agree(tx, scope, id, copy.online.version, None, None)?;
                return Ok(None);
            }
            OnlineCopy::Deleted => None,
            OnlineCopy::Here(here) => Some(here),
        };
        // Only what is as it was when both sides were the same may be
        // written over.
        let mine = row.as_ref().and_then(Row::kept);
        let untouched = mine
            .as_ref()
            .is_none_or(|kept| link.fingerprint.as_deref() == Some(fingerprint(kept).as_str()));
        if let Some(row) = &row {
            if row.status == "Queued" {
                return Ok(Some(Waiting::Queued));
            }
            if on_screen(row.id) {
                return Ok(Some(Waiting::OnScreen));
            }
        }
        let Some(here) = here else {
            if let Some(row) = &row {
                if !untouched {
                    return Ok(Some(Waiting::Choose));
                }
                tx.execute("DELETE FROM form_drafts WHERE id = ?1", [row.id])?;
            }
            agree(tx, scope, id, copy.online.version, None, None)?;
            return Ok(None);
        };
        let to_prove = row.is_none() && copy.is_from_another_account();

        // What this device would make of it.
        let (Some(kind), Some(content)) = (
            AgentFormKind::from_code(without_version(&here.form)),
            here.content.as_ref(),
        ) else {
            return Ok(Some(Waiting::Unreadable));
        };
        let confirmed = !content["filed"]["confirmed_at"].is_null();
        let mut status = match (here.state, confirmed) {
            (KeptState::Filed, true) => FilingStatus::Confirmed,
            (KeptState::Filed, false) => FilingStatus::Submitted,
            // Queued on another device: that one sends it.
            (KeptState::Draft | KeptState::Queued, _) => FilingStatus::Draft,
        };
        let read = |number: u32| {
            let saved = saved_from_kept(kind, content, status.clone(), number)?;
            let (saved, place) = typed(kind, &saved)?;
            match to_prove {
                true => proved(kind, &saved).map(|ours| (ours, place)),
                false => Some((saved, place)),
            }
        };
        let not_read = match to_prove {
            true => Waiting::HandedOver,
            false => Waiting::Unreadable,
        };
        let of_row = row.as_ref().and_then(|row| number_of(&row.saved));
        let Some((mut saved, mut place)) = read(of_row.unwrap_or(1)) else {
            return Ok(Some(not_read));
        };
        if TinKey::parse(&place.tin).map(|key| tin_digits(&key)) != Some(copy.tin.clone()) {
            return Ok(Some(Waiting::Unreadable));
        }
        if self.get_profile_by_tin(&place.tin)?.is_none() {
            return Ok(Some(Waiting::NoTaxpayer));
        }
        let paid = paid_mark_of(content);
        let theirs = kept_return(kind, &saved, paid.as_ref());
        let agreed = theirs.as_ref().map(fingerprint);

        if is_numbered(kind) && of_row.is_none() {
            let next =
                self.next_open_ended_period_number(&place.tin, kind.form_code(), place.year)?;
            let Some(numbered) = read(next) else {
                return Ok(Some(not_read));
            };
            (saved, place) = numbered;
        }
        let year = i64::from(place.year);
        let column = period_column(&place.period);
        let key = place.period.to_period_key();
        let beside = other_row(tx, kind, &place.tin, year, column, &key, row.as_ref())?;
        if let Some(beside) = beside {
            // Made on two devices before they met. The same boxes are one
            // return; else the person chooses.
            let beside = self.row(beside)?;
            let same = (beside.as_ref().and_then(Row::kept).as_ref())
                .zip(theirs.as_ref())
                .is_some_and(|(mine, theirs)| same_return(mine, theirs));
            if !same || row.is_some() {
                return Ok(Some(Waiting::SamePeriod));
            }
            let Some(beside) = beside else {
                return Ok(Some(Waiting::SamePeriod));
            };
            let own: Option<String> = self.return_id(beside.id)?;
            let own_online = match &own {
                Some(own) => self.return_link(scope, own)?.version > 0,
                None => false,
            };
            if own_online {
                return Ok(Some(Waiting::SamePeriod));
            }
            tx.execute(
                "UPDATE saved_returns SET return_id = ?1 WHERE draft_id = ?2",
                params![id, beside.id],
            )?;
            agree(tx, scope, id, copy.online.version, agreed.as_deref(), None)?;
            return Ok(None);
        }

        let marks_alone = (mine.as_ref().zip(theirs.as_ref()))
            .is_some_and(|(mine, theirs)| same_return(mine, theirs));
        if !untouched && !marks_alone {
            return Ok(Some(Waiting::Choose));
        }
        // The BIR confirmed it once, whoever wrote last: a confirmation that
        // is only here stays, and goes online next.
        if let Some(row) = &row
            && marks_alone
            && !confirmed
            && !row.saved["confirmed_at"].is_null()
            && ["Confirmed", "Paid"].contains(&row.status.as_str())
        {
            status = super::drafts::filing_status_from_db(&row.status);
            saved["status"] = row.saved["status"].clone();
            saved["confirmed_at"] = row.saved["confirmed_at"].clone();
        }
        let generation = |saved: &Value| saved["filing_generation"].as_i64().unwrap_or(1);
        let theirs_filed = here.state == KeptState::Filed;
        let draft_id = match &row {
            Some(row) => {
                if row.is_filed() && !theirs_filed {
                    keep_original(tx, row, &place.tin, year, &key)?;
                }
                if row.is_filed() == theirs_filed
                    && let Some(saved) = saved.as_object_mut()
                {
                    saved.extend(device_part(&row.saved));
                }
                row.id
            }
            None => {
                tx.execute(
                    "INSERT INTO form_drafts (tin, form_code, taxable_year, quarter, data_json)
                     VALUES (?1, ?2, ?3, ?4, '{}')",
                    params![place.tin, kind.form_code(), year, column],
                )?;
                let draft_id = tx.last_insert_rowid();
                tx.execute(
                    "DELETE FROM saved_returns WHERE return_id = ?1 AND draft_id IS NULL",
                    [id],
                )?;
                tx.execute(
                    "UPDATE saved_returns SET return_id = ?1 WHERE draft_id = ?2",
                    params![id, draft_id],
                )?;
                draft_id
            }
        };
        saved["id"] = draft_id.into();
        tx.execute(
            "UPDATE form_drafts
             SET tin = ?2, taxable_year = ?3, quarter = ?4, period_key = ?5, status = ?6,
                 data_json = ?7, updated_at = datetime('now')
             WHERE id = ?1",
            params![
                draft_id,
                place.tin,
                year,
                column,
                key,
                super::drafts::filing_status_to_db(&status),
                serde_json::to_string(&saved)?
            ],
        )?;
        if theirs_filed && !row.as_ref().is_some_and(Row::is_filed) {
            tx.execute(
                "UPDATE saved_returns SET filed_elsewhere = ?2, handed_over = ?3 WHERE draft_id = ?1",
                params![
                    draft_id,
                    generation(&saved),
                    to_prove.then(|| generation(&saved))
                ],
            )?;
        }
        if let Some(paid) = &paid {
            self.keep_paid_mark(draft_id, paid)?;
        }
        // A later word on the payment that is here goes online next.
        let now_here = self.row(draft_id)?;
        let same = (now_here.as_ref().and_then(Row::kept))
            .is_some_and(|kept| Some(fingerprint(&kept)) == agreed);
        let seen = now_here.filter(|_| same).map(|row| row.changes);
        agree(tx, scope, id, copy.online.version, agreed.as_deref(), seen)?;
        Ok(None)
    }

    /// The rows whose last change was not looked at yet, oldest first. One
    /// with a copy beside it waits for that.
    pub fn returns_to_look_at(&self, scope: AccountScope) -> Result<Vec<i64>, DbError> {
        let mut statement = self.conn.prepare(
            "SELECT s.draft_id FROM saved_returns s
             JOIN form_drafts f ON f.id = s.draft_id
             LEFT JOIN return_links l
               ON l.server_url = ?1 AND l.account_key = ?2 AND l.return_id = s.return_id
             WHERE l.changes_seen IS NOT s.changes
               AND NOT EXISTS (SELECT 1 FROM return_copies c WHERE c.server_url = ?1
                               AND c.account_key = ?2 AND c.return_id = s.return_id)
             ORDER BY s.draft_id",
        )?;
        let rows = statement.query_map(params![scope.server_url, scope.account_key], |row| {
            row.get(0)
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Whether something changed here that belongs online, and the person
    /// paused for a moment. One that waits is tried with the next full check.
    pub fn returns_are_due(&self, now: i64) -> Result<bool, DbError> {
        let returns = self.conn.query_row(
            "SELECT EXISTS (
                SELECT 1 FROM return_feed
                WHERE kept_online IS NOT NULL AND wait_until_unix <= ?1
             ) OR EXISTS (
                SELECT 1 FROM return_feed d
                JOIN return_links l ON l.server_url = d.server_url
                    AND l.account_key = d.account_key AND l.waiting = 'deleting'
                WHERE d.kept_online IS NOT NULL AND coalesce(d.wait_until_unix, 0) <= ?1
             ) OR EXISTS (
                SELECT 1 FROM return_feed d
                JOIN saved_returns s ON s.draft_id IS NOT NULL
                JOIN form_drafts f ON f.id = s.draft_id
                LEFT JOIN return_links l ON l.server_url = d.server_url
                    AND l.account_key = d.account_key AND l.return_id = s.return_id
                WHERE d.kept_online = 1 AND coalesce(d.wait_until_unix, 0) <= ?1
                  AND l.changes_seen IS NOT s.changes AND l.waiting IS NULL
                  AND NOT EXISTS (SELECT 1 FROM return_copies c WHERE c.return_id = s.return_id)
                  AND coalesce(unixepoch(f.updated_at), 0) <= ?1 - 10)",
            [now],
            |row| row.get(0),
        )?;
        Ok(returns || self.years_are_due(now)?)
    }

    pub fn return_to_save(
        &self,
        scope: AccountScope,
        draft_id: i64,
    ) -> Result<Option<ToSave>, DbError> {
        let (Some(row), Some(return_id)) = (self.row(draft_id)?, self.return_id(draft_id)?) else {
            return Ok(None);
        };
        let link = self.return_link(scope, &return_id)?;
        let kept = row.kept();
        let Some(ReturnPlace { tin, form, period }) = return_place(row.kind, &row.saved) else {
            tracing::warn!("a saved return of {} has no name", row.kind.form_code());
            return Ok(None);
        };
        Ok(Some(ToSave {
            same: kept.as_ref().map(fingerprint) == link.fingerprint,
            kept,
            return_id,
            tin,
            form,
            period,
            version: link.version,
            changes: row.changes,
            waiting: None,
        }))
    }

    /// `saved` is online as `version` now, or it need not be.
    pub fn return_is_saved(
        &self,
        scope: AccountScope,
        saved: &ToSave,
        version: i64,
    ) -> Result<(), DbError> {
        let print = saved.kept.as_ref().map(fingerprint);
        let id = &saved.return_id;
        agree(
            &self.conn,
            scope,
            id,
            version,
            print.as_deref(),
            Some(saved.changes),
        )
    }

    /// `saved` stays on this device for now. It is tried again with the next
    /// check, and one that is too large or refused with its next change.
    pub fn return_waits(
        &self,
        scope: AccountScope,
        saved: &ToSave,
        waiting: Waiting,
    ) -> Result<(), DbError> {
        let until_changed = matches!(
            waiting,
            Waiting::TooLarge | Waiting::Refused | Waiting::NotStored
        );
        self.conn.execute(
            "INSERT INTO return_links
                (server_url, account_key, return_id, version, waiting, changes_seen)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT (server_url, account_key, return_id) DO UPDATE SET
                waiting = excluded.waiting, changes_seen = excluded.changes_seen",
            params![
                scope.server_url,
                scope.account_key,
                saved.return_id,
                saved.version,
                waiting.as_str(),
                until_changed.then_some(saved.changes)
            ],
        )?;
        Ok(())
    }

    /// This version cannot read the row: it stays on this device until its
    /// next change.
    pub fn return_cannot_be_read(&self, scope: AccountScope, draft_id: i64) -> Result<(), DbError> {
        self.conn.execute(
            "INSERT INTO return_links
                (server_url, account_key, return_id, version, waiting, changes_seen)
             SELECT ?1, ?2, return_id, 0, ?4, changes FROM saved_returns WHERE draft_id = ?3
             ON CONFLICT (server_url, account_key, return_id) DO UPDATE SET
                waiting = excluded.waiting, changes_seen = excluded.changes_seen",
            params![
                scope.server_url,
                scope.account_key,
                draft_id,
                Waiting::Unreadable.as_str()
            ],
        )?;
        Ok(())
    }

    /// The id is another return's online: this one gets a new one.
    pub fn rename_return(&self, scope: AccountScope, return_id: &str) -> Result<(), DbError> {
        let tx = Transaction::new_unchecked(&self.conn, TransactionBehavior::Immediate)?;
        tx.execute(
            "DELETE FROM return_links
             WHERE server_url = ?1 AND account_key = ?2 AND return_id = ?3",
            params![scope.server_url, scope.account_key, return_id],
        )?;
        tx.execute(
            "UPDATE saved_returns SET return_id = ?2 WHERE return_id = ?1",
            params![return_id, uuid::Uuid::new_v4().to_string()],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// The returns that wait here, with the reason: those from online first.
    pub fn waiting_returns(&self, scope: AccountScope) -> Result<Vec<(String, Waiting)>, DbError> {
        let mut statement = self.conn.prepare(
            "SELECT return_id, waiting FROM return_copies
             WHERE server_url = ?1 AND account_key = ?2 AND waiting IS NOT NULL
             UNION ALL
             SELECT l.return_id, l.waiting FROM return_links l
             JOIN saved_returns s ON s.return_id = l.return_id AND s.draft_id IS NOT NULL
             WHERE l.server_url = ?1 AND l.account_key = ?2 AND l.waiting IS NOT NULL",
        )?;
        let rows = statement.query_map(params![scope.server_url, scope.account_key], |row| {
            Ok((row.get(0)?, Waiting::read(row.get(1)?)))
        })?;
        let mut waiting = Vec::new();
        for row in rows {
            let (id, reason) = row?;
            waiting.extend(reason.map(|reason| (id, reason)));
        }
        Ok(waiting)
    }

    /// The person keeps the return as it is here: it goes online on the
    /// version of the copy that waited, or as new where online has none.
    pub fn keep_return_here(&self, scope: AccountScope, return_id: &str) -> Result<(), DbError> {
        let tx = Transaction::new_unchecked(&self.conn, TransactionBehavior::Immediate)?;
        let copy: Option<i64> = tx
            .query_row(
                "SELECT version FROM return_copies
                 WHERE server_url = ?1 AND account_key = ?2 AND return_id = ?3",
                params![scope.server_url, scope.account_key, return_id],
                |row| row.get(0),
            )
            .optional()?;
        agree(&tx, scope, return_id, copy.unwrap_or(0), None, None)?;
        forget_copy(&tx, scope, return_id)?;
        tx.commit()?;
        Ok(())
    }

    /// The person takes the return from online instead of the one here. A
    /// queued return and one on the screen stay until they no longer are.
    pub fn take_return_from_online(
        &self,
        scope: AccountScope,
        copy: &ReturnCopy,
        on_screen: &dyn Fn(i64) -> bool,
    ) -> Result<Option<Waiting>, DbError> {
        let id = copy.online.id.as_str();
        if let Some(kept) = self.row_of_return(id)?.as_ref().and_then(Row::kept) {
            // As if nothing had changed here since both were the same.
            let link = self.return_link(scope, id)?;
            let print = fingerprint(&kept);
            agree(&self.conn, scope, id, link.version, Some(&print), None)?;
        }
        self.settle_return_copy(scope, copy, on_screen)
    }

    /// The returns here that differ from the account's, those that wait for the
    /// person and those that wait for the page or the queue.
    pub fn returns_that_differ(&self, scope: AccountScope) -> Result<Vec<ReturnDiffers>, DbError> {
        let copies = self.return_copies(scope)?;
        let mut differ = Vec::new();
        for (return_id, why) in self.waiting_returns(scope)? {
            let copy = copies.iter().find(|copy| copy.online.id == return_id);
            let draft_id = match (why, copy) {
                (Waiting::SamePeriod, Some(copy)) => self.row_beside(copy)?,
                (Waiting::Choose | Waiting::OnScreen | Waiting::Queued, Some(_))
                | (Waiting::NotStored, None) => self.row_of_return(&return_id)?.map(|row| row.id),
                _ => None,
            };
            let Some(draft_id) = draft_id else {
                continue;
            };
            differ.push(ReturnDiffers {
                return_id,
                why,
                draft_id,
                total: self.draft_amount_payable(draft_id)?,
                version: version_of(copy),
                online: copy.and_then(elsewhere),
            });
        }
        Ok(differ)
    }

    /// The person's answer for a return that waits for one, with the account's
    /// `version` they looked at. The other one is gone from every device. Says
    /// why it could not be done yet: a newer version is looked at first.
    pub fn settle_difference(
        &self,
        scope: AccountScope,
        return_id: &str,
        version: i64,
        keep_here: bool,
        on_screen: &dyn Fn(i64) -> bool,
    ) -> Result<Option<Waiting>, DbError> {
        let waiting = self.waiting_returns(scope)?;
        let Some((_, why)) = waiting.into_iter().find(|(id, _)| id == return_id) else {
            return Ok(None);
        };
        let copies = self.return_copies(scope)?;
        let copy = copies.iter().find(|copy| copy.online.id == return_id);
        if version_of(copy) != version {
            return Ok(Some(why));
        }
        match (why, copy, keep_here) {
            (Waiting::Choose, Some(_), true) | (Waiting::NotStored, None, true) => {
                self.keep_return_here(scope, return_id)?;
                Ok(None)
            }
            (Waiting::Choose, Some(copy), false) => {
                // Said before anything is written, so the question stays.
                let row = self.row_of_return(return_id)?;
                if row.is_some_and(|row| on_screen(row.id)) {
                    return Ok(Some(Waiting::OnScreen));
                }
                self.take_return_from_online(scope, copy, on_screen)
            }
            (Waiting::SamePeriod, Some(copy), true) => {
                if let Some(row) = self.row_of_return(return_id)? {
                    let refused = self.remove_row(scope, row.id, on_screen)?;
                    if refused.is_some() {
                        return Ok(refused);
                    }
                }
                self.delete_online(scope, return_id, copy.online.version)?;
                Ok(None)
            }
            (Waiting::SamePeriod, Some(copy), false) => {
                if let Some(beside) = self.row_beside(copy)? {
                    let refused = self.remove_row(scope, beside, on_screen)?;
                    if refused.is_some() {
                        return Ok(refused);
                    }
                }
                self.settle_return_copy(scope, copy, on_screen)
            }
            (Waiting::NotStored, None, false) => match self.row_of_return(return_id)? {
                Some(row) => self.remove_row(scope, row.id, on_screen),
                None => Ok(None),
            },
            _ => Ok(Some(why)),
        }
    }

    fn remove_row(
        &self,
        scope: AccountScope,
        draft_id: i64,
        on_screen: &dyn Fn(i64) -> bool,
    ) -> Result<Option<Waiting>, DbError> {
        if on_screen(draft_id) {
            return Ok(Some(Waiting::OnScreen));
        }
        let deleted = self.delete_return(Some(scope), draft_id)?;
        Ok((deleted == ReturnDeleted::Queued).then_some(Waiting::Queued))
    }

    /// A return of the account goes from there with the next check.
    fn delete_online(
        &self,
        scope: AccountScope,
        return_id: &str,
        version: i64,
    ) -> Result<(), DbError> {
        let tx = Transaction::new_unchecked(&self.conn, TransactionBehavior::Immediate)?;
        agree(&tx, scope, return_id, version, None, None)?;
        mark_deleting(&tx, scope, return_id)?;
        forget_copy(&tx, scope, return_id)?;
        tx.commit()?;
        Ok(())
    }

    /// The row here at the period of a copy from the account.
    fn row_beside(&self, copy: &ReturnCopy) -> Result<Option<i64>, DbError> {
        let own = self.row_of_return(&copy.online.id)?;
        let Some((kind, saved)) = saved_copy(copy) else {
            return Ok(None);
        };
        let Some((_, place)) = typed(kind, &saved) else {
            return Ok(None);
        };
        other_row(
            &self.conn,
            kind,
            &place.tin,
            i64::from(place.year),
            period_column(&place.period),
            &place.period.to_period_key(),
            own.as_ref(),
        )
    }

    /// Whether another account sent the filing of row `draft_id`.
    pub fn is_filed_by_another_account(&self, draft_id: i64) -> Result<bool, DbError> {
        Ok(self.conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM saved_returns s JOIN form_drafts f ON f.id = s.draft_id
                WHERE f.id = ?1 AND s.handed_over = coalesce(
                    json_extract(f.data_json, '$.filing_generation'), 1))",
            [draft_id],
            |row| row.get(0),
        )?)
    }

    /// What another account filed is confirmed once the account's record says
    /// so: a return that was handed over has its filing's name.
    pub fn confirm_what_others_filed(&self, scope: AccountScope) -> Result<bool, DbError> {
        let confirmed = self.conn.execute(
            "UPDATE form_drafts SET status = 'Confirmed', data_json = json_set(data_json,
                '$.status', 'Confirmed', '$.confirmed_at',
                (SELECT strftime('%Y-%m-%dT%H:%M:%S+00:00', a.changed_at, 'unixepoch')
                 FROM account_filings a JOIN saved_returns s ON s.return_id = a.id
                 WHERE s.draft_id = form_drafts.id AND a.server_url = ?1 AND a.account_key = ?2))
             WHERE status = 'Submitted' AND json_valid(data_json) AND id IN (
                SELECT s.draft_id FROM saved_returns s JOIN account_filings a ON a.id = s.return_id
                WHERE a.server_url = ?1 AND a.account_key = ?2 AND a.state = 'confirmed'
                  AND s.handed_over = coalesce(
                    json_extract(form_drafts.data_json, '$.filing_generation'), 1))",
            params![scope.server_url, scope.account_key],
        )?;
        Ok(confirmed > 0)
    }

    /// Whether another device sent the filing of row `draft_id`.
    pub fn is_filed_elsewhere(&self, draft_id: i64) -> Result<bool, DbError> {
        let sql = format!(
            "SELECT EXISTS (SELECT 1 FROM form_drafts WHERE id = ?1 AND {FILED_ELSEWHERE_SQL})"
        );
        Ok(self.conn.query_row(&sql, [draft_id], |row| row.get(0))?)
    }

    fn row_of_return(&self, return_id: &str) -> Result<Option<Row>, DbError> {
        let id: Option<i64> = (self.conn)
            .query_row(
                "SELECT draft_id FROM saved_returns WHERE return_id = ?1 AND draft_id IS NOT NULL",
                [return_id],
                |row| row.get(0),
            )
            .optional()?;
        match id {
            Some(id) => self.row(id),
            None => Ok(None),
        }
    }

    fn row(&self, draft_id: i64) -> Result<Option<Row>, DbError> {
        let row: Option<(String, String, String, i64)> = (self.conn)
            .query_row(
                "SELECT f.form_code, f.status, f.data_json, s.changes
                 FROM form_drafts f JOIN saved_returns s ON s.draft_id = f.id WHERE f.id = ?1",
                [draft_id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .optional()?;
        let Some((form_code, status, data_json, changes)) = row else {
            return Ok(None);
        };
        let (Some(kind), Ok(saved)) = (
            AgentFormKind::from_code(&form_code),
            serde_json::from_str(&data_json),
        ) else {
            return Ok(None);
        };
        Ok(Some(Row {
            id: draft_id,
            kind,
            status,
            saved,
            paid: self.paid_mark(draft_id)?,
            changes,
        }))
    }

    fn return_link(&self, scope: AccountScope, return_id: &str) -> Result<Link, DbError> {
        let link = (self.conn)
            .query_row(
                "SELECT version, fingerprint FROM return_links
                 WHERE server_url = ?1 AND account_key = ?2 AND return_id = ?3",
                params![scope.server_url, scope.account_key, return_id],
                |row| {
                    Ok(Link {
                        version: row.get(0)?,
                        fingerprint: row.get(1)?,
                    })
                },
            )
            .optional()?;
        Ok(link.unwrap_or_default())
    }
}

fn keep_copy(conn: &Connection, scope: AccountScope, copy: &ReturnCopy) -> Result<(), DbError> {
    let online = &copy.online;
    let (mark, here) = match &online.kept {
        OnlineCopy::Here(here) => (None, Some(here)),
        OnlineCopy::Deleted => (Some("deleted"), None),
        OnlineCopy::Stopped => (Some("stopped"), None),
    };
    let content = here.and_then(|here| here.content.as_ref());
    conn.execute(
        "INSERT OR REPLACE INTO return_copies
            (server_url, account_key, return_id, version, changed_at, mark, tin, form, state,
             handed_over, content_json)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
        params![
            scope.server_url,
            scope.account_key,
            online.id,
            online.version,
            online.changed_at,
            mark,
            copy.tin,
            here.map_or("", |here| here.form.as_str()),
            here.map_or("", |here| here.state.as_str()),
            here.is_some_and(|here| here.handed_over),
            content.map(serde_json::to_string).transpose()?
        ],
    )?;
    Ok(())
}

fn forget_copy(conn: &Connection, scope: AccountScope, return_id: &str) -> Result<(), DbError> {
    conn.execute(
        "DELETE FROM return_copies
         WHERE server_url = ?1 AND account_key = ?2 AND return_id = ?3",
        params![scope.server_url, scope.account_key, return_id],
    )?;
    Ok(())
}

/// Both sides are the same at `version`; `changes_seen` is the change of the
/// row that was compared, none to compare it again.
fn agree(
    conn: &Connection,
    scope: AccountScope,
    return_id: &str,
    version: i64,
    fingerprint: Option<&str>,
    changes_seen: Option<i64>,
) -> Result<(), DbError> {
    conn.execute(
        "INSERT OR REPLACE INTO return_links
            (server_url, account_key, return_id, version, fingerprint, changes_seen)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            scope.server_url,
            scope.account_key,
            return_id,
            version,
            fingerprint,
            changes_seen
        ],
    )?;
    Ok(())
}

fn mark_deleting(conn: &Connection, scope: AccountScope, return_id: &str) -> Result<(), DbError> {
    conn.execute(
        "UPDATE return_links SET waiting = ?4
         WHERE server_url = ?1 AND account_key = ?2 AND return_id = ?3",
        params![scope.server_url, scope.account_key, return_id, DELETING],
    )?;
    Ok(())
}

/// A copy as a row here would hold it.
fn saved_copy(copy: &ReturnCopy) -> Option<(AgentFormKind, Value)> {
    let OnlineCopy::Here(here) = &copy.online.kept else {
        return None;
    };
    let kind = AgentFormKind::from_code(without_version(&here.form))?;
    let status = match here.state {
        KeptState::Filed => FilingStatus::Submitted,
        KeptState::Draft | KeptState::Queued => FilingStatus::Draft,
    };
    let saved = saved_from_kept(kind, here.content.as_ref()?, status, 1)?;
    Some((kind, saved))
}

fn version_of(copy: Option<&ReturnCopy>) -> i64 {
    copy.map_or(0, |copy| copy.online.version)
}

fn elsewhere(copy: &ReturnCopy) -> Option<ReturnElsewhere> {
    let OnlineCopy::Here(here) = &copy.online.kept else {
        return None;
    };
    let total = saved_copy(copy).and_then(|(kind, saved)| {
        crate::forms::calendar_status::amount_payable_from_json(
            kind.form_code(),
            &saved.to_string(),
        )
    });
    Some(ReturnElsewhere {
        changed_at: copy.online.changed_at,
        filed: here.state == KeptState::Filed,
        total,
    })
}

/// Another row at the place of a return: there can be only one.
fn other_row(
    tx: &Connection,
    kind: AgentFormKind,
    tin: &str,
    year: i64,
    column: i64,
    key: &str,
    own: Option<&Row>,
) -> Result<Option<i64>, DbError> {
    Ok(tx
        .query_row(
            "SELECT id FROM form_drafts
             WHERE tin = ?1 AND form_code = ?2 AND taxable_year = ?3
               AND (quarter = ?4 OR period_key = ?5) AND id IS NOT ?6
             ORDER BY id LIMIT 1",
            params![
                tin,
                kind.form_code(),
                year,
                column,
                key,
                own.map(|row| row.id)
            ],
            |row| row.get(0),
        )
        .optional()?)
}

/// The filed return is amended on another device: what the BIR has is kept
/// here first, as when it is amended here.
fn keep_original(
    tx: &Transaction<'_>,
    row: &Row,
    tin: &str,
    year: i64,
    period_key: &str,
) -> Result<(), DbError> {
    let text = |name: &str| row.saved[name].as_str();
    let xml = text("submitted_payload");
    insert_amendment_snapshot(
        tx,
        &NewAmendmentSnapshot {
            form_code: row.kind.form_code(),
            tin,
            taxable_year: u16::try_from(year).unwrap_or_default(),
            period_key,
            status_at_revert: &row.status,
            submitted_at: text("submitted_at"),
            confirmed_at: text("confirmed_at"),
            receipt_id: row.saved["receipt_id"].as_i64(),
            submission_filename: text("submission_filename"),
            submitted_xml: xml,
            payload_source: match xml {
                Some(_) => SnapshotPayloadSource::Stored,
                None => SnapshotPayloadSource::Unavailable,
            },
            draft_json: &serde_json::to_string(&row.saved)?,
        },
    )?;
    Ok(())
}
