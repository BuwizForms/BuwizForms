//! The returns of the account on every device: what changed online comes into
//! the rows here, and what changed here goes online, one after the other. Only
//! an account whose person turned it on sends anything; what cannot come in or
//! go out waits with its reason, and nothing is merged or lost without the
//! person's word.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, PoisonError};

use bir_submit::{OnlineCopy, OnlineReturn, ReturnsError, SaveReturn, Submitter};

use crate::db::{AccountScope, Database, DbError, ReturnCopy, ReturnFeed, ToSave, Waiting};
use crate::filings::tin_digits;

mod hand_over;
mod years;

/// One check reads at most this many pages of two hundred. The rest waits.
const PAGES: usize = 50;
/// How long a check pauses when the server says no time.
const PAUSE: i64 = 60;
/// No server asks for a longer pause: a later time comes from a clock that was wrong.
const LONGEST_PAUSE: i64 = 60 * 60;

/// The rows the person has open. A newer version from another device is never
/// put under them.
static ON_SCREEN: Mutex<Option<HashSet<i64>>> = Mutex::new(None);

/// A return's page opened or closed.
pub fn return_on_screen(draft_id: i64, open: bool) {
    let mut rows = ON_SCREEN.lock().unwrap_or_else(PoisonError::into_inner);
    let rows = rows.get_or_insert_default();
    match open {
        true => rows.insert(draft_id),
        false => rows.remove(&draft_id),
    };
}

pub fn is_on_screen(draft_id: i64) -> bool {
    let rows = ON_SCREEN.lock().unwrap_or_else(PoisonError::into_inner);
    rows.as_ref().is_some_and(|rows| rows.contains(&draft_id))
}

/// One check for one account. `live` says whether the sign-in it began under is
/// still there: nothing is written for one that ended.
pub(crate) struct ReturnsCheck<'a> {
    pub server: &'a Submitter,
    pub scope: AccountScope<'a>,
    pub db: &'a Arc<Mutex<Database>>,
    pub live: &'a (dyn Fn() -> bool + Sync),
}

/// Why a check ends before its work is done.
enum End {
    /// The next check goes on.
    Now,
    Db(DbError),
}

impl From<DbError> for End {
    fn from(error: DbError) -> Self {
        Self::Db(error)
    }
}

