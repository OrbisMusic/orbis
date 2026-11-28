//! Open-licensed online music catalog search, instant preview cache, and 1-click local downloader.

pub mod cache;
pub mod downloader;
mod part_files;
pub mod providers;
pub mod security;
mod tagger;
pub mod types;

pub use cache::{fetch_online_thumb, fetch_preview_clip, prune_cache_dir};
pub use downloader::{CatalogDownloader, DownloadRequest};
pub use providers::{fetch_release_tracks, search_all};
pub use security::{build_download_path, default_downloads_dir, is_allowed_host, sanitize_component, validate_allowed_url};
pub use types::{
    AudioFormat, OnlineItem, OnlineLicense, OnlineSearchResult, OnlineSource, ProviderStatus,
    ReleaseTrack, SearchFilter, TransferEvent, format_bytes,
};
