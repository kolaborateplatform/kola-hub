//! The pack for a second labeller: records and label set, no labels.

use std::io::{Read, Write};

use serde::{Deserialize, Serialize};

use crate::error::{AnnotateError, Result};
use crate::set::{Annotator, insert_set};
use crate::types::{LabelDef, SetId, SetInfo, SetSpec};
use crate::{hash_text, pack_id};

/// Most records in one set.
pub const MAX_RECORDS: usize = 200_000;
/// Longest single record, in bytes.
pub const MAX_RECORD_BYTES: usize = 100_000;
/// All record text in one set, in bytes.
pub const MAX_TOTAL_TEXT_BYTES: usize = 64 * 1024 * 1024;
/// Largest pack file that is read.
pub const MAX_PACK_BYTES: u64 = 96 * 1024 * 1024;

/// Most label definitions read from a pack. A set takes 9, so this only stops a hostile list early.
const MAX_PACK_LABELS: usize = 64;

const PACK_FORMAT: &str = "kola-hub-annotate-pack";
const PACK_VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PackFile {
    format: String,
    version: u32,
    pack_id: String,
    name: String,
    #[serde(default)]
    multi: bool,
    #[serde(default)]
    notes: String,
    #[serde(deserialize_with = "capped::<_, _, MAX_PACK_LABELS>")]
    labels: Vec<LabelDef>,
    #[serde(deserialize_with = "capped::<_, _, MAX_RECORDS>")]
    records: Vec<PackRecord>,
}

/// What a list cut short reports.
pub(crate) const OVER_LIMIT: &str = "too many items";

/// Reads a list but stops at one item over the limit, so a hostile file never builds millions of
/// items before a count check.
pub(crate) fn capped<'de, D, T, const MAX: usize>(d: D) -> std::result::Result<Vec<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    struct Capped<T, const MAX: usize>(std::marker::PhantomData<T>);
    impl<'de, T: Deserialize<'de>, const MAX: usize> serde::de::Visitor<'de> for Capped<T, MAX> {
        type Value = Vec<T>;

        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("a list")
        }

        fn visit_seq<A: serde::de::SeqAccess<'de>>(
            self,
            mut seq: A,
        ) -> std::result::Result<Self::Value, A::Error> {
            let mut out = Vec::new();
            while let Some(record) = seq.next_element()? {
                if out.len() >= MAX {
                    return Err(serde::de::Error::custom(OVER_LIMIT));
                }
                out.push(record);
            }
            Ok(out)
        }
    }
    d.deserialize_seq(Capped::<T, MAX>(std::marker::PhantomData))
}

#[derive(Serialize, Deserialize)]
struct PackRecord {
    text: String,
}

/// Reads at most `max` bytes, and fails if there is more.
pub(crate) fn read_limited(reader: impl Read, max: u64, what: &str) -> Result<Vec<u8>> {
    let mut buf = Vec::new();
    reader.take(max + 1).read_to_end(&mut buf)?;
    if buf.len() as u64 > max {
        return Err(AnnotateError::TooLarge(format!(
            "This {what} is larger than Kola Hub will open."
        )));
    }
    Ok(buf)
}

/// Enforces the record count and size limits.
pub(crate) fn check_records(texts: &[String]) -> Result<()> {
    if texts.len() > MAX_RECORDS {
        return Err(AnnotateError::TooLarge(format!(
            "A set can hold at most {MAX_RECORDS} records."
        )));
    }
    let mut total = 0usize;
    for t in texts {
        if t.len() > MAX_RECORD_BYTES {
            return Err(AnnotateError::TooLarge(format!(
                "A record is longer than {MAX_RECORD_BYTES} bytes. Shorten it or pick another column."
            )));
        }
        total = total.saturating_add(t.len());
    }
    if total > MAX_TOTAL_TEXT_BYTES {
        return Err(AnnotateError::TooLarge(
            "There is more text than one set can hold.".into(),
        ));
    }
    Ok(())
}

impl Annotator {
    /// Writes a self-contained pack (records and label set, no labels) for another labeller.
    pub fn make_pack(&self, id: SetId, out: impl Write) -> Result<()> {
        let info = self.set_info(id)?;
        let mut stmt = self
            .conn
            .prepare("SELECT text FROM annotate_records WHERE set_id=?1 ORDER BY idx")?;
        let records = stmt
            .query_map([id], |r| Ok(PackRecord { text: r.get(0)? }))?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        let file = PackFile {
            format: PACK_FORMAT.into(),
            version: PACK_VERSION,
            pack_id: info.pack_id,
            name: info.spec.name,
            multi: info.spec.multi,
            notes: info.spec.notes,
            labels: info.spec.labels,
            records,
        };
        serde_json::to_writer(out, &file)
            .map_err(|e| AnnotateError::Io(format!("The pack could not be written: {e}")))
    }

    /// Opens a pack made by someone else as a new set. `labeller` is the name of the person opening it.
    pub fn import_pack(&mut self, reader: impl Read, labeller: &str) -> Result<SetInfo> {
        let bytes = read_limited(reader, MAX_PACK_BYTES, "pack")?;
        let file: PackFile = serde_json::from_slice(&bytes).map_err(|e| {
            if e.to_string().contains(OVER_LIMIT) {
                return AnnotateError::TooLarge(format!(
                    "A set can hold at most {MAX_RECORDS} records and 9 labels."
                ));
            }
            AnnotateError::WrongFile("This is not a Kola Hub pack.".into())
        })?;
        drop(bytes);
        if file.format != PACK_FORMAT {
            return Err(AnnotateError::WrongFile(
                "This is not a Kola Hub pack.".into(),
            ));
        }
        if file.version != PACK_VERSION {
            return Err(AnnotateError::WrongFile(
                "This pack was made by a different version of Kola Hub.".into(),
            ));
        }
        let texts: Vec<String> = file.records.into_iter().map(|r| r.text).collect();
        check_records(&texts)?;
        let hashes: Vec<String> = texts.iter().map(|t| hash_text(t)).collect();
        if pack_id(hashes.iter().map(String::as_str)) != file.pack_id {
            return Err(AnnotateError::WrongFile(
                "This pack is damaged: its records do not match its fingerprint.".into(),
            ));
        }
        let spec = SetSpec {
            name: file.name,
            multi: file.multi,
            notes: file.notes,
            labeller: labeller.to_owned(),
            labels: file.labels,
        };
        insert_set(&mut self.conn, &spec, &texts)
    }
}
