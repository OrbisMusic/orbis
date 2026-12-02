/// Errors from the catalog database and its writer actor.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Sqlite(#[from] rusqlite::Error),
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error("db writer actor stopped")]
    WriterGone,
}

pub type Result<T> = std::result::Result<T, Error>;
