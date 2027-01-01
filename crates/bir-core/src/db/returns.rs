//! The name a return has on every device, and the person's word that its tax
//! was paid. Both stand beside the row, in `saved_returns`: the saved shape of
//! no form knows them. The database gives each new row its name and counts its
//! changes by itself (`migrate_v35_saved_returns`), whoever writes it.

use rusqlite::{OptionalExtension, params};

use super::{Database, DbError};
use crate::returns::PaidMark;

/// Which filing of its period the row holds: an amendment is a filing of its
/// own, so the word given for the original does not count for it.
const GENERATION: &str = "coalesce(json_extract(f.data_json, '$.filing_generation'), 1)";

impl Database {
    /// The name of the return in row `draft_id`, a UUID.
    pub fn return_id(&self, draft_id: i64) -> Result<Option<String>, DbError> {
        Ok(self
            .conn
            .query_row(
                "SELECT return_id FROM saved_returns WHERE draft_id = ?1",
                [draft_id],
                |row| row.get(0),
            )
            .optional()?)
    }

    /// The return in row `draft_id` is `return_id`, the same one as in the file
    /// it came from. A name that another row has stays with that row.
    pub(crate) fn adopt_return_id(&self, draft_id: i64, return_id: &str) -> Result<(), DbError> {
        let Ok(return_id) = uuid::Uuid::parse_str(return_id) else {
            return Ok(());
        };
        let return_id = return_id.to_string();
        self.conn.execute(
            "DELETE FROM saved_returns WHERE return_id = ?1 AND draft_id IS NULL",
            [&return_id],
        )?;
        self.conn.execute(
            "UPDATE OR IGNORE saved_returns SET return_id = ?1 WHERE draft_id = ?2",
            params![return_id, draft_id],
        )?;
        Ok(())
    }

    /// The person's word on the return in row `draft_id`. A row whose status
    /// says Paid, as version 0.1 wrote it, counts until there is one.
    pub fn paid_mark(&self, draft_id: i64) -> Result<Option<PaidMark>, DbError> {
        Ok(self
            .conn
            .query_row(
                &format!(
                    "SELECT coalesce(s.paid, 1),
                            coalesce(s.paid_changed_at,
                                     nullif(json_extract(f.data_json, '$.updated_at'), ''),
                                     '1970-01-01T00:00:00+00:00')
                     FROM form_drafts f
                     LEFT JOIN saved_returns s
                       ON s.draft_id = f.id AND s.paid IS NOT NULL AND s.paid_generation = {GENERATION}
                     WHERE f.id = ?1 AND f.status IN ('Confirmed', 'Paid')
                       AND (s.paid IS NOT NULL OR f.status = 'Paid')"
                ),
                [draft_id],
                |row| {
                    Ok(PaidMark {
                        paid: row.get(0)?,
                        changed_at: row.get(1)?,
                    })
                },
            )
            .optional()?)
    }

    /// The person's word, just given: it is later than any known one, also
    /// than one from a device whose clock is ahead. False for a return that
    /// the BIR has not confirmed.
    pub fn set_paid(&self, draft_id: i64, paid: bool) -> Result<bool, DbError> {
        let now = chrono::Utc::now();
        let known = self.paid_mark(draft_id)?;
        let after = known
            .and_then(|mark| chrono::DateTime::parse_from_rfc3339(&mark.changed_at).ok())
            .map(|known| known.to_utc() + chrono::Duration::seconds(1));
        let at = after.map_or(now, |after| now.max(after));
        let changed_at = at.to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
        self.keep_paid_mark(draft_id, &PaidMark { paid, changed_at })
    }

