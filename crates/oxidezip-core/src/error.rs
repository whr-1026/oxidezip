use std::path::PathBuf;
use thiserror::Error;

/// Unified error type for all OxideZip operations.
#[derive(Debug, Error)]
pub enum OxideError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Unsupported archive format: {0}")]
    UnsupportedFormat(String),

    #[error("Invalid password for encrypted archive")]
    InvalidPassword,

    #[error("Password required to access encrypted archive")]
    PasswordRequired,

    #[error("Blocked unsafe path traversal attempt: {0}")]
    PathTraversal(String),

    #[error("Zip bomb detected: extracted size would exceed limit ({attempted} > {limit} bytes)")]
    ZipBombDetected { limit: u64, attempted: u64 },

    #[error("Archive exceeds maximum allowed entry count ({limit})")]
    TooManyEntries { limit: usize },

    #[error("Corrupted archive: {0}")]
    CorruptedArchive(String),

    #[error("Destination file already exists: {0}")]
    FileExists(PathBuf),

    #[error("Entry not found in archive: {0}")]
    EntryNotFound(String),

    #[error("Operation cancelled by user")]
    Cancelled,

    #[error("Codec error: {0}")]
    Codec(String),

    #[error("Archive error: {0}")]
    Archive(String),
}

pub type Result<T> = std::result::Result<T, OxideError>;
