//! The labelling queue: label and advance, skip, undo, move, flag.
//!
//! Every action that changes a label is one immediate transaction, committed before the call returns.

use rusqlite::{Connection, OptionalExtension, Transaction, params};

use crate::error::{AnnotateError, Result};
use crate::set::Annotator;
use crate::types::{Progress, QueueView, RecentItem, RecordView, SetId};
use crate::{decode_labels, encode_labels};

const RECENT_ITEMS: usize = 8;
const SNIPPET_CHARS: usize = 80;
const UNDO_DEPTH: i64 = 1_000;
const MAX_WINDOW: u32 = 500;

#[derive(Debug, Clone, Default)]
struct State {
    labels: Vec<u8>,
    skipped: bool,
    flagged: bool,
}

impl State {
    fn is_default(&self) -> bool {
        self.labels.is_empty() && !self.skipped && !self.flagged
    }
}

struct Meta {
    cursor: i64,
    count: i64,
    multi: bool,
}

fn meta(conn: &Connection, id: SetId) -> Result<Meta> {
    conn.query_row(
        "SELECT cursor, record_count, multi FROM annotate_sets WHERE id=?1",
        [id],
        |r| {
            Ok(Meta {
                cursor: r.get(0)?,
                count: r.get(1)?,
                multi: r.get(2)?,
            })
        },
    )
    .optional()?
    .ok_or(AnnotateError::NotFound("set"))
}

fn read_state(conn: &Connection, id: SetId, idx: i64) -> Result<Option<State>> {
    Ok(conn
        .query_row(
            "SELECT labels, skipped, flagged FROM annotate_state WHERE set_id=?1 AND idx=?2",
            params![id, idx],
            |r| {
                Ok(State {
                    labels: decode_labels(&r.get::<_, String>(0)?),
                    skipped: r.get(1)?,
                    flagged: r.get(2)?,
                })
            },
        )
        .optional()?)
}

fn write_state(conn: &Connection, id: SetId, idx: i64, s: &State) -> Result<()> {
    if s.is_default() {
        conn.execute(
            "DELETE FROM annotate_state WHERE set_id=?1 AND idx=?2",
            params![id, idx],
        )?;
    } else {
        conn.execute(
            "INSERT OR REPLACE INTO annotate_state(set_id, idx, labels, skipped, flagged)
             VALUES(?1,?2,?3,?4,?5)",
            params![id, idx, encode_labels(&s.labels), s.skipped, s.flagged],
        )?;
    }
    Ok(())
}

fn defined_keys(conn: &Connection, id: SetId) -> Result<Vec<u8>> {
    let mut stmt = conn.prepare("SELECT key FROM annotate_label_defs WHERE set_id=?1")?;
    Ok(stmt
        .query_map([id], |r| r.get(0))?
        .collect::<std::result::Result<_, _>>()?)
}

type Apply = Box<dyn FnOnce(&mut State) -> Result<()>>;

/// What an action does to the record on screen.
struct Action {
    advance: bool,
    apply: Apply,
}

impl Annotator {
    /// The screen state without changing anything.
    pub fn queue(&self, id: SetId) -> Result<QueueView> {
        build_view(&self.conn, id)
    }

    /// Gives the record on screen the label on number key `key`. A single-label set replaces the label and
    /// moves on. A multi-label set toggles the key and stays, so the person can press more keys.
    pub fn label(&mut self, id: SetId, key: u8) -> Result<QueueView> {
        let m = meta(&self.conn, id)?;
        if !defined_keys(&self.conn, id)?.contains(&key) {
            return Err(AnnotateError::Invalid(
                "That number is not one of the labels.".into(),
            ));
        }
        let multi = m.multi;
        self.run(
            id,
            Action {
                advance: !multi,
                apply: Box::new(move |s| {
                    if multi && s.labels.contains(&key) {
                        s.labels.retain(|k| *k != key);
                    } else if multi {
                        s.labels.push(key);
                        s.labels.sort_unstable();
                    } else {
                        s.labels = vec![key];
                    }
                    s.skipped = false;
                    Ok(())
                }),
            },
        )
    }

