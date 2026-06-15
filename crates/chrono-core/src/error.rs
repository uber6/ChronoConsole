use thiserror::Error;

pub type Result<T> = std::result::Result<T, ChronoError>;

#[derive(Debug, Error)]
pub enum ChronoError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("config error: {0}")]
    Config(String),
    #[error("storage error: {0}")]
    Storage(String),
    #[error("session error: {0}")]
    Session(String),
    #[error("pty error: {0}")]
    Pty(String),
}
