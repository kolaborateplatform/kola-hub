//! What can go wrong, in words a person can act on.

/// Everything this crate can refuse to do.
#[derive(Debug, thiserror::Error)]
pub enum SlidesError {
    /// A size, count or length is over what a deck may hold.
    #[error("{what} is over the limit of {limit}")]
    OverLimit {
        /// What was too big, in plain words.
        what: &'static str,
        /// The most allowed.
        limit: usize,
    },
    /// A deck must keep at least one slide.
    #[error("a deck needs at least one slide")]
    NoSlides,
    /// A slide number that is not in the deck.
    #[error("there is no slide {0}")]
    NoSuchSlide(usize),
    /// Two slides share one id.
    #[error("two slides have the same id")]
    DuplicateId,
    /// The deck was saved by a newer version.
    #[error("this deck was saved by a newer version (format {0})")]
    NewerVersion(u32),
    /// The deck file could not be read.
    #[error("the deck could not be read: {0}")]
    Unreadable(String),
    /// A picture is not a PNG or JPEG, or is damaged.
    #[error("the picture is not a usable PNG or JPEG file: {0}")]
    BadPicture(&'static str),
    /// A PowerPoint file could not be read, with the reason in plain words.
    #[error("the PowerPoint file cannot be opened: {0}")]
    BadPptx(&'static str),
    /// Writing the output failed.
    #[error("the file could not be written: {0}")]
    Write(String),
}
