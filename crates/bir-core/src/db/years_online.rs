//! The forms and tax facts of the years here and those the account keeps: what
//! was read last of each list, what comes into the rows here, and what goes
//! online. The rules of the two are `tax_profile::years_online`.

use std::collections::BTreeSet;

use bir_submit::{OnlineYears, YearList, Years};
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params};
use serde_json::Value;

use super::taxpayers::{
    active_codes, chooses_a_rate, effective_year_facts_on, election_change_refusal_on,
    ensure_year_facts, list_year_facts, query_tax_years, record_tax_year, replace_yearly_forms,
    same_choice, write_year_facts,
};
use super::{AccountScope, Database, DbError};
use crate::forms::registry::canonical_form_code;
use crate::profile::IncomeTaxElection;
use crate::tax_profile::years_online::{
    KnownYears, Met, YearsHere, fact_name, fact_online, facts_kept, form_is_kept, meet, put,
    take_fact, value,
};
use crate::tax_profile::{Fact, TaxProfileError, YearFacts, check_tax_year, normalize_branch_code};

/// A tax profile of the account whose years it keeps.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct YearsRow {
    pub profile_id: String,
    /// The TIN with its branch, digits alone.
    pub tin: String,
}

impl std::fmt::Debug for YearsRow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("YearsRow")
            .field("profile_id", &self.profile_id)
            .finish_non_exhaustive()
    }
}

/// A list that goes online, at the version it was made from.
#[derive(Clone, PartialEq)]
pub struct YearsToSend {
    pub row: YearsRow,
    pub list: YearList,
    pub version: i64,
    pub years: Years,
}

impl std::fmt::Debug for YearsToSend {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("YearsToSend")
            .field("row", &self.row)
            .field("list", &self.list)
            .field("version", &self.version)
            .field("years", &self.years.len())
            .finish_non_exhaustive()
    }
}

/// What a list of the account did here.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct YearsMet {
    /// Something here is another than before.
    pub changed: bool,
    pub send: Option<YearsToSend>,
}

/// The tax facts of a year that two devices changed each in its own way.
#[derive(Clone, PartialEq)]
pub struct YearDiffers {
    /// The TIN with its branch, digits alone.
    pub tin: String,
    pub year: u16,
    /// The version of the account's list they are held against.
    pub version: i64,
    /// Which ones, and whether a sent or queued return keeps the one here.
    pub facts: Vec<(Fact, bool)>,
    pub here: YearFacts,
    pub other: YearFacts,
}

impl std::fmt::Debug for YearDiffers {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("YearDiffers")
            .field("year", &self.year)
            .field("version", &self.version)
            .field("facts", &self.facts)
            .finish_non_exhaustive()
    }
}

struct Stored {
    /// The row of the account it was read from.
    profile_id: String,
    known: KnownYears,
    /// The account does not take this list as this version of the app sends it.
    refused: Option<Years>,
}

fn other(error: TaxProfileError) -> DbError {
    DbError::Other(error.to_string())
}

/// The key the profile of `tin` has here; none where it is not on this device.
fn tin_here(conn: &Connection, tin: &str) -> Result<Option<String>, DbError> {
    let (Some(root), Some(branch)) = (tin.get(..9), tin.get(9..)) else {
        return Ok(None);
    };
    let mut statement =
        conn.prepare("SELECT tin FROM profiles WHERE substr(tin, 1, 9) = ?1 ORDER BY id")?;
    let tins = statement
        .query_map([root], |row| row.get(0))?
        .collect::<Result<Vec<String>, _>>()?;
    Ok(tins.into_iter().find(|here| match here.get(9..) {
        Some("") | None => branch == "00000",
        Some(code) => normalize_branch_code(code).is_ok_and(|code| code == branch),
    }))
}

fn is_head_office(tin: &str) -> bool {
    tin.get(9..) == Some("00000")
}

fn fact_named(name: &str, head_office: bool) -> Option<Fact> {
    let mut kept = facts_kept(head_office).iter().copied();
    kept.find(|fact| fact_name(*fact) == name)
}

