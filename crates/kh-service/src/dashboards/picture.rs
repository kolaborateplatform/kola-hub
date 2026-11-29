//! Saving a chart or page picture. The window draws the picture and hands over its bytes as text; the
//! file is made here, at a place the person chose in a dialog that only Rust sees. A file that exists is
//! never written over.

use std::io::{self, Write};
use std::path::Path;

use kh_store::atomic::write_new_with;
use serde::Deserialize;

use crate::error::{AppError, AppResult};

/// Most bytes of text accepted, which is about 36 MB of picture.
const MAX_BASE64_CHARS: usize = 48 << 20;
const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
/// How far into an SVG file its opening tag must appear.
const SVG_HEAD_BYTES: usize = 256;
const MAX_STEM_CHARS: usize = 60;
const DEFAULT_STEM: &str = "dashboard";

/// What kind of picture file is being saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PictureKind {
    /// A PNG picture.
    Png,
    /// A scalable SVG drawing of one chart.
    Svg,
}

impl PictureKind {
    /// The file name ending, without the dot.
    pub fn extension(self) -> &'static str {
        match self {
            PictureKind::Png => "png",
            PictureKind::Svg => "svg",
        }
    }

    fn matches(self, bytes: &[u8]) -> bool {
        match self {
            PictureKind::Png => bytes.starts_with(PNG_SIGNATURE),
            PictureKind::Svg => {
                let head = &bytes[..bytes.len().min(SVG_HEAD_BYTES)];
                String::from_utf8_lossy(head).contains("<svg")
            }
        }
    }
}

fn bad_picture() -> AppError {
    AppError::new("bad-picture", "The picture could not be made. Try again.")
}

fn value_of(c: u8) -> Option<u32> {
    match c {
        b'A'..=b'Z' => Some(u32::from(c - b'A')),
        b'a'..=b'z' => Some(u32::from(c - b'a') + 26),
        b'0'..=b'9' => Some(u32::from(c - b'0') + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

fn decode_base64(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let mut bits = 0u32;
    let mut have = 0u32;
    let trimmed = text.trim_end_matches('=');
    for c in trimmed.bytes() {
        bits = (bits << 6) | value_of(c)?;
        have += 6;
        if have >= 8 {
            have -= 8;
            out.push((bits >> have) as u8);
            bits &= (1 << have) - 1;
        }
    }
    Some(out)
}

/// The bytes of a picture sent as base64 text. Anything that is not the kind named is refused.
pub fn decode_picture(kind: PictureKind, png_base64: &str) -> AppResult<Vec<u8>> {
    if png_base64.len() > MAX_BASE64_CHARS {
        return Err(AppError::new(
            "picture-too-big",
            "The picture is too big to save. Use fewer charts on the page.",
        ));
    }
    let bytes = decode_base64(png_base64).ok_or_else(bad_picture)?;
    if !kind.matches(&bytes) {
        return Err(bad_picture());
    }
    Ok(bytes)
}

/// A file name for the dialog: plain characters, ending in the kind's extension.
pub fn picture_file_name(kind: PictureKind, suggested: &str) -> String {
    let ext = kind.extension();
    let stem = suggested
        .strip_suffix(&format!(".{ext}"))
        .unwrap_or(suggested);
    let plain: String = stem
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' || c == ' ' {
                c
            } else {
                '-'
            }
        })
        .take(MAX_STEM_CHARS)
        .collect();
    let plain = plain.trim().trim_matches('-').trim();
    let stem = if plain.is_empty() {
        DEFAULT_STEM
    } else {
        plain
    };
    format!("{stem}.{ext}")
}

/// Writes the picture as a new file at `path`, which the person chose. The file name is returned, never
/// the place. When something is already there the picture is not written.
pub fn write_picture(kind: PictureKind, path: &Path, bytes: &[u8]) -> AppResult<String> {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .ok_or_else(bad_picture)?;
    let ext = kind.extension();
    let with_extension = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(ext));
    let target = if with_extension {
        path.to_path_buf()
    } else {
        path.with_file_name(format!("{name}.{ext}"))
    };
    match write_new_with(&target, |file| file.write_all(bytes)) {
        Ok(()) => Ok(target
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or(name)),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Err(AppError::new(
            "name-taken",
            "A file with that name is already there. Choose another name; nothing was written over it.",
        )),
        Err(e) => Err(e.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn encode(bytes: &[u8]) -> String {
        crate::docs_files::base64(bytes)
    }

    #[test]
    fn a_png_round_trips_and_other_data_is_refused() {
        let mut png = PNG_SIGNATURE.to_vec();
        png.extend_from_slice(&[1, 2, 3, 4, 5]);
        assert_eq!(
            decode_picture(PictureKind::Png, &encode(&png)).expect("png"),
            png
        );
        assert_eq!(
            decode_picture(PictureKind::Png, &encode(b"<svg></svg>"))
                .expect_err("svg")
                .code,
            "bad-picture"
        );
        let svg = b"<?xml version=\"1.0\"?>\n<svg xmlns=\"http://www.w3.org/2000/svg\"></svg>";
        assert_eq!(
            decode_picture(PictureKind::Svg, &encode(svg)).expect("svg"),
            svg
        );
        assert!(decode_picture(PictureKind::Svg, &encode(&png)).is_err());
        assert_eq!(
            decode_picture(PictureKind::Png, "not*base64")
                .expect_err("text")
                .code,
            "bad-picture"
        );
        assert_eq!(
            decode_picture(PictureKind::Png, &"A".repeat(MAX_BASE64_CHARS + 1))
                .expect_err("huge")
                .code,
            "picture-too-big"
        );
    }

    #[test]
    fn names_are_plain_and_a_file_is_never_written_over() {
        assert_eq!(
            picture_file_name(PictureKind::Png, "Sales / 2026: q1"),
            "Sales - 2026- q1.png"
        );
        assert_eq!(
            picture_file_name(PictureKind::Svg, "..\\").replace("svg", "png"),
            "dashboard.png"
        );
        assert_eq!(picture_file_name(PictureKind::Png, "a.png"), "a.png");
        let dir = tempfile::tempdir().expect("dir");
        let bytes = PNG_SIGNATURE.to_vec();
        let target = dir.path().join("chart");
        assert_eq!(
            write_picture(PictureKind::Png, &target, &bytes).expect("first"),
            "chart.png"
        );
        let err = write_picture(PictureKind::Png, &dir.path().join("chart.png"), b"other")
            .expect_err("exists");
        assert_eq!(err.code, "name-taken");
        assert_eq!(
            std::fs::read(dir.path().join("chart.png")).expect("read"),
            bytes
        );
    }
}
