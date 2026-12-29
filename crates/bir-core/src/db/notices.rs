//! Tax deadlines repository.

use super::{Database, DbError, TaxDeadline};

impl Database {
    // =========================================================================
    // Tax Deadlines
    // =========================================================================
    pub fn list_tax_deadlines(&self) -> Result<Vec<TaxDeadline>, DbError> {
        let mut stmt = self.conn.prepare(
            "SELECT id, form_type, due_date, description FROM tax_deadlines ORDER BY due_date ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(TaxDeadline {
                id: row.get(0)?,
                form_type: row.get(1)?,
                due_date: row.get(2)?,
                description: row.get(3)?,
            })
        })?;
        let mut result = Vec::new();
        for r in rows {
            result.push(r?);
        }
        Ok(result)
    }
}