/// The list as it is in the rows here, beside `online`.
fn years_here(
    conn: &Connection,
    row: &YearsRow,
    here: &str,
    list: YearList,
    online: &Years,
) -> Result<YearsHere, DbError> {
    let mut found = YearsHere::default();
    let head_office = is_head_office(&row.tin);
    let mut years = query_tax_years(conn, here).map_err(other)?;
    match list {
        YearList::Forms => {
            for year in years {
                let codes = active_codes(conn, here, year).map_err(other)?;
                let kept = (codes.iter())
                    .map(|code| canonical_form_code(code))
                    .filter(|code| form_is_kept(code))
                    .map(|code| (code, Value::Bool(true)));
                found.years.insert(year, kept.collect());
            }
        }
        YearList::Facts => {
            years.extend(list_year_facts(conn, here)?.into_keys());
            for year in years {
                let facts = effective_year_facts_on(conn, here, year)?.facts;
                for fact in facts_kept(head_office) {
                    let name = fact_name(*fact).to_owned();
                    match fact_online(&facts, *fact) {
                        Ok(Some(value)) => {
                            found.years.entry(year).or_default().insert(name, value);
                        }
                        Ok(None) => {}
                        Err(()) => {
                            found.apart.insert((year, name));
                        }
                    }
                }
                if head_office {
                    fixed_by_a_return(conn, here, year, &facts, online, &mut found)?;
                }
            }
        }
    }
    for (year, has) in online {
        for (name, value) in has {
            let read = check_tax_year(*year).is_ok()
                && match list {
                    YearList::Forms => form_is_kept(name),
                    YearList::Facts => fact_named(name, head_office).is_some_and(|fact| {
                        take_fact(&mut YearFacts::default(), fact, Some(value))
                    }),
                };
            if !read {
                found.apart.insert((*year, name.clone()));
            }
        }
    }
    Ok(found)
}

/// The 8% or graduated choice that a filed or queued return carries, and the
/// income type it needs, where the account has others.
fn fixed_by_a_return(
    conn: &Connection,
    here: &str,
    year: u16,
    facts: &YearFacts,
    online: &Years,
    found: &mut YearsHere,
) -> Result<(), DbError> {
    let chosen = facts.income_tax_election.as_ref();
    if chosen.is_none() {
        return Ok(());
    }
    let mut theirs = YearFacts::default();
    for fact in [Fact::IncomeTaxElection, Fact::TaxClassification] {
        let value = online.get(&year).and_then(|has| has.get(fact_name(fact)));
        take_fact(&mut theirs, fact, value);
    }
    let their_choice = theirs.income_tax_election.as_ref();
    let another_choice = !same_choice(chosen, their_choice);
    let no_choice = !chooses_a_rate(theirs.tax_classification.as_ref());
    if (another_choice || no_choice) && election_change_refusal_on(conn, here, year)?.is_some() {
        // A return that came from another device carries the choice made there.
        let carried = carried_choices(conn, here, year)?;
        let is_carried = |choice| carried.contains(&(choice == &IncomeTaxElection::EightPercent));
        if their_choice.is_some_and(is_carried) && !chosen.is_some_and(is_carried) {
            return Ok(());
        }
        for (other, fact) in [
            (another_choice, Fact::IncomeTaxElection),
            (no_choice, Fact::TaxClassification),
        ] {
            if other {
                found.fixed.insert((year, fact_name(fact).to_owned()));
            }
        }
    }
    Ok(())
}

