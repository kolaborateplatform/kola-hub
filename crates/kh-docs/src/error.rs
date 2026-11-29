//! Errors the Docs engine can return. Messages are plain words for the person at the screen.

use std::fmt;

/// Why a document could not be read or written.
#[derive(Debug)]
pub enum DocsError {
    /// The underlying reader or writer failed.
    Io(std::io::Error),
    /// The input is bigger than the limit for its kind.
    TooLarge,
    /// A text file is not valid UTF-8.
    NotText,
    /// The file is not a Word document we can read.
    NotAWordFile,
    /// The file has a document type definition, which is refused.
    Dtd,
    /// The archive holds more entries than we accept.
    TooManyEntries,
    /// The archive would unpack to more than we accept.
    TooBigUnpacked,
    /// An entry shrinks so much that it looks like a zip bomb.
    SuspiciousRatio,
    /// The XML is nested deeper than we accept.
    TooDeep,
    /// The archive is password protected.
    Encrypted,
    /// The file is damaged.
    Malformed,
}

impl DocsError {
    /// A short stable code for the interface to map to a translated message.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Io(_) => "io",
            Self::TooLarge => "tooLarge",
            Self::NotText => "notText",
            Self::NotAWordFile => "notAWordFile",
            Self::Dtd => "dtd",
            Self::TooManyEntries => "tooManyEntries",
            Self::TooBigUnpacked => "tooBigUnpacked",
            Self::SuspiciousRatio => "suspiciousRatio",
            Self::TooDeep => "tooDeep",
            Self::Encrypted => "encrypted",
            Self::Malformed => "malformed",
        }
    }
}

impl fmt::Display for DocsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Self::Io(e) => return write!(f, "The file could not be read or written: {e}"),
            Self::TooLarge => "This file is too big to open here.",
            Self::NotText => "This file is not plain text.",
            Self::NotAWordFile => "This is not a Word document.",
            Self::Dtd => "This file uses a feature that is not safe to open.",
            Self::TooManyEntries => "This file holds too many parts to open safely.",
            Self::TooBigUnpacked => "This file would grow too large when opened.",
            Self::SuspiciousRatio => {
                "This file looks like it was made to cause harm, so it was not opened."
            }
            Self::TooDeep => "This file is built too deeply to open safely.",
            Self::Encrypted => "This file is protected by a password.",
            Self::Malformed => "This file is damaged and could not be read.",
        };
        f.write_str(text)
    }
}

impl std::error::Error for DocsError {}

impl From<std::io::Error> for DocsError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

/// Result alias for this crate.
pub type Result<T> = std::result::Result<T, DocsError>;
