//! The labels file a second labeller sends back, and loading it for review.

use std::collections::HashSet;
use std::io::{Read, Write};

use serde::{Deserialize, Serialize};

use crate::error::{AnnotateError, Result};
use crate::pack::{OVER_LIMIT, capped, read_limited};
use crate::set::Annotator;
use crate::types::{LabelsReport, RejectReason, Rejected, ReviewId, ReviewInfo, SetId};
use crate::{decode_labels, encode_labels};

/// Largest labels file that is read.
pub const MAX_LABELS_FILE_BYTES: u64 = 32 * 1024 * 1024;
/// Most entries a labels file may hold.
pub const MAX_LABELS_FILE_ENTRIES: usize = crate::pack::MAX_RECORDS;

const FORMAT: &str = "kola-hub-annotate-labels";
const VERSION: u32 = 1;
const MAX_LABELLER_CHARS: usize = 80;
const MAX_REPORTED: usize = 100;
/// Most labels one record can carry, since a label is one byte.
const MAX_LABELS_PER_ENTRY: usize = 256;

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LabelsFile {
    format: String,
    version: u32,
    pack_id: String,
    labeller: String,
    #[serde(deserialize_with = "capped::<_, _, MAX_LABELS_FILE_ENTRIES>")]
    entries: Vec<Entry>,
}

#[derive(Serialize, Deserialize)]
struct Entry {
    index: u64,
    hash: String,
    #[serde(deserialize_with = "capped::<_, _, MAX_LABELS_PER_ENTRY>")]
    labels: Vec<u8>,
}

