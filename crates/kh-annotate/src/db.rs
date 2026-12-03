//! Opening the labels database and its migrations.
//!
//! The tables are prefixed `annotate_` so they can live inside the project database next to
//! `kh-store`'s tables. The schema version is kept in `annotate_meta`, not in `user_version`,
//! because `kh-store` owns that number.

use std::path::Path;

use rusqlite::Connection;

use crate::error::{AnnotateError, Result};

const MIGRATIONS: &[&str] = &[
    "CREATE TABLE annotate_sets(
        id INTEGER PRIMARY KEY, name TEXT NOT NULL, multi INTEGER NOT NULL, notes TEXT NOT NULL,
        labeller TEXT NOT NULL, pack_id TEXT NOT NULL, cursor INTEGER NOT NULL DEFAULT 0,
        record_count INTEGER NOT NULL);
     CREATE TABLE annotate_label_defs(
        set_id INTEGER NOT NULL REFERENCES annotate_sets(id) ON DELETE CASCADE,
        key INTEGER NOT NULL, name TEXT NOT NULL, description TEXT NOT NULL, colour TEXT NOT NULL,
        PRIMARY KEY(set_id, key)) WITHOUT ROWID;
     CREATE TABLE annotate_records(
        set_id INTEGER NOT NULL REFERENCES annotate_sets(id) ON DELETE CASCADE,
        idx INTEGER NOT NULL, hash TEXT NOT NULL, text TEXT NOT NULL,
        PRIMARY KEY(set_id, idx)) WITHOUT ROWID;
     CREATE TABLE annotate_state(
        set_id INTEGER NOT NULL REFERENCES annotate_sets(id) ON DELETE CASCADE,
        idx INTEGER NOT NULL, labels TEXT NOT NULL, skipped INTEGER NOT NULL, flagged INTEGER NOT NULL,
        PRIMARY KEY(set_id, idx)) WITHOUT ROWID;
     CREATE TABLE annotate_events(
        seq INTEGER PRIMARY KEY AUTOINCREMENT,
        set_id INTEGER NOT NULL REFERENCES annotate_sets(id) ON DELETE CASCADE,
        idx INTEGER NOT NULL, had_state INTEGER NOT NULL,
        prev_labels TEXT NOT NULL, prev_skipped INTEGER NOT NULL, prev_flagged INTEGER NOT NULL);
     CREATE INDEX annotate_events_set ON annotate_events(set_id, seq);
     CREATE TABLE annotate_reviews(
        id INTEGER PRIMARY KEY,
        set_id INTEGER NOT NULL REFERENCES annotate_sets(id) ON DELETE CASCADE,
        labeller TEXT NOT NULL);
     CREATE TABLE annotate_review_labels(
        review_id INTEGER NOT NULL REFERENCES annotate_reviews(id) ON DELETE CASCADE,
        idx INTEGER NOT NULL, labels TEXT NOT NULL,
        PRIMARY KEY(review_id, idx)) WITHOUT ROWID;
     CREATE TABLE annotate_decisions(
        review_id INTEGER NOT NULL REFERENCES annotate_reviews(id) ON DELETE CASCADE,
        idx INTEGER NOT NULL, choice TEXT NOT NULL, labels TEXT NOT NULL, decided_by TEXT NOT NULL,
        PRIMARY KEY(review_id, idx)) WITHOUT ROWID;",
    "CREATE TABLE annotate_redo(
        seq INTEGER PRIMARY KEY AUTOINCREMENT,
        set_id INTEGER NOT NULL REFERENCES annotate_sets(id) ON DELETE CASCADE,
        idx INTEGER NOT NULL, had_state INTEGER NOT NULL,
        next_labels TEXT NOT NULL, next_skipped INTEGER NOT NULL, next_flagged INTEGER NOT NULL,
        next_cursor INTEGER NOT NULL);
     CREATE INDEX annotate_redo_set ON annotate_redo(set_id, seq);",
];

/// Schema version this build writes.
pub const SCHEMA_VERSION: i64 = MIGRATIONS.len() as i64;

/// Opens (or creates) the labels tables in the SQLite file at `path`.
///
/// Uses WAL with `synchronous=FULL`, so a label that was confirmed survives a power cut.
pub(crate) fn open(path: &Path) -> Result<Connection> {
    let mut conn = Connection::open(path)?;
    conn.busy_timeout(std::time::Duration::from_secs(5))?;
    conn.pragma_update(None, "journal_mode", "WAL")?;
    conn.pragma_update(None, "synchronous", "FULL")?;
    conn.pragma_update(None, "foreign_keys", "ON")?;
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS annotate_meta(key TEXT PRIMARY KEY, value TEXT NOT NULL);",
    )?;
    let found: i64 = conn
        .query_row(
            "SELECT value FROM annotate_meta WHERE key='schema_version'",
            [],
            |r| r.get::<_, String>(0),
        )
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    if found > SCHEMA_VERSION {
        return Err(AnnotateError::NewerVersion);
    }
    for (i, sql) in MIGRATIONS.iter().enumerate().skip(found as usize) {
        let tx = conn.transaction()?;
        tx.execute_batch(sql)?;
        tx.execute(
            "INSERT OR REPLACE INTO annotate_meta(key, value) VALUES('schema_version', ?1)",
            [(i + 1).to_string()],
        )?;
        tx.commit()?;
    }
    Ok(conn)
}
