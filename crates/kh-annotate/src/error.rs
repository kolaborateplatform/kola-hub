//! Errors, in plain words for the screen.

/// Why an Annotate action failed.
#[derive(Debug)]
pub enum AnnotateError {
    /// The labels database could not be read or written.
    Database(String),
    /// The database was made by a newer version of Kola Hub.
    NewerVersion,
    /// The set, review or record does not exist.
    NotFound(&'static str),
    /// The request does not make sense (bad key, empty name and so on).
    Invalid(String),
    /// A limit was passed.
    TooLarge(String),
    /// A file is not what it claims to be, or belongs to other records.
    WrongFile(String),
    /// The destination refused the bytes, or the source could not be read.
    Io(String),
}

impl AnnotateError {
    /// A sentence for the person using the app.
    pub fn message(&self) -> String {
        match self {
            Self::Database(e) => format!("The labels could not be saved or read: {e}"),
            Self::NewerVersion => {
                "These labels were made by a newer version of Kola Hub. Update Kola Hub to open them."
                    .into()
            }
            Self::NotFound(what) => format!("That {what} could not be found."),
            Self::Invalid(m) | Self::TooLarge(m) | Self::WrongFile(m) | Self::Io(m) => m.clone(),
        }
    }
}

impl std::fmt::Display for AnnotateError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message())
    }
}

impl std::error::Error for AnnotateError {}

impl From<rusqlite::Error> for AnnotateError {
    fn from(e: rusqlite::Error) -> Self {
        Self::Database(e.to_string())
    }
}

impl From<std::io::Error> for AnnotateError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(format!("The file could not be read or written: {e}"))
    }
}

/// Result type for this crate.
pub type Result<T> = std::result::Result<T, AnnotateError>;