/// The choices the sent and queued returns of the year carry: `true` is 8%.
fn carried_choices(conn: &Connection, here: &str, year: u16) -> Result<BTreeSet<bool>, DbError> {
    let mut choices = conn.prepare(
        "SELECT DISTINCT lower(COALESCE(
             NULLIF(json_extract(data_json, '$.annual_income_tax_election'), 'unrecorded'),
             NULLIF(json_extract(data_json, '$.item_13_election'), 'unanswered'),
             json_extract(data_json, '$.tax_rate')))
         FROM form_drafts
         WHERE length(tin) >= 9 AND substr(tin, 1, 9) = substr(?1, 1, 9) AND taxable_year = ?2
           AND form_code IN ('2551Q', '1701Q', '1701') AND json_valid(data_json)
           AND status IN ('Queued', 'Submitted', 'Filed', 'Confirmed', 'Paid')",
    )?;
    let words = choices.query_map(params![here, i64::from(year)], |row| {
        row.get::<_, Option<String>>(0)
    })?;
    let mut carried = BTreeSet::new();
    for word in words {
        match word?.as_deref() {
            Some("eight_percent" | "eightpercent") => carried.insert(true),
            Some("graduated") => carried.insert(false),
            _ => false,
        };
    }
    Ok(carried)
}

/// Write what came from the account into the rows here.
fn take(
    conn: &Connection,
    here: &str,
    list: YearList,
    before: &YearsHere,
    met: &Met,
) -> Result<bool, DbError> {
    if met.here == before.years {
        return Ok(false);
    }
    // In order: a year without a record of its own reads as the year before it.
    let years: BTreeSet<u16> = before
        .years
        .keys()
        .chain(met.here.keys())
        .copied()
        .collect();
    let nothing = Default::default();
    for year in years {
        let wanted = met.here.get(&year).unwrap_or(&nothing);
        match list {
            YearList::Forms => {
                if before.years.get(&year) == Some(wanted) {
                    continue;
                }
                let own = active_codes(conn, here, year).map_err(other)?;
                let codes = (own.iter())
                    .map(|code| canonical_form_code(code))
                    .filter(|code| !form_is_kept(code))
                    .chain(wanted.keys().cloned())
                    .collect();
                replace_yearly_forms(conn, here, year, &codes).map_err(other)?;
                record_tax_year(conn, here, year).map_err(other)?;
            }
            YearList::Facts => {
                let has = effective_year_facts_on(conn, here, year)?.facts;
                let is_another = |fact: &&Fact| {
                    let name = fact_name(**fact);
                    !before.apart.contains(&(year, name.to_owned()))
                        && fact_online(&has, **fact)
                            .is_ok_and(|value| value.as_ref() != wanted.get(name))
                };
                // The branch's own row and that of its head office have each
                // their facts, so `has` is the record of this row.
                let head_office = here
                    .get(9..)
                    .is_none_or(|code| code.bytes().all(|c| c == b'0'));
                let others: Vec<Fact> = facts_kept(head_office)
                    .iter()
                    .filter(is_another)
                    .copied()
                    .collect();
                if others.is_empty() {
                    continue;
                }
                let mut facts = ensure_year_facts(conn, here, year)?;
                for fact in others {
                    take_fact(&mut facts, fact, wanted.get(fact_name(fact)));
                }
                write_year_facts(conn, here, year, &facts)?;
            }
        }
    }
    Ok(true)
}

impl Database {
    fn stored_years(
        &self,
        scope: AccountScope,
        tin: &str,
        list: YearList,
    ) -> Result<Option<Stored>, DbError> {
        let row = (self.conn)
            .query_row(
                "SELECT version, years_json, open_json, told_json, refused_json, profile_id
                 FROM year_lists
                 WHERE server_url = ?1 AND account_key = ?2 AND tin = ?3 AND list = ?4",
                params![scope.server_url, scope.account_key, tin, list.as_str()],
                |row| {
                    let text = |at: usize| row.get::<_, String>(at);
                    Ok((
                        row.get(0)?,
                        text(1)?,
                        text(2)?,
                        text(3)?,
                        row.get::<_, Option<String>>(4)?,
                        text(5)?,
                    ))
                },
            )
            .optional()?;
        let Some((version, years, open, told, refused, profile_id)) = row else {
            return Ok(None);
        };
        Ok(Some(Stored {
            profile_id,
            known: KnownYears {
                version,
                years: serde_json::from_str(&years)?,
                open: serde_json::from_str(&open)?,
                told: serde_json::from_str(&told)?,
            },
            refused: refused.as_deref().map(serde_json::from_str).transpose()?,
        }))
    }

