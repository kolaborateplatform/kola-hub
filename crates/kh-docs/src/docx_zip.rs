//! The Word file as a zip, opened with hard limits. Sizes are counted from the bytes actually
//! unpacked, never from what the file claims.

use std::io::{Cursor, Read};

use zip::ZipArchive;
use zip::result::ZipError;

use crate::error::{DocsError, Result};

/// Largest Word file we read, in bytes.
pub const MAX_DOCX_BYTES: usize = 100 * 1024 * 1024;
/// Most entries in the archive.
pub const MAX_ENTRIES: usize = 2000;
/// Most bytes unpacked over the whole file.
pub const MAX_UNPACKED_BYTES: u64 = 160 * 1024 * 1024;
/// Largest XML part.
pub const MAX_XML_BYTES: u64 = 32 * 1024 * 1024;
/// Largest picture.
pub const MAX_IMAGE_BYTES: u64 = 25 * 1024 * 1024;
/// Highest unpacked to packed ratio for an entry that unpacks to more than [`RATIO_FLOOR`].
pub const MAX_RATIO: u64 = 200;
/// Entries smaller than this are not checked for ratio.
pub const RATIO_FLOOR: u64 = 1024 * 1024;

pub(crate) struct Package {
    zip: ZipArchive<Cursor<Vec<u8>>>,
    unpacked: u64,
}

impl Package {
    pub(crate) fn open(bytes: Vec<u8>) -> Result<Self> {
        if bytes.len() > MAX_DOCX_BYTES {
            return Err(DocsError::TooLarge);
        }
        let zip = ZipArchive::new(Cursor::new(bytes)).map_err(|_| DocsError::NotAWordFile)?;
        if zip.len() > MAX_ENTRIES {
            return Err(DocsError::TooManyEntries);
        }
        Ok(Self { zip, unpacked: 0 })
    }

    pub(crate) fn has(&self, name: &str) -> bool {
        self.zip
            .file_names()
            .filter_map(std::result::Result::ok)
            .any(|n| n == name)
    }

    /// Read one entry, or None when it does not exist.
    pub(crate) fn read(&mut self, name: &str, limit: u64) -> Result<Option<Vec<u8>>> {
        let mut entry = match self.zip.by_name(name) {
            Ok(e) => e,
            Err(ZipError::FileNotFound) => return Ok(None),
            Err(ZipError::UnsupportedArchive(_)) => return Err(DocsError::Encrypted),
            Err(_) => return Err(DocsError::Malformed),
        };
        if entry.is_dir() {
            return Ok(None);
        }
        let room = MAX_UNPACKED_BYTES.saturating_sub(self.unpacked);
        let cap = limit.min(room);
        let mut data = Vec::new();
        entry
            .by_ref()
            .take(cap + 1)
            .read_to_end(&mut data)
            .map_err(|_| DocsError::Malformed)?;
        let got = data.len() as u64;
        if got > cap {
            // The work was done, so it counts: otherwise a file can ask for it without end.
            self.unpacked += got.min(room);
            return Err(if cap == room {
                DocsError::TooBigUnpacked
            } else {
                DocsError::TooLarge
            });
        }
        if got > RATIO_FLOOR && got > MAX_RATIO.saturating_mul(entry.compressed_size().max(1)) {
            return Err(DocsError::SuspiciousRatio);
        }
        self.unpacked += got;
        Ok(Some(data))
    }
}

/// A part path made safe: no leading slash, no `..`, no backslash.
pub(crate) fn safe_part_path(path: &str) -> Option<String> {
    let path = path.trim_start_matches('/');
    let bad = path.is_empty()
        || path.contains('\\')
        || path.contains(':')
        || path.split('/').any(|p| p == ".." || p.is_empty());
    (!bad).then(|| path.to_string())
}

/// Resolve a relationship target against the folder of the part that holds it.
pub(crate) fn resolve_target(base_dir: &str, target: &str) -> Option<String> {
    if target.starts_with('/') {
        return safe_part_path(target);
    }
    let joined = if base_dir.is_empty() {
        target.to_string()
    } else {
        format!("{base_dir}/{target}")
    };
    let mut parts: Vec<&str> = Vec::new();
    for p in joined.split('/') {
        match p {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            other => parts.push(other),
        }
    }
    safe_part_path(&parts.join("/"))
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;

    #[test]
    fn a_refused_entry_still_counts_against_the_file() {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        zip.start_file("a.bin", zip::write::SimpleFileOptions::default())
            .expect("entry");
        zip.write_all(&[7u8; 4096]).expect("bytes");
        let bytes = zip.finish().expect("zip").into_inner();
        let mut pkg = Package::open(bytes).expect("open");
        assert!(matches!(pkg.read("a.bin", 100), Err(DocsError::TooLarge)));
        assert_eq!(pkg.unpacked, 101);
    }
}
