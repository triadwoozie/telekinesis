use thiserror::Error;

#[derive(Debug, Error)]
pub enum CoreError {
    #[error("path traversal or unsafe path rejected: {0}")]
    UnsafePath(String),

    #[error("cleanup refused outside managed directories: {0}")]
    UnsafeCleanupTarget(String),

    #[error("unsafe cleanup path rejected: {0}")]
    UnsafeCleanupPath(std::path::PathBuf),

    #[error("invalid Windows shortcut: {0}")]
    InvalidShortcut(String),

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("database error: {0}")]
    Database(#[from] rusqlite::Error),

    #[error("serialization error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("HTTP error: {0}")]
    Http(#[from] reqwest::Error),

    #[error("PE parsing error: {0}")]
    Pe(String),

    #[error("integrity check failed: {0}")]
    IntegrityFailed(String),

    #[error("app update: {0}")]
    Update(String),
}
