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
    /// The writer's queue is full; a non-waiting write was not queued.
    #[error("db writer is busy")]
    WriterBusy,
    /// Evicted from the open listings, never opened, or asked for the other kind of page.
    #[error("listing {0} is not open")]
    ListingClosed(u64),
    #[error(transparent)]
    Tag(#[from] lofty::error::LoftyError),
    #[error("invalid or corrupt DSF header")]
    InvalidDsf,
}

pub type Result<T> = std::result::Result<T, Error>;
