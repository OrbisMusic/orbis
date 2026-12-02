use std::path::PathBuf;

/// Why a file or stream cannot be decoded.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("open {}", path.display())]
    Open { path: PathBuf, source: std::io::Error },
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Symphonia(#[from] symphonia::core::errors::Error),
    #[error("no supported audio track")]
    NoAudioTrack,
    #[error("decoder panicked on {0}")]
    Panicked(String),
    #[error("{0}")]
    InvalidDsd(String),
    #[error("cannot make a file URL from the path")]
    BadPath,
    #[error("{call} failed: OSStatus {status}")]
    AudioToolbox { call: &'static str, status: i32 },
    #[cfg(not(target_os = "macos"))]
    #[error("AudioToolbox is only available on macOS")]
    NoAudioToolbox,
}

pub type Result<T> = std::result::Result<T, Error>;