    /// Keep a word on the return in row `draft_id`, the person's or one that
    /// came from elsewhere: only a return that the BIR confirmed has one, and
    /// the later one stays. Whether it was kept.
    pub fn keep_paid_mark(&self, draft_id: i64, mark: &PaidMark) -> Result<bool, DbError> {
        let known = self.paid_mark(draft_id)?;
        if known.is_some_and(|known| !mark.is_later_than(&known)) {
            return Ok(false);
        }
        let kept = self.conn.execute(
            &format!(
                "UPDATE saved_returns
                 SET paid = ?2, paid_changed_at = ?3, paid_generation = f.generation,
                     changes = changes + 1
                 FROM (SELECT f.id, {GENERATION} AS generation FROM form_drafts f
                       WHERE f.status IN ('Confirmed', 'Paid')) f
                 WHERE f.id = saved_returns.draft_id AND saved_returns.draft_id = ?1"
            ),
            params![draft_id, mark.paid, mark.changed_at],
        )?;
        Ok(kept > 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn database(rows: &[&str]) -> Database {
        let db = Database::open_in_memory_for_tests().unwrap();
        for (number, status) in rows.iter().enumerate() {
            db.conn
                .execute(
                    "INSERT INTO form_drafts (tin, form_code, taxable_year, quarter, status, data_json)
                     VALUES ('000222333000', '2551Q', 2026, ?1, ?2, '{}')",
                    params![number + 1, status],
                )
                .unwrap();
        }
        db
    }

    fn word(paid: bool, changed_at: &str) -> PaidMark {
        PaidMark {
            paid,
            changed_at: changed_at.into(),
        }
    }

    fn changes(db: &Database, draft_id: i64) -> i64 {
        (db.conn)
            .query_row(
                "SELECT changes FROM saved_returns WHERE draft_id = ?1",
                [draft_id],
                |row| row.get(0),
            )
            .unwrap()
    }

    #[test]
    fn every_row_gets_a_name_of_its_own_and_keeps_it() {
        let db = database(&["Draft", "Draft"]);
        let names = [1, 2].map(|row| db.return_id(row).unwrap().unwrap());
        assert_ne!(names[0], names[1]);
        for name in &names {
            let read = uuid::Uuid::parse_str(name).unwrap();
            assert_eq!(read.get_version_num(), 4);
            assert_eq!(read.get_variant(), uuid::Variant::RFC4122);
            assert_eq!(&read.to_string(), name, "as every device writes it");
        }
        let before = changes(&db, 1);
        (db.conn)
            .execute(
                "UPDATE form_drafts SET data_json = '{\"a\":1}' WHERE id = 1",
                [],
            )
            .unwrap();
        assert_eq!(db.return_id(1).unwrap().unwrap(), names[0]);
        assert_eq!(changes(&db, 1), before + 1);
        assert_eq!(changes(&db, 2), before, "the other return did not change");
    }

    #[test]
    fn the_word_just_given_is_the_later_one_and_only_a_confirmed_return_has_one() {
        let db = database(&["Confirmed", "Submitted", "Draft", "Queued"]);
        let paid = |row| db.paid_mark(row).unwrap().map(|mark| mark.paid);
        assert_eq!(paid(1), None);
        assert!(db.set_paid(1, true).unwrap());
        assert_eq!(paid(1), Some(true));
        assert!(db.set_paid(1, false).unwrap());
        assert_eq!(paid(1), Some(false));
        // A device whose clock is ahead said paid; pressed here after that.
        assert!(
            db.keep_paid_mark(1, &word(true, "2999-01-01T00:00:00Z"))
                .unwrap()
        );
        assert!(db.set_paid(1, false).unwrap());
        assert_eq!(paid(1), Some(false));
        for row in 2..=4 {
            assert!(!db.set_paid(row, true).unwrap());
            assert_eq!(paid(row), None);
        }
    }

    #[test]
    fn a_row_that_goes_leaves_its_name_behind() {
        let db = database(&["Draft"]);
        let name = db.return_id(1).unwrap().unwrap();
        db.conn
            .execute("DELETE FROM form_drafts WHERE id = 1", [])
            .unwrap();
        assert_eq!(db.return_id(1).unwrap(), None);
        let left: i64 = (db.conn)
            .query_row(
                "SELECT count(*) FROM saved_returns WHERE return_id = ?1",
                [&name],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(left, 1);

        // The same return comes back from a file: it takes its name again.
        db.conn
            .execute(
                "INSERT INTO form_drafts (tin, form_code, taxable_year, quarter, status, data_json)
                 VALUES ('000222333000', '2551Q', 2026, 1, 'Draft', '{}')",
                [],
            )
            .unwrap();
        db.adopt_return_id(2, &name).unwrap();
        assert_eq!(db.return_id(2).unwrap().unwrap(), name);
    }

    #[test]
    fn a_name_another_row_has_stays_there() {
        let db = database(&["Draft", "Draft"]);
        let names = [1, 2].map(|row| db.return_id(row).unwrap().unwrap());
        db.adopt_return_id(2, &names[0]).unwrap();
        db.adopt_return_id(2, "no name").unwrap();
        assert_eq!([1, 2].map(|row| db.return_id(row).unwrap().unwrap()), names);
    }

    #[test]
    fn only_a_confirmed_return_is_marked_and_the_later_word_stays() {
        let db = database(&["Draft", "Queued", "Submitted", "Confirmed"]);
        let noon = word(true, "2026-04-21T12:00:00+00:00");
        for row in 1..4 {
            assert!(!db.keep_paid_mark(row, &noon).unwrap());
            assert_eq!(db.paid_mark(row).unwrap(), None);
        }
        let before = changes(&db, 4);
        assert!(db.keep_paid_mark(4, &noon).unwrap());
        assert_eq!(db.paid_mark(4).unwrap(), Some(noon.clone()));
        assert_eq!(changes(&db, 4), before + 1);
        assert!(
            !db.keep_paid_mark(4, &word(false, "2026-04-21T11:00:00+00:00"))
                .unwrap()
        );
        assert_eq!(db.paid_mark(4).unwrap(), Some(noon));
        let undone = word(false, "2026-04-21T13:00:00+00:00");
        assert!(db.keep_paid_mark(4, &undone).unwrap());
        assert_eq!(db.paid_mark(4).unwrap(), Some(undone));
    }

    #[test]
    fn a_row_of_version_0_1_that_says_paid_counts_as_marked() {
        let db = database(&["Paid"]);
        assert!(db.paid_mark(1).unwrap().unwrap().paid);
        let undone = word(false, "2026-04-21T13:00:00+00:00");
        assert!(db.keep_paid_mark(1, &undone).unwrap());
        assert_eq!(db.paid_mark(1).unwrap(), Some(undone));
    }

    #[test]
    fn a_row_that_says_paid_but_not_when_has_the_oldest_word() {
        let db = database(&["Paid", "Paid"]);
        let empty = "UPDATE form_drafts SET data_json = '{\"updated_at\":\"\"}' WHERE id = 2";
        db.conn.execute(empty, []).unwrap();
        for row in [1, 2] {
            let mark = db.paid_mark(row).unwrap().unwrap();
            assert_eq!(mark, word(true, "1970-01-01T00:00:00+00:00"));
            assert!(word(false, "2026-04-21T13:00:00+00:00").is_later_than(&mark));
        }
    }

    #[test]
    fn an_amendment_starts_without_the_word_on_the_original() {
        let db = database(&["Confirmed"]);
        let paid = word(true, "2026-04-21T12:00:00+00:00");
        assert!(db.keep_paid_mark(1, &paid).unwrap());
        let generation = |number: u8| {
            (db.conn)
                .execute(
                    "UPDATE form_drafts SET data_json = json_object('filing_generation', ?1)",
                    [number],
                )
                .unwrap();
        };
        generation(2);
        assert_eq!(db.paid_mark(1).unwrap(), None);
        generation(1);
        assert_eq!(db.paid_mark(1).unwrap(), Some(paid), "the original is back");
    }
}
