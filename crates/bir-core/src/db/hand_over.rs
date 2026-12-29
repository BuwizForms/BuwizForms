//! The returns sent from here that may belong to the owner of a shared TIN.
//! Which of them the server was asked about is kept for this opening of the
//! database alone: the app asks at its start, after a send, and once a day.

use bir_submit::KeptState;
use rusqlite::{OptionalExtension, params};
use serde_json::{Value, json};

use super::confirmations::ticket_of;
use super::{Database, DbError};
use crate::forms::agent::AgentFormKind;
use crate::returns::kept_return;

/// A return that went to the BIR from here, as it stands now. No `Debug`: it
/// holds the TIN.
#[derive(Clone, PartialEq, Eq)]
pub struct SentReturn {
    /// The original of an amended one, as it was kept then.
    kept_original: bool,
    id: i64,
    status: String,
    /// As the row has it.
    pub tin: String,
}

/// A sent return as its owner gets it. No `Debug`: it holds the return.
pub struct SentWhole {
    pub ticket: String,
    pub content: Value,
}

impl Database {
    /// The sent returns the server was not asked about since the start, nor
    /// in the last day.
    pub fn sent_returns_not_asked(&self) -> Result<Vec<SentReturn>, DbError> {
        self.conn.execute_batch(
            "CREATE TEMP TABLE IF NOT EXISTS asked_to_hand_over (
                 kept_original INTEGER NOT NULL, id INTEGER NOT NULL, status TEXT NOT NULL,
                 at INTEGER NOT NULL, PRIMARY KEY (kept_original, id, status));
             DELETE FROM temp.asked_to_hand_over WHERE at < unixepoch() - 86400;",
        )?;
        let mut statement = self.conn.prepare(
            "WITH sent (kept_original, id, status, tin) AS (
                 SELECT 0, id, status, tin FROM form_drafts
                 UNION ALL
                 SELECT 1, id, status_at_revert, tin FROM amendment_snapshots)
             SELECT kept_original, id, status, tin FROM sent
             WHERE status IN ('Submitted', 'Filed', 'Confirmed', 'Paid')
               AND NOT EXISTS (SELECT 1 FROM temp.asked_to_hand_over asked
                   WHERE asked.kept_original = sent.kept_original AND asked.id = sent.id
                     AND asked.status = sent.status)",
        )?;
        let sent = statement.query_map([], |row| {
            Ok(SentReturn {
                kept_original: row.get(0)?,
                id: row.get(1)?,
                status: row.get(2)?,
                tin: row.get(3)?,
            })
        })?;
        Ok(sent.collect::<Result<_, _>>()?)
    }

    pub fn asked_to_hand_over(&self, sent: &[SentReturn]) -> Result<(), DbError> {
        let mut statement = self.conn.prepare(
            "INSERT OR REPLACE INTO temp.asked_to_hand_over VALUES (?1, ?2, ?3, unixepoch())",
        )?;
        for one in sent {
            statement.execute(params![one.kept_original, one.id, one.status])?;
        }
        Ok(())
    }

    /// The return with the file that was sent. `None` for a rehearsal, for one
    /// without a ticket or its file, and for one that is gone.
    pub fn sent_return(&self, sent: &SentReturn) -> Result<Option<SentWhole>, DbError> {
        let sql = match sent.kept_original {
            false => "SELECT form_code, data_json FROM form_drafts WHERE id = ?1",
            true => "SELECT form_code, draft_json FROM amendment_snapshots WHERE id = ?1",
        };
        let row: Option<(String, String)> = (self.conn)
            .query_row(sql, [sent.id], |row| Ok((row.get(0)?, row.get(1)?)))
            .optional()?;
        Ok(row.and_then(|(form, saved)| {
            let saved: Value = serde_json::from_str(&saved).ok()?;
            let ticket = ticket_of(&saved)?;
            // Whether the tax was paid is the owner's to say.
            let mut kept = kept_return(AgentFormKind::from_code(&form)?, &saved, None)?;
            let file = kept.content["filed"]["submitted_payload"].as_str()?;
            // The server has the name and the times itself.
            kept.content["filed"] = json!({ "submitted_payload": file });
            (kept.state == KeptState::Filed).then_some(SentWhole {
                ticket,
                content: kept.content,
            })
        }))
    }
}
