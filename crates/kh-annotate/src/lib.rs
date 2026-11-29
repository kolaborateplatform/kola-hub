//! The Annotate tool: label sets, queue, review, agreement, export.
//!
//! Text records only. [`Annotator`] owns a SQLite connection (WAL, `synchronous=FULL`) and every
//! action that changes a label is one committed transaction, so a confirmed label survives a power
//! cut. Nothing here keeps a file path: databases are opened by a path the caller passes once,
//! and files are read from and written to `Read` and `Write` values the caller owns. The caller is
//! responsible for atomic saves of the files it writes.

mod db;
mod error;
mod export;
mod labels_file;
mod pack;
mod queue;
mod review;
mod set;
mod types;

pub use db::SCHEMA_VERSION;
pub use error::{AnnotateError, Result};
pub use labels_file::{MAX_LABELS_FILE_BYTES, MAX_LABELS_FILE_ENTRIES};
pub use pack::{MAX_PACK_BYTES, MAX_RECORD_BYTES, MAX_RECORDS, MAX_TOTAL_TEXT_BYTES};
pub use set::Annotator;
pub use types::*;

use sha2::{Digest, Sha256};

pub(crate) fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        // Writing to a String cannot fail.
        let _ = write!(out, "{b:02x}");
    }
    out
}

/// SHA-256 of a record's text, in hex. This is the record's identity.
pub(crate) fn hash_text(text: &str) -> String {
    hex(&Sha256::digest(text.as_bytes()))
}

/// Identity of a whole set of records, from their hashes in order.
pub(crate) fn pack_id<'a>(hashes: impl Iterator<Item = &'a str>) -> String {
    let mut h = Sha256::new();
    for x in hashes {
        h.update(x.as_bytes());
        h.update(b"\n");
    }
    hex(&h.finalize())
}

pub(crate) fn encode_labels(labels: &[u8]) -> String {
    serde_json::to_string(labels).unwrap_or_else(|_| "[]".into())
}

pub(crate) fn decode_labels(text: &str) -> Vec<u8> {
    serde_json::from_str(text).unwrap_or_default()
}
