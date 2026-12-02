use std::path::PathBuf;

/// Errors from tagging, fingerprinting, artwork scaling and watching the library.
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
    #[error("invalid image dimensions: {0}x{1}")]
    InvalidDimensions(u32, u32),
    #[error("image buffer size overflow")]
    BufferOverflow,
    #[error("pixel buffer too small")]
    PixelBufferTooSmall,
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
}

pub type Result<T> = std::result::Result<T, Error>;