impl Annotator {
    /// Writes this set's labels (records that have at least one label) as a labels file to send back.
    pub fn export_labels(&self, id: SetId, out: impl Write) -> Result<()> {
        let info = self.set_info(id)?;
        let mut stmt = self.conn.prepare(
            "SELECT s.idx, r.hash, s.labels FROM annotate_state s
             JOIN annotate_records r ON r.set_id=s.set_id AND r.idx=s.idx
             WHERE s.set_id=?1 AND s.labels!='[]' ORDER BY s.idx",
        )?;
        let entries = stmt
            .query_map([id], |r| {
                Ok(Entry {
                    index: r.get::<_, u32>(0)?.into(),
                    hash: r.get(1)?,
                    labels: decode_labels(&r.get::<_, String>(2)?),
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        let file = LabelsFile {
            format: FORMAT.into(),
            version: VERSION,
            pack_id: info.pack_id,
            labeller: info.spec.labeller,
            entries,
        };
        serde_json::to_writer(out, &file)
            .map_err(|e| AnnotateError::Io(format!("The labels file could not be written: {e}")))
    }

    /// Loads another labeller's file for review. Entries whose record text does not match by hash, or
    /// whose labels do not fit this set, are refused and listed in the report. The rest are kept.
    pub fn load_labels(&mut self, id: SetId, reader: impl Read) -> Result<LabelsReport> {
        let info = self.set_info(id)?;
        let bytes = read_limited(reader, MAX_LABELS_FILE_BYTES, "labels file")?;
        let file: LabelsFile = serde_json::from_slice(&bytes).map_err(|e| {
            if e.to_string().contains(OVER_LIMIT) {
                return AnnotateError::TooLarge(
                    "This labels file has more entries than a set can hold.".into(),
                );
            }
            AnnotateError::WrongFile("This is not a Kola Hub labels file.".into())
        })?;
        if file.format != FORMAT || file.version != VERSION {
            return Err(AnnotateError::WrongFile(
                "This is not a labels file this version of Kola Hub can read.".into(),
            ));
        }
        if file.pack_id != info.pack_id {
            return Err(AnnotateError::WrongFile(
                "This labels file was made for different records than this set.".into(),
            ));
        }
        let labeller = file.labeller.trim();
        if labeller.is_empty()
            || labeller.chars().count() > MAX_LABELLER_CHARS
            || labeller.chars().any(char::is_control)
        {
            return Err(AnnotateError::WrongFile(
                "The labeller name in this file is missing or too long.".into(),
            ));
        }
        let keys: Vec<u8> = info.spec.labels.iter().map(|l| l.key).collect();
        let tx = self
            .conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        tx.execute(
            "INSERT INTO annotate_reviews(set_id, labeller) VALUES(?1,?2)",
            rusqlite::params![id, labeller],
        )?;
        let review_id = tx.last_insert_rowid();
        let mut report = LabelsReport {
            review_id,
            labeller: labeller.to_owned(),
            accepted: 0,
            rejected_count: 0,
            rejected: Vec::new(),
        };
        let mut seen = HashSet::new();
        {
            let mut hash_of =
                tx.prepare("SELECT hash FROM annotate_records WHERE set_id=?1 AND idx=?2")?;
            let mut put = tx.prepare(
                "INSERT INTO annotate_review_labels(review_id, idx, labels) VALUES(?1,?2,?3)",
            )?;
            for e in &file.entries {
                let verdict = judge(e, &info, &keys, &mut seen, |idx| {
                    hash_of
                        .query_row(rusqlite::params![id, idx], |r| r.get::<_, String>(0))
                        .ok()
                });
                match verdict {
                    Ok(labels) => {
                        put.execute(rusqlite::params![
                            review_id,
                            e.index as i64,
                            encode_labels(&labels)
                        ])?;
                        report.accepted += 1;
                    }
                    Err(reason) => {
                        report.rejected_count += 1;
                        if report.rejected.len() < MAX_REPORTED {
                            report.rejected.push(Rejected {
                                index: e.index,
                                reason,
                            });
                        }
                    }
                }
            }
        }
        tx.commit()?;
        Ok(report)
    }

    /// The labels files loaded for a set.
    pub fn reviews(&self, id: SetId) -> Result<Vec<ReviewInfo>> {
        self.set_info(id)?;
        let mut stmt = self
            .conn
            .prepare("SELECT id, labeller FROM annotate_reviews WHERE set_id=?1 ORDER BY id")?;
        Ok(stmt
            .query_map([id], |r| {
                Ok(ReviewInfo {
                    id: r.get(0)?,
                    labeller: r.get(1)?,
                })
            })?
            .collect::<std::result::Result<_, _>>()?)
    }

    /// Forgets a loaded labels file and the decisions made against it.
    pub fn delete_review(&mut self, review: ReviewId) -> Result<()> {
        let n = self
            .conn
            .execute("DELETE FROM annotate_reviews WHERE id=?1", [review])?;
        if n == 0 {
            return Err(AnnotateError::NotFound("labels file"));
        }
        Ok(())
    }
}

/// Decides whether one entry is usable, and returns its canonical (sorted) labels.
fn judge(
    e: &Entry,
    info: &crate::types::SetInfo,
    keys: &[u8],
    seen: &mut HashSet<u64>,
    stored_hash: impl FnOnce(i64) -> Option<String>,
) -> std::result::Result<Vec<u8>, RejectReason> {
    if e.index >= u64::from(info.record_count) {
        return Err(RejectReason::OutOfRange);
    }
    if stored_hash(e.index as i64).as_deref() != Some(e.hash.as_str()) {
        return Err(RejectReason::HashMismatch);
    }
    if seen.contains(&e.index) {
        return Err(RejectReason::Duplicate);
    }
    let mut labels = e.labels.clone();
    labels.sort_unstable();
    let before = labels.len();
    labels.dedup();
    if labels.is_empty() || labels.len() != before || (!info.spec.multi && labels.len() > 1) {
        return Err(RejectReason::BadLabels);
    }
    if labels.iter().any(|k| !keys.contains(k)) {
        return Err(RejectReason::UnknownLabel);
    }
    seen.insert(e.index);
    Ok(labels)
}
