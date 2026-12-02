use std::path::PathBuf;

/// Errors from catalog search, preview caching and downloads; the texts reach the user as-is.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Http(#[from] reqwest::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Join(#[from] tokio::task::JoinError),
    /// reqwest does not re-export `url::ParseError`, so its text is kept.
    #[error("invalid URL: {0}")]
    InvalidUrl(String),
    #[error("disallowed URL scheme: {0}")]
    DisallowedScheme(String),
    #[error("URL credentials are not allowed")]
    UrlCredentials,
    #[error("missing URL host")]
    MissingHost,
    #[error("disallowed catalog host: {0}")]
    DisallowedHost(String),
    /// The shared client is built once; its build error is kept as text so every caller can see it.
    #[error("{0}")]
    HttpClient(String),
    #[error("unsafe relative download path")]
    UnsafePath,
    #[error("download path escaped base directory")]
    PathEscapesBase,
    #[error("Network read error: {0}")]
    NetworkRead(reqwest::Error),
    #[error("Response exceeded {0} byte safety limit")]
    ResponseTooLarge(usize),
    #[error("empty preview audio response")]
    EmptyPreview,
    #[error("thumbnail exceeds size limit")]
    ThumbTooLarge,
    #[error("thumbnail exceeded size limit while reading")]
    ThumbGrewTooLarge,
    #[error("empty thumbnail response")]
    EmptyThumb,
    #[error("file exceeds 500 MB safety limit")]
    DownloadTooLarge,
    #[error("download exceeded 500 MB safety limit")]
    DownloadGrewTooLarge,
    #[error("no free file name for {}", .0.display())]
    NoFreeName(PathBuf),
    #[error("Downloaded file could not be scanned as supported audio")]
    NotAudio,
}

pub type Result<T> = std::result::Result<T, Error>;
