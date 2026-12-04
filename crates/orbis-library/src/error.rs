use std::path::PathBuf;

/// Errors from tagging, fingerprinting, the artwork cache and watching the library.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Db(#[from] orbis_db::Error),
    #[error(transparent)]
    Tag(#[from] lofty::error::LoftyError),
    #[error(transparent)]
    Watch(#[from] notify::Error),
    #[error("CUE sheet tracks share one album file; edit tags on the audio file instead")]
    CueTrack,
    #[error("audio file must be an existing regular file: {}", .0.display())]
    NotRegularFile(PathBuf),
    #[error("no writable tag for {}", .0.display())]
    NoWritableTag(PathBuf),
    #[error("{} changed on disk while tagging; not overwriting it", .0.display())]
    ChangedOnDisk(PathBuf),
    #[error("failed to allocate unique temporary sibling file")]
    NoTempName,
    #[error("unsupported audio format for tag writing: {0}")]
    UnsupportedFormat(String),
    #[error("invalid or corrupt DSF header")]
    InvalidDsf,
    #[error("invalid value '{1}' for {0}")]
    InvalidFieldValue(&'static str, String),
}

pub type Result<T> = std::result::Result<T, Error>;
