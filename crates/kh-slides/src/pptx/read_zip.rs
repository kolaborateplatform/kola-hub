//! The PowerPoint file as a zip, opened with hard limits. Sizes are counted from the bytes
//! actually unpacked, never from what the file claims. The limits match the Word reader's.

use std::io::{Read, Seek, SeekFrom};

use zip::ZipArchive;
use zip::result::ZipError;

use crate::error::SlidesError;

/// Largest PowerPoint file we read, in bytes.
pub const MAX_PPTX_BYTES: u64 = 100 * 1024 * 1024;
/// Most entries in the archive.
const MAX_ENTRIES: usize = 2000;
/// Most bytes unpacked over the whole file.
const MAX_UNPACKED_BYTES: u64 = 160 * 1024 * 1024;
/// Largest XML part.
pub(super) const MAX_XML_BYTES: u64 = 32 * 1024 * 1024;
/// Highest unpacked to packed ratio for a part that unpacks to more than [`RATIO_FLOOR`].
const MAX_RATIO: u64 = 200;
const RATIO_FLOOR: u64 = 1024 * 1024;

pub(super) struct Package<R: Read + Seek> {
    zip: ZipArchive<R>,
    unpacked: u64,
}

impl<R: Read + Seek> Package<R> {
    pub(super) fn open(mut reader: R) -> Result<Self, SlidesError> {
        let len = reader
            .seek(SeekFrom::End(0))
            .map_err(|_| SlidesError::BadPptx("the file could not be read"))?;
        if len > MAX_PPTX_BYTES {
            return Err(SlidesError::OverLimit {
                what: "the PowerPoint file size in bytes",
                limit: MAX_PPTX_BYTES as usize,
            });
        }
        reader
            .seek(SeekFrom::Start(0))
            .map_err(|_| SlidesError::BadPptx("the file could not be read"))?;
        let mut head = [0u8; 8];
        let got = reader.read(&mut head).unwrap_or(0);
        reader
            .seek(SeekFrom::Start(0))
            .map_err(|_| SlidesError::BadPptx("the file could not be read"))?;
        // Old .ppt files and password protected files are not zips; both start like this.
        if head[..got].starts_with(&[0xD0, 0xCF, 0x11, 0xE0]) {
            return Err(SlidesError::BadPptx(
                "it is an old .ppt file or is protected by a password",
            ));
        }
        let zip = ZipArchive::new(reader)
            .map_err(|_| SlidesError::BadPptx("it is not a PowerPoint (.pptx) file"))?;
        if zip.len() > MAX_ENTRIES {
            return Err(SlidesError::OverLimit {
                what: "the number of parts in the PowerPoint file",
                limit: MAX_ENTRIES,
            });
        }
        Ok(Self { zip, unpacked: 0 })
    }

    /// Reads one part, or None when it does not exist. Never reads more than `limit` bytes.
    pub(super) fn read(&mut self, name: &str, limit: u64) -> Result<Option<Vec<u8>>, SlidesError> {
        let mut entry = match self.zip.by_name(name) {
            Ok(e) => e,
            Err(ZipError::FileNotFound) => return Ok(None),
            Err(ZipError::UnsupportedArchive(_)) => {
                return Err(SlidesError::BadPptx("it is protected by a password"));
            }
            Err(_) => return Err(SlidesError::BadPptx("the file is damaged")),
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
            .map_err(|_| SlidesError::BadPptx("the file is damaged"))?;
        let got = data.len() as u64;
        if got > cap {
            // The work was done, so it counts: otherwise a file can ask for it without end.
            self.unpacked += got.min(room);
            return Err(SlidesError::BadPptx(
                "it unpacks to far more data than it should",
            ));
        }
        if got > RATIO_FLOOR && got > MAX_RATIO.saturating_mul(entry.compressed_size().max(1)) {
            return Err(SlidesError::BadPptx(
                "it unpacks to far more data than it should",
            ));
        }
        self.unpacked += got;
        Ok(Some(data))
    }

    pub(super) fn has(&mut self, name: &str) -> bool {
        self.zip.by_name(name).is_ok()
    }
}

/// A part path made safe: no leading slash, no `..`, no backslash, no drive or scheme.
fn safe_part_path(path: &str) -> Option<String> {
    let path = path.trim_start_matches('/');
    let bad = path.is_empty()
        || path.contains('\\')
        || path.contains(':')
        || path.split('/').any(|p| p == ".." || p.is_empty());
    (!bad).then(|| path.to_string())
}

/// Resolves a relationship target against the folder of the part that holds it. A target that
/// climbs out of the package gives None.
pub(super) fn resolve_target(base_dir: &str, target: &str) -> Option<String> {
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
