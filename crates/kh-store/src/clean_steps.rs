//! The saved Clean step list of each file. The text is the tool's own JSON; this crate does not read it.

use rusqlite::{OptionalExtension, params};

use crate::error::{Result, StoreError};
use crate::project::{FileId, Project, now_unix};

/// Largest step list text accepted, so a runaway list cannot fill the database.
pub const MAX_STEPS_BYTES: usize = 1024 * 1024;

/// Longest sheet name kept as a key. Excel allows 31 characters; this leaves room for other writers.
const MAX_SHEET_KEY_CHARS: usize = 255;

/// The key of the first sheet of a file, and of a file with only one table (a CSV).
pub const FIRST_SHEET: &str = "";

impl Project {
    /// Saves the step list text for a file's first sheet, replacing the earlier one.
    pub fn save_clean_steps(&self, file: &FileId, steps: &str) -> Result<()> {
        self.save_clean_steps_for(file, FIRST_SHEET, steps)
    }

    /// Saves the step list text for one sheet of a file, replacing the earlier one.
    pub fn save_clean_steps_for(&self, file: &FileId, sheet: &str, steps: &str) -> Result<()> {
        check_steps(file_sheet_ok(sheet), steps)?;
        self.rel_of(file)?;
        self.connection().execute(
            "INSERT OR REPLACE INTO clean_steps (file_id, sheet, steps, updated_at) VALUES (?1, ?2, ?3, ?4)",
            params![file.as_str(), sheet, steps, now_unix()],
        )?;
        Ok(())
    }

    /// Saves `steps` for one sheet only when the saved text is still `expected`. The check and the
    /// write are one statement, so two programs cannot both pass the check. Returns false when
    /// someone else saved first.
    pub fn replace_clean_steps_for(
        &self,
        file: &FileId,
        sheet: &str,
        expected: Option<&str>,
        steps: &str,
    ) -> Result<bool> {
        check_steps(file_sheet_ok(sheet), steps)?;
        self.rel_of(file)?;
        let changed = match expected {
            None => self.connection().execute(
                "INSERT OR IGNORE INTO clean_steps (file_id, sheet, steps, updated_at) VALUES (?1, ?2, ?3, ?4)",
                params![file.as_str(), sheet, steps, now_unix()],
            )?,
            Some(old) => self.connection().execute(
                "UPDATE clean_steps SET steps = ?3, updated_at = ?4 WHERE file_id = ?1 AND sheet = ?2 AND steps = ?5",
                params![file.as_str(), sheet, steps, now_unix(), old],
            )?,
        };
        Ok(changed == 1)
    }

    /// The saved step list text of a file's first sheet, or `None` when none was saved.
    pub fn load_clean_steps(&self, file: &FileId) -> Result<Option<String>> {
        self.load_clean_steps_for(file, FIRST_SHEET)
    }

    /// The saved step list text of one sheet of a file, or `None` when none was saved.
    pub fn load_clean_steps_for(&self, file: &FileId, sheet: &str) -> Result<Option<String>> {
        self.rel_of(file)?;
        if !file_sheet_ok(sheet) {
            return Ok(None);
        }
        Ok(self
            .connection()
            .query_row(
                "SELECT steps FROM clean_steps WHERE file_id = ?1 AND sheet = ?2",
                params![file.as_str(), sheet],
                |r| r.get(0),
            )
            .optional()?)
    }

    /// The sheets of a file that have a saved step list, in name order. The first sheet is
    /// `FIRST_SHEET`. Callers that ask "does this file have steps?" must look here, not at the
    /// first sheet alone.
    pub fn clean_steps_sheets(&self, file: &FileId) -> Result<Vec<String>> {
        self.rel_of(file)?;
        let conn = self.connection();
        let mut stmt =
            conn.prepare("SELECT sheet FROM clean_steps WHERE file_id = ?1 ORDER BY sheet")?;
        let rows = stmt.query_map(params![file.as_str()], |r| r.get::<_, String>(0))?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }
}

fn file_sheet_ok(sheet: &str) -> bool {
    sheet.chars().count() <= MAX_SHEET_KEY_CHARS
}

