use std::path::PathBuf;

/// Errors from starting the core, the UDS daemon and talking to a running instance over its sockets.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Db(#[from] orbis_db::Error),
    #[error(transparent)]
    Search(#[from] orbis_search::Error),
    #[error(transparent)]
    Deck(#[from] orbis_deck::Error),
    #[error("UDS reply exceeded maximum allowed size")]
    ReplyTooLarge,
    #[error("invalid socket path without parent directory")]
    NoSocketParent,
    #[error("refusing to replace non-socket path {}", .0.display())]
    NotASocket(PathBuf),
    #[error("another Orbis instance is already running on {}", .0.display())]
    AlreadyRunning(PathBuf),
}

pub type Result<T> = std::result::Result<T, Error>;
