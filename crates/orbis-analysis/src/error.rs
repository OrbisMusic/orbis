/// Errors from decoding and measuring a track.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Decode(#[from] orbis_decoder::Error),
    #[error(transparent)]
    Loudness(#[from] ebur128::Error),
    #[error("unknown track duration")]
    UnknownDuration,
    #[error("cancelled")]
    Cancelled,
    #[error("analysis panicked")]
    Panicked,
}

pub type Result<T> = std::result::Result<T, Error>;