fn check_steps(sheet_ok: bool, steps: &str) -> Result<()> {
    if !sheet_ok {
        return Err(StoreError::Conflict(
            "This sheet name is too long to save steps for.",
        ));
    }
    if steps.len() > MAX_STEPS_BYTES {
        return Err(StoreError::Conflict(
            "This list of steps is too long to save.",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn project() -> (tempfile::TempDir, Project, FileId) {
        let d = tempfile::tempdir().expect("tempdir");
        fs::write(d.path().join("a.csv"), "x\n1\n").expect("file");
        let p = Project::open_or_create(d.path()).expect("open");
        let id = p.register_file("a.csv").expect("reg");
        (d, p, id)
    }

    #[test]
    fn steps_are_saved_replaced_and_survive_a_reopen() {
        let (d, p, id) = project();
        assert_eq!(p.load_clean_steps(&id).expect("none"), None);
        p.save_clean_steps(&id, "one").expect("save");
        p.save_clean_steps(&id, "two").expect("replace");
        drop(p);
        let p = Project::open_or_create(d.path()).expect("reopen");
        assert_eq!(
            p.load_clean_steps(&id).expect("load").as_deref(),
            Some("two")
        );
    }

    #[test]
    fn an_unknown_file_and_an_oversized_list_are_refused() {
        let (_d, p, id) = project();
        let other = tempfile::tempdir().expect("other");
        fs::write(other.path().join("b.csv"), "x").expect("file");
        let stranger = Project::open_or_create(other.path())
            .expect("open")
            .register_file("b.csv")
            .expect("reg");
        assert!(matches!(
            p.save_clean_steps(&stranger, "x"),
            Err(StoreError::NotFound)
        ));
        assert!(matches!(
            p.load_clean_steps(&stranger),
            Err(StoreError::NotFound)
        ));
        let big = "x".repeat(MAX_STEPS_BYTES + 1);
        assert!(matches!(
            p.save_clean_steps(&id, &big),
            Err(StoreError::Conflict(_))
        ));
    }

    #[test]
    fn an_older_project_gains_the_table_when_opened() {
        let (d, p, _id) = project();
        p.connection()
            .execute_batch("DROP TABLE clean_steps; PRAGMA user_version = 1;")
            .expect("downgrade");
        drop(p);
        let p = Project::open_or_create(d.path()).expect("reopen");
        let id = p.register_file("a.csv").expect("reg");
        p.save_clean_steps(&id, "x").expect("save");
    }

    #[test]
    fn each_sheet_has_its_own_steps_and_the_first_keeps_the_old_row() {
        let (d, p, id) = project();
        p.save_clean_steps(&id, "jan").expect("first");
        p.save_clean_steps_for(&id, "Feb", "feb").expect("second");
        assert_eq!(
            p.load_clean_steps_for(&id, "Feb").expect("feb").as_deref(),
            Some("feb")
        );
        assert_eq!(
            p.load_clean_steps(&id).expect("jan").as_deref(),
            Some("jan")
        );
        assert_eq!(p.load_clean_steps_for(&id, "Mar").expect("mar"), None);
        assert!(
            !p.replace_clean_steps_for(&id, "Feb", Some("jan"), "x")
                .expect("stale")
        );
        drop(p);
        let p = Project::open_or_create(d.path()).expect("reopen");
        assert_eq!(
            p.load_clean_steps_for(&id, "Feb").expect("feb").as_deref(),
            Some("feb")
        );
    }

    #[test]
    fn the_upgrade_keeps_the_steps_saved_before_sheets_were_told_apart() {
        let (d, p, id) = project();
        p.connection()
            .execute_batch(
                "DROP TABLE clean_steps;
                 CREATE TABLE clean_steps (file_id TEXT PRIMARY KEY, steps TEXT NOT NULL, updated_at INTEGER NOT NULL);
                 PRAGMA user_version = 2;",
            )
            .expect("downgrade");
        p.connection()
            .execute(
                "INSERT INTO clean_steps VALUES (?1, 'old list', 1)",
                params![id.as_str()],
            )
            .expect("old row");
        drop(p);
        let p = Project::open_or_create(d.path()).expect("reopen");
        assert_eq!(
            p.load_clean_steps(&id).expect("load").as_deref(),
            Some("old list")
        );
        assert_eq!(p.load_clean_steps_for(&id, "Other").expect("other"), None);
    }

    #[test]
    fn a_file_lists_every_sheet_that_has_steps() {
        let (_d, p, id) = project();
        assert!(p.clean_steps_sheets(&id).expect("none").is_empty());
        p.save_clean_steps_for(&id, "Feb", "feb").expect("feb");
        assert_eq!(p.clean_steps_sheets(&id).expect("one"), ["Feb"]);
        p.save_clean_steps(&id, "jan").expect("first");
        assert_eq!(p.clean_steps_sheets(&id).expect("two"), ["", "Feb"]);
    }

    #[test]
    fn a_replace_from_a_stale_copy_changes_nothing() {
        let (_d, p, id) = project();
        assert!(
            p.replace_clean_steps_for(&id, FIRST_SHEET, None, "one")
                .expect("first")
        );
        assert!(
            !p.replace_clean_steps_for(&id, FIRST_SHEET, None, "other")
                .expect("stale insert")
        );
        assert!(
            p.replace_clean_steps_for(&id, FIRST_SHEET, Some("one"), "two")
                .expect("update")
        );
        assert!(
            !p.replace_clean_steps_for(&id, FIRST_SHEET, Some("one"), "three")
                .expect("stale update")
        );
        assert_eq!(
            p.load_clean_steps(&id).expect("load").as_deref(),
            Some("two")
        );
    }
}
