//! Creating and editing label sets.

use std::path::Path;

use kh_core::Table;
use rusqlite::{Connection, params};

use crate::error::{AnnotateError, Result};
use crate::pack::check_records;
use crate::types::{LabelDef, SetId, SetInfo, SetSpec};
use crate::{db, decode_labels, hash_text, pack_id};

const MAX_NAME_CHARS: usize = 60;
const MAX_LABELLER_CHARS: usize = 80;
const MAX_DESCRIPTION_CHARS: usize = 500;
const MAX_NOTES_CHARS: usize = 4_000;
const MAX_LABELS: usize = 9;

/// The engine. One per open project database.
#[derive(Debug)]
pub struct Annotator {
    pub(crate) conn: Connection,
}

impl Annotator {
    /// Opens (creating and migrating if needed) the labels tables in the SQLite file at `db_path`.
    pub fn open(db_path: &Path) -> Result<Self> {
        Ok(Self {
            conn: db::open(db_path)?,
        })
    }

    /// Creates a set from one text column of a table.
    pub fn create_set(
        &mut self,
        spec: &SetSpec,
        table: &Table,
        text_column: usize,
    ) -> Result<SetInfo> {
        if text_column >= table.column_count() {
            return Err(AnnotateError::Invalid(
                "Pick the column that holds the text.".into(),
            ));
        }
        let texts: Vec<String> = (0..table.row_count())
            .map(|r| table.cell(r, text_column).unwrap_or("").to_owned())
            .collect();
        insert_set(&mut self.conn, spec, &texts)
    }

    /// Every set in this database.
    pub fn sets(&self) -> Result<Vec<SetInfo>> {
        let mut stmt = self
            .conn
            .prepare("SELECT id FROM annotate_sets ORDER BY id")?;
        let ids: Vec<SetId> = stmt
            .query_map([], |r| r.get(0))?
            .collect::<std::result::Result<_, _>>()?;
        ids.into_iter().map(|id| self.set_info(id)).collect()
    }

    /// One set.
    pub fn set_info(&self, id: SetId) -> Result<SetInfo> {
        load_info(&self.conn, id)
    }

    /// Edits name, notes, labeller and labels. A label that is already in use cannot be removed, and a
    /// set that holds several labels on one record cannot become single-label.
    pub fn update_set(&mut self, id: SetId, spec: &SetSpec) -> Result<SetInfo> {
        validate_spec(spec)?;
        let tx = self
            .conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        load_info(&tx, id)?;
        check_edit_allowed(&tx, id, spec)?;
        tx.execute(
            "UPDATE annotate_sets SET name=?2, multi=?3, notes=?4, labeller=?5 WHERE id=?1",
            params![
                id,
                spec.name.trim(),
                spec.multi,
                spec.notes,
                spec.labeller.trim()
            ],
        )?;
        tx.execute("DELETE FROM annotate_label_defs WHERE set_id=?1", [id])?;
        // A redo entry could carry a label key or multi-label state that the edited set no longer allows.
        tx.execute("DELETE FROM annotate_redo WHERE set_id=?1", [id])?;
        insert_label_defs(&tx, id, &spec.labels)?;
        let info = load_info(&tx, id)?;
        tx.commit()?;
        Ok(info)
    }

    /// Removes a set and everything saved inside it (records, labels, history, comparisons and
    /// decisions) in one transaction. Never touches any source file on disk.
    pub fn delete_set(&mut self, id: SetId) -> Result<()> {
        let tx = self
            .conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let n = tx.execute("DELETE FROM annotate_sets WHERE id=?1", [id])?;
        if n == 0 {
            return Err(AnnotateError::NotFound("set"));
        }
        tx.commit()?;
        Ok(())
    }
}

fn plain_text(s: &str, max: usize, what: &str) -> Result<()> {
    let t = s.trim();
    if t.is_empty() {
        return Err(AnnotateError::Invalid(format!("Give the {what} a name.")));
    }
    if t.chars().count() > max || t.chars().any(char::is_control) {
        return Err(AnnotateError::Invalid(format!(
            "The {what} must be one line of at most {max} characters."
        )));
    }
    Ok(())
}

