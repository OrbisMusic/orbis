//! Open-licensed online music catalog search, instant preview cache, and 1-click local downloader.

pub mod cache;
pub mod downloader;
mod error;
mod live_stream;
mod part_files;
pub mod providers;
pub mod security;
mod tagger;
pub mod types;

pub use cache::{fetch_online_thumb, fetch_preview_clip, prune_cache_dir};
pub use downloader::{CatalogDownloader, DownloadRequest};
pub use error::{Error, Result};
pub use live_stream::{LiveStreamReader, open_live_stream};
pub use providers::{fetch_release_tracks, search_all};
#[allow(deprecated)]
pub use security::read_response_bounded;
pub use security::{
    USER_AGENT, build_download_path, default_downloads_dir, ensure_tls_provider, is_allowed_host, read_body_bounded, sanitize_component, validate_allowed_url,
};
pub use types::{
    AudioFormat, OnlineItem, OnlineLicense, OnlineSearchResult, OnlineSource, ProviderStatus, ReleaseTrack, SearchFilter, TransferEvent, format_bytes,
};