impl ReturnsCheck<'_> {
    /// Says whether there is news for the pages: a row here changed, how one
    /// stands online, or whether the account keeps the returns.
    pub async fn run(&self) -> Result<bool, DbError> {
        let mut changed = false;
        let before = self.account_keeps();
        let kept = self.both_ways(&mut changed).await;
        let given = self.hand_over().await;
        let years = self.years(&mut changed).await;
        for end in [kept, given, years] {
            if let Err(End::Db(error)) = end {
                return Err(error);
            }
        }
        let after = self.account_keeps();
        Ok(changed || (after.is_some() && after != before))
    }

    fn account_keeps(&self) -> Option<(Option<bool>, bool, Option<bool>)> {
        let feed = self.with(|db| db.return_feed(self.scope)).ok()?;
        Some((feed.on, feed.cannot_start, feed.facts))
    }

    async fn both_ways(&self, changed: &mut bool) -> Result<(), End> {
        let now = chrono::Utc::now().timestamp();
        let mut feed = self.with(|db| db.return_feed(self.scope))?;
        if (feed.wait_until).is_some_and(|until| (now + 1..=now + LONGEST_PAUSE).contains(&until)) {
            return Ok(());
        }
        feed.wait_until = None;
        self.read(&mut feed).await?;
        *changed |= self.settle()?;
        self.delete(&mut feed).await?;
        if feed.on == Some(true) {
            self.save(&mut feed, changed).await?;
            *changed |= self.settle()?;
        }
        Ok(())
    }

    /// Store what changed online since the last check.
    async fn read(&self, feed: &mut ReturnFeed) -> Result<(), End> {
        let mut tin_of: Option<HashMap<String, String>> = None;
        for _ in 0..PAGES {
            let page = match self.server.returns_online(feed.next.as_deref()).await {
                Ok(page) => page,
                Err(ReturnsError::Refused { code, .. })
                    if code == "bad_request" && feed.next.is_some() =>
                {
                    // The next check begins at the first return.
                    feed.next = None;
                    return Err(self.end(feed, None));
                }
                Err(error) => return Err(self.end(feed, Some(error))),
            };
            let mut copies = Vec::new();
            for listed in page.returns {
                let known = self.with(|db| db.known_return_version(self.scope, &listed.id))?;
                // A lower one is a new start: the server had lost the return,
                // and another device saved it again.
                if listed.version == known {
                    continue;
                }
                let online = match &listed.kept {
                    OnlineCopy::Here(_) => match self.server.return_online(&listed.id).await {
                        Ok(online) => online,
                        // Gone since the list was made: the next one says so.
                        Err(ReturnsError::NotFound) => continue,
                        Err(error) => return Err(self.end(feed, Some(error))),
                    },
                    _ => listed,
                };
                copies.extend(self.copy_of(online, &mut tin_of).await?);
            }
            let stuck = page.more && page.next == feed.next;
            (feed.on, feed.cannot_start) = (Some(page.on), !page.can_start);
            feed.facts = page.facts;
            feed.next = page.next.or(feed.next.take());
            self.with(|db| db.store_returns_read(self.scope, feed, &copies))?;
            if !page.more || stuck {
                break;
            }
        }
        Ok(())
    }

    /// The return with the TIN of the account's row it is of; none for a row
    /// that is not on the account.
    async fn copy_of(
        &self,
        online: OnlineReturn,
        tin_of: &mut Option<HashMap<String, String>>,
    ) -> Result<Option<ReturnCopy>, End> {
        let tin = match &online.kept {
            OnlineCopy::Here(here) => {
                if !self.tins(tin_of, 60).await?.contains_key(&here.profile_id) {
                    // Added since that list was made.
                    *tin_of = None;
                }
                match self.tins(tin_of, 0).await?.get(&here.profile_id) {
                    Some(tin) => tin.clone(),
                    None => return Ok(None),
                }
            }
            _ => String::new(),
        };
        Ok(Some(ReturnCopy {
            online,
            tin,
            waiting: None,
        }))
    }

    /// The TIN of each row of the account.
    async fn tins<'t>(
        &self,
        known: &'t mut Option<HashMap<String, String>>,
        most_seconds_old: i64,
    ) -> Result<&'t HashMap<String, String>, End> {
        if known.is_none() {
            // An incomplete or old list does not say which rows are gone.
            let Ok(tins) = self.server.account_tins(most_seconds_old).await else {
                return Err(End::Now);
            };
            if !(self.live)() || !tins.complete || tins.stale {
                return Err(End::Now);
            }
            let rows = tins.rows.iter();
            *known = Some(
                rows.map(|row| (row.id.clone(), tin_digits(&row.key)))
                    .collect(),
            );
        }
        known.as_ref().ok_or(End::Now)
    }

    /// The account's row of a TIN.
    async fn row_of(
        &self,
        tin: &str,
        known: &mut Option<HashMap<String, String>>,
        most_seconds_old: i64,
    ) -> Result<Option<String>, End> {
        let tins = self.tins(known, most_seconds_old).await?;
        let row = tins.iter().find(|(_, of)| *of == tin);
        Ok(row.map(|(id, _)| id.clone()))
    }

    /// Bring in what was stored and can come in now.
    fn settle(&self) -> Result<bool, End> {
        let copies = self.with(|db| db.return_copies(self.scope))?;
        let mut changed = false;
        for copy in copies {
            let waiting =
                self.with(|db| db.settle_return_copy(self.scope, &copy, &is_on_screen))?;
            changed |= waiting.is_none();
        }
        changed |= self.with(|db| db.confirm_what_others_filed(self.scope))?;
        Ok(changed)
    }

    /// Take from the account what the person deleted here. A return that
    /// changed on another device since comes back instead: they never saw that.
    async fn delete(&self, feed: &mut ReturnFeed) -> Result<(), End> {
        let mut tin_of = None;
        for (id, version) in self.with(|db| db.returns_to_delete(self.scope))? {
            let version = match self.server.delete_return_online(&id, version).await {
                Ok(version) => version,
                Err(ReturnsError::NotFound | ReturnsError::NotStored) => 0,
                Err(ReturnsError::Changed(Some(current))) => {
                    if let Some(copy) = self.copy_of(*current, &mut tin_of).await? {
                        self.with(|db| db.store_returns_read(self.scope, feed, &[copy]))?;
                    }
                    continue;
                }
                Err(error) => return Err(self.end(feed, Some(error))),
            };
            self.with(|db| db.return_is_deleted(self.scope, &id, version))?;
        }
        Ok(())
    }

    /// Save online what changed here.
    async fn save(&self, feed: &mut ReturnFeed, changed: &mut bool) -> Result<(), End> {
        let rows = self.with(|db| db.returns_to_look_at(self.scope))?;
        *changed |= !rows.is_empty();
        let mut tin_of = None;
        // TINs that take none now: the server says the same for each return.
        let mut closed: HashMap<String, Waiting> = HashMap::new();
        for row in rows {
            let Some(mine) = self.with(|db| db.return_to_save(self.scope, row))? else {
                self.with(|db| db.return_cannot_be_read(self.scope, row))?;
                continue;
            };
            let kept = match &mine.kept {
                Some(kept) if !mine.same => kept,
                _ => {
                    self.with(|db| db.return_is_saved(self.scope, &mine, mine.version))?;
                    continue;
                }
            };
            let Some(mut profile_id) = self.row_of(&mine.tin, &mut tin_of, 60).await? else {
                self.with(|db| db.return_waits(self.scope, &mine, Waiting::TinNotVerified))?;
                continue;
            };
            let refused = match closed.get(&mine.tin) {
                // One that is online already takes no new place.
                Some(waiting) if *waiting != Waiting::TooMany || mine.version == 0 => {
                    Some(*waiting)
                }
                _ => None,
            };
            if let Some(waiting) = refused {
                self.with(|db| db.return_waits(self.scope, &mine, waiting))?;
                continue;
            }
            let save = async |profile_id: &str| {
                let asked = SaveReturn {
                    id: &mine.return_id,
                    profile_id,
                    form: &mine.form,
                    period: &mine.period,
                    state: kept.state,
                    version: mine.version,
                    content: &kept.content,
                };
                self.server.save_return_online(&asked).await
            };
            let mut answer = save(&profile_id).await;
            if matches!(answer, Err(ReturnsError::NotFound)) {
                // The TIN left the account, or came back as another row.
                tin_of = None;
                let now = self.row_of(&mine.tin, &mut tin_of, 0).await?;
                if let Some(now) = now.filter(|now| *now != profile_id) {
                    profile_id = now;
                    answer = save(&profile_id).await;
                }
            }
            let error = match answer {
                Ok(saved) => {
                    self.with(|db| db.return_is_saved(self.scope, &mine, saved.version))?;
                    continue;
                }
                Err(error) => error,
            };
            let waiting = match error {
                ReturnsError::Changed(Some(current)) => {
                    self.changed_elsewhere(feed, *current, &mine, &mut tin_of)
                        .await?;
                    continue;
                }
                ReturnsError::AnotherReturn => {
                    self.with(|db| db.rename_return(self.scope, &mine.return_id))?;
                    continue;
                }
                ReturnsError::NotStored => Waiting::NotStored,
                ReturnsError::TooLarge => Waiting::TooLarge,
                ReturnsError::Refused { code, field } => {
                    tracing::warn!("the account does not take a return: {code} {field}");
                    Waiting::Refused
                }
                // Without a current version the TIN left the account meanwhile.
                ReturnsError::TinNotVerified
                | ReturnsError::NotFound
                | ReturnsError::Changed(None) => Waiting::TinNotVerified,
                ReturnsError::TooMany => Waiting::TooMany,
                ReturnsError::Full => Waiting::Full,
                error => return Err(self.end(feed, Some(error))),
            };
            self.with(|db| db.return_waits(self.scope, &mine, waiting))?;
            match waiting {
                Waiting::TinNotVerified | Waiting::TooMany => {
                    closed.insert(mine.tin, waiting);
                }
                // The next check tries again.
                Waiting::Full => return Ok(()),
                _ => {}
            }
        }
        Ok(())
    }

    /// Another device saved first, or the answer to this device's own save
    /// never came: what is online now is settled like any other.
    async fn changed_elsewhere(
        &self,
        feed: &ReturnFeed,
        current: OnlineReturn,
        mine: &ToSave,
        tin_of: &mut Option<HashMap<String, String>>,
    ) -> Result<(), End> {
        let version = current.version;
        let own = match (&current.kept, &mine.kept) {
            (OnlineCopy::Here(here), Some(kept)) => {
                here.state == kept.state && here.content.as_ref() == Some(&kept.content)
            }
            _ => false,
        };
        if own {
            self.with(|db| db.return_is_saved(self.scope, mine, version))?;
        } else if let Some(copy) = self.copy_of(current, tin_of).await? {
            self.with(|db| db.store_returns_read(self.scope, feed, &[copy]))?;
        }
        Ok(())
    }

    /// Keep where the reading stands, and what the server said of the next one.
    fn end(&self, feed: &mut ReturnFeed, error: Option<ReturnsError>) -> End {
        let now = chrono::Utc::now().timestamp();
        match error {
            None => {}
            Some(ReturnsError::Off) => (feed.on, feed.facts) = (None, None),
            Some(ReturnsError::NotOn) => feed.on = Some(false),
            Some(ReturnsError::Wait(until)) => {
                let until = until.map_or(now + PAUSE, |until| until.timestamp());
                feed.wait_until = Some(until.min(now + LONGEST_PAUSE));
            }
            Some(error) => {
                let text = crate::logging::redact_external_text_for_log(&error.to_string());
                tracing::info!("the returns online were not read or saved: {text}");
                feed.wait_until = Some(now + PAUSE);
            }
        }
        match self.with(|db| db.store_returns_read(self.scope, feed, &[])) {
            Ok(()) => End::Now,
            Err(end) => end,
        }
    }

    fn with<T>(&self, work: impl FnOnce(&Database) -> Result<T, DbError>) -> Result<T, End> {
        let db = self.db.lock().unwrap_or_else(PoisonError::into_inner);
        if !(self.live)() {
            return Err(End::Now);
        }
        Ok(work(&db)?)
    }
}

/// One check, as the app runs it, for the tests of the account server.
#[cfg(feature = "test-support")]
pub async fn check_for_tests(
    server: &Submitter,
    scope: AccountScope<'_>,
    db: &Arc<Mutex<Database>>,
) -> Result<bool, DbError> {
    let live = &|| true;
    let check = ReturnsCheck {
        server,
        scope,
        db,
        live,
    };
    check.run().await
}

#[cfg(test)]
mod hand_over_tests;
#[cfg(test)]
mod tests;