/// The colour names the window offers. It maps each one to a theme colour.
const COLOUR_NAMES: [&str; 6] = ["green", "blue", "amber", "red", "teal", "grey"];

fn is_colour(c: &str) -> bool {
    c.is_empty()
        || COLOUR_NAMES.contains(&c)
        || (c.len() == 7 && c.starts_with('#') && c[1..].bytes().all(|b| b.is_ascii_hexdigit()))
}

/// Checks a spec before anything is stored.
pub(crate) fn validate_spec(spec: &SetSpec) -> Result<()> {
    plain_text(&spec.name, MAX_NAME_CHARS, "set")?;
    plain_text(&spec.labeller, MAX_LABELLER_CHARS, "labeller")?;
    if spec.notes.chars().count() > MAX_NOTES_CHARS {
        return Err(AnnotateError::TooLarge(format!(
            "The notes are longer than {MAX_NOTES_CHARS} characters."
        )));
    }
    if spec.labels.is_empty() || spec.labels.len() > MAX_LABELS {
        return Err(AnnotateError::Invalid(
            "A set needs between 1 and 9 labels.".into(),
        ));
    }
    for (i, l) in spec.labels.iter().enumerate() {
        if !(1..=9).contains(&l.key) {
            return Err(AnnotateError::Invalid(
                "Label keys are the numbers 1 to 9.".into(),
            ));
        }
        plain_text(&l.name, MAX_NAME_CHARS, "label")?;
        if l.description.chars().count() > MAX_DESCRIPTION_CHARS {
            return Err(AnnotateError::TooLarge(format!(
                "A label description is longer than {MAX_DESCRIPTION_CHARS} characters."
            )));
        }
        if !is_colour(&l.colour) {
            return Err(AnnotateError::Invalid(
                "A label colour is one of the listed colours.".into(),
            ));
        }
        let clash = spec.labels[..i]
            .iter()
            .any(|o| o.key == l.key || o.name.trim().eq_ignore_ascii_case(l.name.trim()));
        if clash {
            return Err(AnnotateError::Invalid(
                "Each label needs its own number key and its own name.".into(),
            ));
        }
    }
    Ok(())
}

fn insert_label_defs(conn: &Connection, id: SetId, labels: &[LabelDef]) -> Result<()> {
    let mut stmt = conn.prepare(
        "INSERT INTO annotate_label_defs(set_id, key, name, description, colour) VALUES(?1,?2,?3,?4,?5)",
    )?;
    for l in labels {
        stmt.execute(params![id, l.key, l.name.trim(), l.description, l.colour])?;
    }
    Ok(())
}

/// Stores a new set and its records in one transaction.
pub(crate) fn insert_set(
    conn: &mut Connection,
    spec: &SetSpec,
    texts: &[String],
) -> Result<SetInfo> {
    validate_spec(spec)?;
    check_records(texts)?;
    let hashes: Vec<String> = texts.iter().map(|t| hash_text(t)).collect();
    let pack = pack_id(hashes.iter().map(String::as_str));
    let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    tx.execute(
        "INSERT INTO annotate_sets(name, multi, notes, labeller, pack_id, record_count)
         VALUES(?1,?2,?3,?4,?5,?6)",
        params![
            spec.name.trim(),
            spec.multi,
            spec.notes,
            spec.labeller.trim(),
            pack,
            texts.len() as i64
        ],
    )?;
    let id = tx.last_insert_rowid();
    insert_label_defs(&tx, id, &spec.labels)?;
    {
        let mut stmt = tx
            .prepare("INSERT INTO annotate_records(set_id, idx, hash, text) VALUES(?1,?2,?3,?4)")?;
        for (i, (t, h)) in texts.iter().zip(&hashes).enumerate() {
            stmt.execute(params![id, i as i64, h, t])?;
        }
    }
    let info = load_info(&tx, id)?;
    tx.commit()?;
    Ok(info)
}

