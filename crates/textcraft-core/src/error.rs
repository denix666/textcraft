use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum EditorError {
    #[error("No file path; use Save As first")]
    MissingPath,
    #[error("Character position {position} exceeds document length {length}")]
    InvalidPosition { position: usize, length: usize },
    #[error("Invalid character range {start}..{end} for document length {length}")]
    InvalidRange {
        start: usize,
        end: usize,
        length: usize,
    },
    #[error("Search text must not be empty")]
    EmptySearch,
    #[error("Cannot access {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
}

pub type Result<T> = std::result::Result<T, EditorError>;
