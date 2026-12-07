use thiserror::Error;

#[derive(Debug, Error)]
pub enum PlatformError {
    #[error("core error: {0}")]
    Core(#[from] tk_core::CoreError),

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("HTTP error: {0}")]
    Http(#[from] reqwest::Error),

    #[error("command execution failed: {0}")]
    CommandFailed(String),

    #[error("archive error: {0}")]
    Archive(String),
}
