//! Export: CSV (one row per record) and JSON Lines.

use std::io::Write;

use kh_core::TableBuilder;
use kh_formats::{CsvWriteOptions, write_csv};
use rusqlite::params;
use serde::Serialize;

use crate::decode_labels;
use crate::error::{AnnotateError, Result};
use crate::set::Annotator;
use crate::types::{ExportOptions, SetId};

struct Row {
    number: u32,
    text: String,
    labels: Vec<String>,
    by: Vec<String>,
}

#[derive(Serialize)]
struct JsonRow<'a> {
    record: u32,
    text: &'a str,
    labels: &'a [String],
    #[serde(rename = "labelledBy", skip_serializing_if = "Option::is_none")]
    labelled_by: Option<&'a [String]>,
}

impl Annotator {
    /// Writes one CSV row per record. Cells that could run as formulas are neutralised.
    pub fn export_csv(&self, id: SetId, options: &ExportOptions, out: impl Write) -> Result<()> {
        let rows = self.export_rows(id, options)?;
        let mut names = vec!["record", "text", "label"];
        if options.keep_labeller {
            names.push("labelled_by");
        }
        let table_err = |e: kh_core::TableError| AnnotateError::TooLarge(e.to_string());
        let mut b = TableBuilder::new(&names).map_err(table_err)?;
        for r in &rows {
            let mut cells = vec![r.number.to_string(), r.text.clone(), r.labels.join("; ")];
            if options.keep_labeller {
                cells.push(r.by.join("; "));
            }
            b.push_row(&cells).map_err(table_err)?;
        }
        write_csv(&b.finish(), out, &CsvWriteOptions::default())
            .map_err(|e| AnnotateError::Io(e.to_string()))
    }

    /// Writes one JSON object per line, one line per record.
    pub fn export_jsonl(
        &self,
        id: SetId,
        options: &ExportOptions,
        mut out: impl Write,
    ) -> Result<()> {
        for r in self.export_rows(id, options)? {
            let row = JsonRow {
                record: r.number,
                text: &r.text,
                labels: &r.labels,
                labelled_by: options.keep_labeller.then_some(r.by.as_slice()),
            };
            serde_json::to_writer(&mut out, &row).map_err(|e| AnnotateError::Io(e.to_string()))?;
            out.write_all(b"\n")?;
        }
        out.flush()?;
        Ok(())
    }

    fn export_rows(&self, id: SetId, o: &ExportOptions) -> Result<Vec<Row>> {
        let info = self.set_info(id)?;
        let name_of = |k: &u8| {
            info.spec
                .labels
                .iter()
                .find(|l| l.key == *k)
                .map(|l| l.name.clone())
        };
        let names = |keys: &[u8]| keys.iter().filter_map(name_of).collect::<Vec<_>>();
        let mut other = None;
        if let Some(rv) = o.review {
            let found: Option<(i64, String)> = self
                .conn
                .query_row(
                    "SELECT set_id, labeller FROM annotate_reviews WHERE id=?1",
                    [rv],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .ok();
            match found {
                Some((s, who)) if s == id => other = Some(who),
                _ => return Err(AnnotateError::NotFound("labels file")),
            }
        } else if o.only_agreed {
            return Err(AnnotateError::Invalid(
                "Load another labeller's file to export only the records you agree on.".into(),
            ));
        }
        let mut stmt = self.conn.prepare(
            "SELECT r.idx, r.text, COALESCE(a.labels,'[]'), b.labels, d.labels, d.decided_by
             FROM annotate_records r
             LEFT JOIN annotate_state a ON a.set_id=r.set_id AND a.idx=r.idx
             LEFT JOIN annotate_review_labels b ON b.review_id=?2 AND b.idx=r.idx
             LEFT JOIN annotate_decisions d ON d.review_id=?2 AND d.idx=r.idx
             WHERE r.set_id=?1 ORDER BY r.idx",
        )?;
        let mut rows = stmt.query(params![id, o.review])?;
        let mut out = Vec::new();
        while let Some(r) = rows.next()? {
            let a = decode_labels(&r.get::<_, String>(2)?);
            let b = r.get::<_, Option<String>>(3)?.map(|s| decode_labels(&s));
            let decided = r
                .get::<_, Option<String>>(4)?
                .map(|s| decode_labels(&s))
                .zip(r.get::<_, Option<String>>(5)?);
            let number = r.get::<_, u32>(0)? + 1;
            let text = r.get(1)?;
            let (labels, by) = match (&other, &b) {
                (None, _) => (names(&a), self_by(&a, &info.spec.labeller)),
                (Some(who), Some(b)) if !a.is_empty() && a == *b => {
                    (names(&a), vec![info.spec.labeller.clone(), who.clone()])
                }
                (Some(_), _) if o.only_agreed => continue,
                (Some(_), Some(b)) if !a.is_empty() && a != *b => match &decided {
                    Some((l, who)) => (names(l), vec![format!("decided by {who}")]),
                    None => (Vec::new(), Vec::new()),
                },
                // Only one of the two labelled it: that labeller's label stands.
                (Some(who), b) => match (a.is_empty(), b) {
                    (false, _) => (names(&a), vec![info.spec.labeller.clone()]),
                    (true, Some(b)) => (names(b), vec![who.clone()]),
                    (true, None) => (Vec::new(), Vec::new()),
                },
            };
            out.push(Row {
                number,
                text,
                labels,
                by,
            });
        }
        Ok(out)
    }
}

fn self_by(labels: &[u8], labeller: &str) -> Vec<String> {
    if labels.is_empty() {
        Vec::new()
    } else {
        vec![labeller.to_owned()]
    }
}
