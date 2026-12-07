//! What can go wrong, in words a person can act on.

/// Everything this crate can refuse to do.
#[derive(Debug, thiserror::Error)]
pub enum DesignError {
    /// A size, count or length is over what a design may hold.
    #[error("{what} is over the limit of {limit}")]
    OverLimit {
        /// What was too big, in plain words.
        what: &'static str,
        /// The most allowed.
        limit: usize,
    },
    /// A number is outside the range that fits on a page.
    #[error("{what} must be between {min} and {max}")]
    OutOfRange {
        /// What was out of range, in plain words.
        what: &'static str,
        /// The least allowed.
        min: i32,
        /// The most allowed.
        max: i32,
    },
    /// An item number that is not in the design.
    #[error("there is no item {0}")]
    NoSuchItem(u32),
    /// A page number that is not in the design.
    #[error("there is no page {0}")]
    NoSuchPage(u32),
    /// An item that is locked, or inside a locked group, cannot be changed.
    #[error("item {0} is locked")]
    Locked(u32),
    /// A value or a change that is not allowed, in plain words.
    #[error("{0}")]
    Invalid(&'static str),
    /// Two items or pages share one id.
    #[error("two items have the same id")]
    DuplicateId,
    /// More different pictures than a design may use.
    #[error("the design uses more than {0} different pictures")]
    TooManyPictures(usize),
    /// The design was saved by a newer version.
    #[error("this design was saved by a newer version (format {0})")]
    NewerVersion(u32),
    /// The design file could not be read.
    #[error("the design could not be read: {0}")]
    Unreadable(String),
    /// A page for a PDF cannot be used.
    #[error("this PDF page cannot be used: {0}")]
    BadPage(&'static str),
    /// Text in a PDF page uses characters the embedded font does not have.
    #[error("the font does not have these characters: {0}")]
    UnsupportedText(String),
    /// An SVG file that cannot be opened as a drawing, in plain words.
    #[error("{0}")]
    BadSvg(&'static str),
    /// Writing the output failed.
    #[error("the file could not be written: {0}")]
    Write(String),
}