    /// Skips the record on screen and moves on. A record that already has a label keeps it.
    pub fn skip(&mut self, id: SetId) -> Result<QueueView> {
        self.run(
            id,
            Action {
                advance: true,
                apply: Box::new(|s| {
                    s.skipped = s.labels.is_empty();
                    Ok(())
                }),
            },
        )
    }

    /// Flags or unflags the record on screen for review. Stays on the record.
    pub fn toggle_flag(&mut self, id: SetId) -> Result<QueueView> {
        self.run(
            id,
            Action {
                advance: false,
                apply: Box::new(|s| {
                    s.flagged = !s.flagged;
                    Ok(())
                }),
            },
        )
    }

    /// Undoes the last label, skip or flag and goes back to that record. Does nothing when there is nothing to undo.
    pub fn undo(&mut self, id: SetId) -> Result<QueueView> {
        let tx = self.immediate()?;
        let m = meta(&tx, id)?;
        let last = tx
            .query_row(
                "SELECT seq, idx, had_state, prev_labels, prev_skipped, prev_flagged
                 FROM annotate_events WHERE set_id=?1 ORDER BY seq DESC LIMIT 1",
                [id],
                |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, i64>(1)?,
                        r.get::<_, bool>(2)?,
                        State {
                            labels: decode_labels(&r.get::<_, String>(3)?),
                            skipped: r.get(4)?,
                            flagged: r.get(5)?,
                        },
                    ))
                },
            )
            .optional()?;
        if let Some((seq, idx, had, prev)) = last {
            let cur = read_state(&tx, id, idx)?.unwrap_or_default();
            tx.execute(
                "INSERT INTO annotate_redo(set_id, idx, had_state, next_labels, next_skipped, next_flagged, next_cursor)
                 VALUES(?1,?2,?3,?4,?5,?6,?7)",
                params![
                    id,
                    idx,
                    !cur.is_default(),
                    encode_labels(&cur.labels),
                    cur.skipped,
                    cur.flagged,
                    m.cursor
                ],
            )?;
            tx.execute(
                "DELETE FROM annotate_redo WHERE seq IN (
                   SELECT seq FROM annotate_redo WHERE set_id=?1 ORDER BY seq DESC LIMIT -1 OFFSET ?2)",
                params![id, UNDO_DEPTH],
            )?;
            let restore = if had { prev } else { State::default() };
            write_state(&tx, id, idx, &restore)?;
            tx.execute("DELETE FROM annotate_events WHERE seq=?1", [seq])?;
            tx.execute(
                "UPDATE annotate_sets SET cursor=?2 WHERE id=?1",
                params![id, idx],
            )?;
        }
        tx.commit()?;
        build_view(&self.conn, id)
    }

    /// Redoes the last undone label, skip or flag. Does nothing when there is nothing to redo.
    pub fn redo(&mut self, id: SetId) -> Result<QueueView> {
        let tx = self.immediate()?;
        let m = meta(&tx, id)?;
        let last = tx
            .query_row(
                "SELECT seq, idx, had_state, next_labels, next_skipped, next_flagged, next_cursor
                 FROM annotate_redo WHERE set_id=?1 ORDER BY seq DESC LIMIT 1",
                [id],
                |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, i64>(1)?,
                        r.get::<_, bool>(2)?,
                        State {
                            labels: decode_labels(&r.get::<_, String>(3)?),
                            skipped: r.get(4)?,
                            flagged: r.get(5)?,
                        },
                        r.get::<_, i64>(6)?,
                    ))
                },
            )
            .optional()?;
        if let Some((seq, idx, had, next, next_cursor)) = last {
            let before = read_state(&tx, id, idx)?.unwrap_or_default();
            tx.execute(
                "INSERT INTO annotate_events(set_id, idx, had_state, prev_labels, prev_skipped, prev_flagged)
                 VALUES(?1,?2,?3,?4,?5,?6)",
                params![
                    id,
                    idx,
                    !before.is_default(),
                    encode_labels(&before.labels),
                    before.skipped,
                    before.flagged
                ],
            )?;
            tx.execute(
                "DELETE FROM annotate_events WHERE seq IN (
                   SELECT seq FROM annotate_events WHERE set_id=?1 ORDER BY seq DESC LIMIT -1 OFFSET ?2)",
                params![id, UNDO_DEPTH],
            )?;
            let apply = if had { next } else { State::default() };
            write_state(&tx, id, idx, &apply)?;
            tx.execute("DELETE FROM annotate_redo WHERE seq=?1", [seq])?;
            let cursor = if m.count > 0 {
                next_cursor.clamp(0, m.count - 1)
            } else {
                0
            };
            tx.execute(
                "UPDATE annotate_sets SET cursor=?2 WHERE id=?1",
                params![id, cursor],
            )?;
        }
        tx.commit()?;
        build_view(&self.conn, id)
    }

    /// Goes to a record by zero based index. An index past the end goes to the last record.
    pub fn move_to(&mut self, id: SetId, index: u32) -> Result<QueueView> {
        self.set_cursor(id, |_, count| i64::from(index).min(count - 1))
    }

    /// Moves forwards (positive) or backwards (negative), stopping at either end.
    pub fn move_by(&mut self, id: SetId, delta: i32) -> Result<QueueView> {
        self.set_cursor(id, |cur, count| {
            (cur + i64::from(delta)).clamp(0, count - 1)
        })
    }

    /// A window of records with their labels, for lists. At most 500 at a time.
    pub fn records_window(&self, id: SetId, start: u32, count: u32) -> Result<Vec<RecordView>> {
        meta(&self.conn, id)?;
        let mut stmt = self.conn.prepare(
            "SELECT r.idx, r.text, COALESCE(s.labels,'[]'), COALESCE(s.skipped,0), COALESCE(s.flagged,0)
             FROM annotate_records r LEFT JOIN annotate_state s ON s.set_id=r.set_id AND s.idx=r.idx
             WHERE r.set_id=?1 AND r.idx>=?2 ORDER BY r.idx LIMIT ?3",
        )?;
        let rows = stmt.query_map(
            params![id, i64::from(start), i64::from(count.min(MAX_WINDOW))],
            record_view,
        )?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    fn immediate(&mut self) -> Result<Transaction<'_>> {
        Ok(self
            .conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?)
    }

    fn set_cursor(&mut self, id: SetId, f: impl FnOnce(i64, i64) -> i64) -> Result<QueueView> {
        let tx = self.immediate()?;
        let m = meta(&tx, id)?;
        if m.count == 0 {
            return Err(AnnotateError::Invalid("This set has no records.".into()));
        }
        tx.execute(
            "UPDATE annotate_sets SET cursor=?2 WHERE id=?1",
            params![id, f(m.cursor, m.count)],
        )?;
        tx.commit()?;
        build_view(&self.conn, id)
    }

    fn run(&mut self, id: SetId, action: Action) -> Result<QueueView> {
        let tx = self.immediate()?;
        let m = meta(&tx, id)?;
        if m.count == 0 {
            return Err(AnnotateError::Invalid("This set has no records.".into()));
        }
        let prev = read_state(&tx, id, m.cursor)?;
        let mut next = prev.clone().unwrap_or_default();
        (action.apply)(&mut next)?;
        let before = prev.unwrap_or_default();
        tx.execute("DELETE FROM annotate_redo WHERE set_id=?1", [id])?;
        tx.execute(
            "INSERT INTO annotate_events(set_id, idx, had_state, prev_labels, prev_skipped, prev_flagged)
             VALUES(?1,?2,?3,?4,?5,?6)",
            params![
                id,
                m.cursor,
                !before.is_default(),
                encode_labels(&before.labels),
                before.skipped,
                before.flagged
            ],
        )?;
        tx.execute(
            "DELETE FROM annotate_events WHERE seq IN (
               SELECT seq FROM annotate_events WHERE set_id=?1 ORDER BY seq DESC LIMIT -1 OFFSET ?2)",
            params![id, UNDO_DEPTH],
        )?;
        write_state(&tx, id, m.cursor, &next)?;
        if action.advance {
            tx.execute(
                "UPDATE annotate_sets SET cursor=?2 WHERE id=?1",
                params![id, (m.cursor + 1).min(m.count - 1)],
            )?;
        }
        tx.commit()?;
        build_view(&self.conn, id)
    }
}