pub(crate) fn load_info(conn: &Connection, id: SetId) -> Result<SetInfo> {
    let row = conn.query_row(
        "SELECT name, multi, notes, labeller, pack_id, record_count FROM annotate_sets WHERE id=?1",
        [id],
        |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, bool>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, u32>(5)?,
            ))
        },
    );
    let (name, multi, notes, labeller, pack_id, record_count) = match row {
        Ok(v) => v,
        Err(rusqlite::Error::QueryReturnedNoRows) => return Err(AnnotateError::NotFound("set")),
        Err(e) => return Err(e.into()),
    };
    let mut stmt = conn.prepare(
        "SELECT key, name, description, colour FROM annotate_label_defs WHERE set_id=?1 ORDER BY key",
    )?;
    let labels = stmt
        .query_map([id], |r| {
            Ok(LabelDef {
                key: r.get(0)?,
                name: r.get(1)?,
                description: r.get(2)?,
                colour: r.get(3)?,
            })
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    Ok(SetInfo {
        id,
        spec: SetSpec {
            name,
            multi,
            notes,
            labeller,
            labels,
        },
        pack_id,
        record_count,
    })
}

fn check_edit_allowed(conn: &Connection, id: SetId, spec: &SetSpec) -> Result<()> {
    let mut stmt = conn.prepare(
        "SELECT labels FROM annotate_state WHERE set_id=?1
         UNION ALL SELECT l.labels FROM annotate_review_labels l
           JOIN annotate_reviews r ON r.id = l.review_id WHERE r.set_id=?1",
    )?;
    let mut rows = stmt.query([id])?;
    // Each key is checked once, not once per record.
    let mut checked = [false; 256];
    while let Some(row) = rows.next()? {
        let labels = decode_labels(&row.get::<_, String>(0)?);
        if !spec.multi && labels.len() > 1 {
            return Err(AnnotateError::Invalid(
                "Some records already have more than one label, so this set must stay multi-label."
                    .into(),
            ));
        }
        for k in &labels {
            if std::mem::replace(&mut checked[usize::from(*k)], true) {
                continue;
            }
            let Some(new) = spec.labels.iter().find(|l| l.key == *k) else {
                return Err(AnnotateError::Invalid(
                    "A label that is already in use cannot be removed.".into(),
                ));
            };
            // The stored key is what a labels file carries, so its meaning must not move.
            let old = current_name(conn, id, *k)?;
            if !same_name(&old, &new.name) {
                return Err(AnnotateError::Invalid(
                    "A label that is already in use cannot get a new name or move to another number key."
                        .into(),
                ));
            }
        }
    }
    Ok(())
}

fn current_name(conn: &Connection, id: SetId, key: u8) -> Result<String> {
    conn.query_row(
        "SELECT name FROM annotate_label_defs WHERE set_id=?1 AND key=?2",
        params![id, key],
        |r| r.get(0),
    )
    .map_err(Into::into)
}

/// Capital letters and spaces at the ends may change; the word may not.
fn same_name(a: &str, b: &str) -> bool {
    a.trim().eq_ignore_ascii_case(b.trim())
}

impl Annotator {
    /// The underlying connection, for tests that check pragmas.
    #[doc(hidden)]
    pub fn raw(&self) -> &Connection {
        &self.conn
    }
}

#[cfg(test)]
mod colour_tests {
    use super::is_colour;

    #[test]
    fn every_colour_the_window_offers_is_accepted() {
        let screen = include_str!("../../../ui/src/screens/annotate/store.ts");
        let list = screen
            .split_once("export const COLOURS = [")
            .and_then(|(_, rest)| rest.split_once(']'))
            .expect("the colour list in the screen")
            .0;
        let names: Vec<&str> = list
            .split(',')
            .map(|n| n.trim().trim_matches('"'))
            .collect();
        assert!(!names.is_empty());
        for name in names {
            assert!(is_colour(name), "{name}");
        }
        assert!(is_colour("") && is_colour("#1a2b3c"));
        assert!(!is_colour("purple") && !is_colour("#12"));
    }
}
