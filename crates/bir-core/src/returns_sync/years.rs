//! The forms and tax facts of each year on every device: read now and then,
//! and written soon after they changed here. Only for an account whose person
//! said yes to it, and only for the rows it is said of.

use bir_submit::{ReturnsError, YearList, YearsWritten};

use super::{End, ReturnsCheck};
use crate::db::{YearsRow, YearsToSend};
use crate::filings::tin_digits;

/// How long a list that was read counts as read, in seconds.
const READ_EVERY: i64 = 5 * 60;
/// The server takes 120 reads of a sign-in in ten minutes, the list of TINs
/// among them. The rest is read with the checks after.
const ROWS: usize = 20;
/// How often a write starts over because another device wrote first.
const TRIES: usize = 3;

impl ReturnsCheck<'_> {
    pub(super) async fn years(&self, changed: &mut bool) -> Result<(), End> {
        let feed = self.with(|db| db.return_feed(self.scope))?;
        let now = chrono::Utc::now().timestamp();
        let pauses = feed.wait_until.is_some_and(|until| until > now);
        if feed.on != Some(true) || feed.facts != Some(true) || pauses {
            return Ok(());
        }
        for send in self.with(|db| db.years_to_send(self.scope))? {
            self.send_years(send, changed).await?;
        }
        // An account that said yes a moment ago has them in a new list only.
        let read = self.with(|db| db.years_read_since(self.scope, now - READ_EVERY))?;
        let age = if read { READ_EVERY } else { 60 };
        let Ok(tins) = self.server.account_tins(age).await else {
            return Ok(());
        };
        let rows = (tins.rows.iter())
            .filter(|row| row.year_facts && row.shared.is_none())
            .map(|row| YearsRow {
                profile_id: row.id.clone(),
                tin: tin_digits(&row.key),
            })
            .collect();
        let due = self.with(|db| db.years_to_read(self.scope, rows, now - READ_EVERY))?;
        for row in due.into_iter().take(ROWS) {
            for list in YearList::ALL {
                let online = match self.server.years_online(&row.profile_id, list).await {
                    Ok(online) => online,
                    Err(ReturnsError::Off | ReturnsError::NotFound) => {
                        self.with(|db| db.forget_years(self.scope, &row))?;
                        break;
                    }
                    Err(error) => return Err(self.years_end(error)),
                };
                let met = self.with(|db| db.years_met(self.scope, &row, list, &online, now))?;
                *changed |= met.changed;
                if let Some(send) = met.send {
                    self.send_years(send, changed).await?;
                }
            }
        }
        Ok(())
    }

    async fn send_years(&self, mut send: YearsToSend, changed: &mut bool) -> Result<(), End> {
        for _ in 0..TRIES {
            let id = &send.row.profile_id;
            let written = (self.server)
                .save_years_online(id, send.list, send.version, &send.years)
                .await;
            let now = chrono::Utc::now().timestamp();
            let there = match written {
                Ok(YearsWritten::Saved(saved)) => {
                    return self.with(|db| db.years_are_saved(self.scope, &send, &saved, now));
                }
                Ok(YearsWritten::Changed(there)) => there,
                // The account does not keep this row now: nothing of it is due.
                Err(ReturnsError::Off | ReturnsError::NotFound) => {
                    return self.with(|db| db.forget_years(self.scope, &send.row));
                }
                Err(ReturnsError::Refused { code, field }) => {
                    tracing::warn!("the account does not take a list of years: {code} {field}");
                    return self.with(|db| db.years_are_refused(self.scope, &send));
                }
                Err(error) => return Err(self.years_end(error)),
            };
            let (row, list) = (&send.row, send.list);
            let met = self.with(|db| db.years_met(self.scope, row, list, &there, now))?;
            *changed |= met.changed;
            match met.send {
                Some(again) => send = again,
                None => return Ok(()),
            }
        }
        Ok(())
    }

    fn years_end(&self, error: ReturnsError) -> End {
        match self.with(|db| db.return_feed(self.scope)) {
            Ok(mut feed) => self.end(&mut feed, Some(error)),
            Err(end) => end,
        }
    }
}

#[cfg(test)]
mod tests;