fn record_view(r: &rusqlite::Row<'_>) -> rusqlite::Result<RecordView> {
    Ok(RecordView {
        index: r.get(0)?,
        text: r.get(1)?,
        labels: decode_labels(&r.get::<_, String>(2)?),
        skipped: r.get(3)?,
        flagged: r.get(4)?,
    })
}

fn count(conn: &Connection, id: SetId, filter: &str) -> Result<u32> {
    Ok(conn.query_row(
        &format!("SELECT COUNT(*) FROM annotate_state WHERE set_id=?1 AND {filter}"),
        [id],
        |r| r.get(0),
    )?)
}

fn build_view(conn: &Connection, id: SetId) -> Result<QueueView> {
    let m = meta(conn, id)?;
    let labelled = count(conn, id, "labels!='[]'")?;
    let skipped = count(conn, id, "skipped=1 AND labels='[]'")?;
    let flagged = count(conn, id, "flagged=1")?;
    let total = m.count as u32;
    let current = conn
        .query_row(
            "SELECT r.idx, r.text, COALESCE(s.labels,'[]'), COALESCE(s.skipped,0), COALESCE(s.flagged,0)
             FROM annotate_records r LEFT JOIN annotate_state s ON s.set_id=r.set_id AND s.idx=r.idx
             WHERE r.set_id=?1 AND r.idx=?2",
            params![id, m.cursor],
            record_view,
        )
        .optional()?;
    let can_undo = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM annotate_events WHERE set_id=?1)",
        [id],
        |r| r.get::<_, bool>(0),
    )?;
    let can_redo = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM annotate_redo WHERE set_id=?1)",
        [id],
        |r| r.get::<_, bool>(0),
    )?;
    let mut stmt = conn.prepare(
        "SELECT e.idx, substr(r.text,1,?2), COALESCE(s.labels,'[]'), COALESCE(s.skipped,0)
         FROM (SELECT idx, MAX(seq) m FROM annotate_events WHERE set_id=?1 GROUP BY idx
               ORDER BY m DESC LIMIT ?3) e
         JOIN annotate_records r ON r.set_id=?1 AND r.idx=e.idx
         LEFT JOIN annotate_state s ON s.set_id=?1 AND s.idx=e.idx ORDER BY e.m DESC",
    )?;
    let recent = stmt
        .query_map(
            params![id, SNIPPET_CHARS as i64, RECENT_ITEMS as i64],
            |r| {
                Ok(RecentItem {
                    index: r.get(0)?,
                    snippet: r.get(1)?,
                    labels: decode_labels(&r.get::<_, String>(2)?),
                    skipped: r.get(3)?,
                })
            },
        )?
        .collect::<std::result::Result<_, _>>()?;
    Ok(QueueView {
        current,
        progress: Progress {
            total,
            labelled,
            skipped,
            flagged,
            cursor: m.cursor as u32,
            done: total > 0 && labelled + skipped >= total,
        },
        can_undo,
        can_redo,
        recent,
    })
}