    fn store_years(
        conn: &Connection,
        scope: AccountScope,
        row: &YearsRow,
        list: YearList,
        known: &KnownYears,
        now: i64,
    ) -> Result<(), DbError> {
        conn.execute(
            "INSERT OR REPLACE INTO year_lists
                (server_url, account_key, tin, list, profile_id, version, years_json, open_json,
                 told_json, read_at_unix)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                scope.server_url,
                scope.account_key,
                row.tin,
                list.as_str(),
                row.profile_id,
                known.version,
                serde_json::to_string(&known.years)?,
                serde_json::to_string(&known.open)?,
                serde_json::to_string(&known.told)?,
                now,
            ],
        )?;
        Ok(())
    }

    pub fn years_read_since(&self, scope: AccountScope, since: i64) -> Result<bool, DbError> {
        Ok(self.conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM year_lists
             WHERE server_url = ?1 AND account_key = ?2 AND read_at_unix > ?3)",
            params![scope.server_url, scope.account_key, since],
            |row| row.get(0),
        )?)
    }

    /// Of these rows, the ones whose lists were not read since `since`, the
    /// longest ago first. Only those that are on this device.
    pub fn years_to_read(
        &self,
        scope: AccountScope,
        rows: Vec<YearsRow>,
        since: i64,
    ) -> Result<Vec<YearsRow>, DbError> {
        let mut due = Vec::new();
        for row in rows {
            if tin_here(&self.conn, &row.tin)?.is_none() {
                continue;
            }
            let (lists, read_at): (usize, Option<i64>) = self.conn.query_row(
                "SELECT count(*), min(read_at_unix) FROM year_lists
                 WHERE server_url = ?1 AND account_key = ?2 AND tin = ?3",
                params![scope.server_url, scope.account_key, row.tin],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )?;
            let read_at = read_at
                .filter(|_| lists == YearList::ALL.len())
                .unwrap_or(0);
            // One from the future comes from a clock that was wrong.
            if read_at <= since || read_at > chrono::Utc::now().timestamp() {
                due.push((read_at, row));
            }
        }
        due.sort();
        Ok(due.into_iter().map(|(_, row)| row).collect())
    }

    /// The list of the account comes together with the one here: what changed
    /// there is in the rows, and what changed here is said to be sent.
    pub fn years_met(
        &self,
        scope: AccountScope,
        row: &YearsRow,
        list: YearList,
        online: &OnlineYears,
        now: i64,
    ) -> Result<YearsMet, DbError> {
        let tx = Transaction::new_unchecked(&self.conn, TransactionBehavior::Immediate)?;
        let Some(here) = tin_here(&tx, &row.tin)? else {
            return Ok(YearsMet::default());
        };
        // Taken back and given again, or a TIN that left the account and came
        // back: what is missing there was not taken out by another device.
        let stored = self.stored_years(scope, &row.tin, list)?;
        let stored = stored.filter(|stored| {
            let last = stored.known.version;
            !online.stopped
                && stored.profile_id == row.profile_id
                && (online.began..=online.version).contains(&last)
        });
        let known = stored.as_ref().map(|stored| &stored.known);
        let before = years_here(&tx, row, &here, list, &online.years)?;
        let met = meet(list, known, &before, &online.years);
        let changed = take(&tx, &here, list, &before, &met)?;
        let send = (online.stopped || met.online != online.years)
            .then(|| YearsToSend {
                row: row.clone(),
                list,
                version: online.version,
                years: met.online,
            })
            .filter(|send| {
                stored.as_ref().and_then(|stored| stored.refused.as_ref()) != Some(&send.years)
            });
        // After a yes that was taken back this is a new start: an empty list,
        // nothing open and nothing told.
        let known = KnownYears {
            version: online.version,
            years: online.years.clone(),
            open: met.open,
            told: met.told,
        };
        Self::store_years(&tx, scope, row, list, &known, now)?;
        if let Some(refused) = stored.and_then(|stored| stored.refused) {
            keep_refused(&tx, scope, &row.tin, list, &refused)?;
        }
        tx.commit()?;
        Ok(YearsMet { changed, send })
    }

    /// The tax facts that wait for the person, by TIN and year.
    pub fn years_that_differ(&self, scope: AccountScope) -> Result<Vec<YearDiffers>, DbError> {
        let mut statement = self.conn.prepare(
            "SELECT profile_id, tin FROM year_lists
             WHERE server_url = ?1 AND account_key = ?2 AND list = ?3 AND open_json <> '[]'
             ORDER BY tin",
        )?;
        let list = YearList::Facts;
        let of = params![scope.server_url, scope.account_key, list.as_str()];
        let rows = statement
            .query_map(of, |row| {
                Ok(YearsRow {
                    profile_id: row.get(0)?,
                    tin: row.get(1)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        let mut differ = Vec::new();
        for row in rows {
            let (Some(tin), Some(stored)) = (
                tin_here(&self.conn, &row.tin)?,
                self.stored_years(scope, &row.tin, list)?,
            ) else {
                continue;
            };
            let known = stored.known;
            let mine = years_here(&self.conn, &row, &tin, list, &known.years)?;
            let open = meet(list, Some(&known), &mine, &known.years).open;
            let years: BTreeSet<u16> = open.iter().map(|(year, _)| *year).collect();
            for year in years {
                let mut other = YearFacts::default();
                let mut facts = Vec::new();
                for fact in facts_kept(is_head_office(&row.tin)) {
                    let key = (year, fact_name(*fact).to_owned());
                    if open.contains(&key) {
                        let value = known.years.get(&year).and_then(|has| has.get(&key.1));
                        take_fact(&mut other, *fact, value);
                        facts.push((*fact, mine.fixed.contains(&key)));
                    }
                }
                differ.push(YearDiffers {
                    here: effective_year_facts_on(&self.conn, &tin, year)?.facts,
                    tin: row.tin.clone(),
                    year,
                    version: known.version,
                    facts,
                    other,
                });
            }
        }
        Ok(differ)
    }

    /// The person's answer for the facts of a year: those here, or those of
    /// the account at `version`. A choice that a sent or queued return
    /// carries stays as it is here. `false`: they changed again since.
    pub fn settle_year(
        &self,
        scope: AccountScope,
        tin: &str,
        year: u16,
        version: i64,
        keep_here: bool,
    ) -> Result<bool, DbError> {
        let list = YearList::Facts;
        let tx = Transaction::new_unchecked(&self.conn, TransactionBehavior::Immediate)?;
        let of = params![scope.server_url, scope.account_key, list.as_str(), tin];
        let row = tx
            .query_row(
                "SELECT profile_id, tin, read_at_unix FROM year_lists
                 WHERE server_url = ?1 AND account_key = ?2 AND list = ?3 AND tin = ?4",
                of,
                |row| {
                    let of = YearsRow {
                        profile_id: row.get(0)?,
                        tin: row.get(1)?,
                    };
                    Ok((of, row.get::<_, i64>(2)?))
                },
            )
            .optional()?;
        let Some((row, read_at)) = row else {
            return Ok(false);
        };
        let (Some(here), Some(stored)) = (
            tin_here(&tx, &row.tin)?,
            self.stored_years(scope, &row.tin, list)?,
        ) else {
            return Ok(false);
        };
        let mut known = stored.known;
        if known.version != version {
            return Ok(false);
        }
        let before = years_here(&tx, &row, &here, list, &known.years)?;
        let mut met = Met {
            here: before.years.clone(),
            ..Met::default()
        };
        for key in known.open.iter().filter(|(of, _)| *of == year) {
            if !keep_here && !before.fixed.contains(key) {
                put(
                    &mut met.here,
                    key,
                    value(&known.years, key).cloned().as_ref(),
                );
            }
        }
        take(&tx, &here, list, &before, &met)?;
        // What stays here differs from what was read last, and so goes out.
        known.open.retain(|(of, _)| *of != year);
        Self::store_years(&tx, scope, &row, list, &known, read_at)?;
        tx.commit()?;
        Ok(true)
    }

    /// What changed here since a list was read last.
    pub fn years_to_send(&self, scope: AccountScope) -> Result<Vec<YearsToSend>, DbError> {
        let mut statement = self.conn.prepare(
            "SELECT profile_id, tin FROM year_lists
             WHERE server_url = ?1 AND account_key = ?2 AND list = ?3 ORDER BY tin",
        )?;
        let mut send = Vec::new();
        for list in YearList::ALL {
            let of = params![scope.server_url, scope.account_key, list.as_str()];
            let rows = statement
                .query_map(of, |row| {
                    Ok(YearsRow {
                        profile_id: row.get(0)?,
                        tin: row.get(1)?,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;
            for row in rows {
                let (Some(here), Some(stored)) = (
                    tin_here(&self.conn, &row.tin)?,
                    self.stored_years(scope, &row.tin, list)?,
                ) else {
                    continue;
                };
                let known = &stored.known;
                let mine = years_here(&self.conn, &row, &here, list, &known.years)?;
                let years = meet(list, Some(known), &mine, &known.years).online;
                if years != known.years && stored.refused.as_ref() != Some(&years) {
                    send.push(YearsToSend {
                        row,
                        list,
                        version: known.version,
                        years,
                    });
                }
            }
        }
        Ok(send)
    }

    /// The account has the list now.
    pub fn years_are_saved(
        &self,
        scope: AccountScope,
        sent: &YearsToSend,
        saved: &OnlineYears,
        now: i64,
    ) -> Result<(), DbError> {
        let stored = self.stored_years(scope, &sent.row.tin, sent.list)?;
        let before = stored.map(|stored| stored.known).unwrap_or_default();
        let known = KnownYears {
            version: saved.version,
            years: saved.years.clone(),
            ..before
        };
        Self::store_years(&self.conn, scope, &sent.row, sent.list, &known, now)
    }

    /// The account does not keep the years of this row any more. Once it does
    /// again, its lists are read as at the first time.
    pub fn forget_years(&self, scope: AccountScope, row: &YearsRow) -> Result<(), DbError> {
        self.conn.execute(
            "DELETE FROM year_lists WHERE server_url = ?1 AND account_key = ?2 AND tin = ?3",
            params![scope.server_url, scope.account_key, row.tin],
        )?;
        Ok(())
    }

    /// The account does not take it: it goes again once it is another.
    pub fn years_are_refused(
        &self,
        scope: AccountScope,
        sent: &YearsToSend,
    ) -> Result<(), DbError> {
        keep_refused(&self.conn, scope, &sent.row.tin, sent.list, &sent.years)
    }

    /// Whether an account that keeps the years has a change of this device to
    /// get, and no pause to wait for.
    pub(super) fn years_are_due(&self, now: i64) -> Result<bool, DbError> {
        let mut statement = self.conn.prepare(
            "SELECT server_url, account_key FROM return_feed
             WHERE kept_online = 1 AND facts = 1 AND coalesce(wait_until_unix, 0) <= ?1",
        )?;
        let accounts = statement
            .query_map([now], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<Result<Vec<(String, String)>, _>>()?;
        for (server_url, account_key) in &accounts {
            let scope = AccountScope {
                server_url,
                account_key,
            };
            if !self.years_to_send(scope)?.is_empty() {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

fn keep_refused(
    conn: &Connection,
    scope: AccountScope,
    tin: &str,
    list: YearList,
    refused: &Years,
) -> Result<(), DbError> {
    conn.execute(
        "UPDATE year_lists SET refused_json = ?5
         WHERE server_url = ?1 AND account_key = ?2 AND tin = ?3 AND list = ?4",
        params![
            scope.server_url,
            scope.account_key,
            tin,
            list.as_str(),
            serde_json::to_string(refused)?
        ],
    )?;
    Ok(())
}
