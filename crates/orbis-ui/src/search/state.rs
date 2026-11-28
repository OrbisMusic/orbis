use super::cache::{LocalLibraryIndex, OfflineCache, match_library_track};
use super::text_edit::SharedInputLayout;
use orbis_catalog::{
    AudioFormat, CatalogDownloader, OnlineItem, OnlineSource, ProviderStatus, ReleaseTrack,
    SearchFilter,
};
use orbis_types::{SearchHit, Track};
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

pub const ALBUM_CONFIRM_THRESHOLD_BYTES: u64 = 1024 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SearchScope {
    #[default]
    All,
    Offline,
    Online,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SourceFilter {
    #[default]
    All,
    InternetArchive,
    Jamendo,
    Wikimedia,
}

impl SourceFilter {
    pub const fn as_online_source(self) -> Option<OnlineSource> {
        match self {
            Self::All => None,
            Self::InternetArchive => Some(OnlineSource::InternetArchive),
            Self::Jamendo => Some(OnlineSource::Jamendo),
            Self::Wikimedia => Some(OnlineSource::Wikimedia),
        }
    }
}

#[derive(Debug, Clone)]
pub enum DownloadState {
    Queued { cancel: Arc<AtomicBool> },
    Downloading { done: u64, total: Option<u64>, cancel: Arc<AtomicBool> },
    Tagging,
    Completed { track_id: String, remote_only: bool },
    Failed(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum PreviewStatus {
    #[default]
    Idle,
    Buffering { id: String, title: String, artist: String },
    Playing { id: String, title: String, artist: String },
}

impl PreviewStatus {
    pub fn active_id(&self) -> Option<&str> {
        match self {
            Self::Idle => None,
            Self::Buffering { id, .. } | Self::Playing { id, .. } => Some(id.as_str()),
        }
    }

    pub fn is_buffering(&self, id: &str) -> bool {
        matches!(self, Self::Buffering { id: cur, .. } if cur == id)
    }

    pub fn is_playing(&self, id: &str) -> bool {
        matches!(self, Self::Playing { id: cur, .. } if cur == id)
    }
}

#[derive(Debug, Clone)]
pub enum ReleaseExpandState {
    Loading,
    Loaded(Vec<ReleaseTrack>),
    Error(String),
}

pub struct SearchViewState {
    pub query: String,
    pub committed_query: String,
    pub selected_range: Range<usize>,
    pub selection_reversed: bool,
    pub selecting: bool,
    pub marked_range: Option<Range<usize>>,
    pub(crate) input_layout: SharedInputLayout,
    pub input_focused: bool,
    pub scope: SearchScope,
    pub source: SourceFilter,
    pub lossless_only: bool,
    pub request_gen: u64,
    pub online_loading: bool,
    pub offline_hits: Vec<SearchHit>,
    pub offline_hits_rev: u64,
    pub(crate) offline_cache: OfflineCache,
    pub(crate) local_index: LocalLibraryIndex,
    pub online_items: Vec<OnlineItem>,
    pub provider_statuses: Vec<(OnlineSource, ProviderStatus)>,
    pub expanded_releases: HashMap<String, ReleaseExpandState>,
    pub downloads: HashMap<String, DownloadState>,
    pub confirm_album_id: Option<String>,
    pub preview: PreviewStatus,
    pub preview_gen: u64,
    pub thumbs: HashMap<String, PathBuf>,
    pub thumbs_pending: HashSet<String>,
    pub downloader: CatalogDownloader,
}

impl Default for SearchViewState {
    fn default() -> Self {
        Self {
            query: String::new(),
            committed_query: String::new(),
            selected_range: 0..0,
            selection_reversed: false,
            selecting: false,
            marked_range: None,
            input_layout: SharedInputLayout::default(),
            input_focused: true,
            scope: SearchScope::All,
            source: SourceFilter::All,
            lossless_only: false,
            request_gen: 0,
            online_loading: false,
            offline_hits: Vec::new(),
            offline_hits_rev: 0,
            offline_cache: OfflineCache::default(),
            local_index: LocalLibraryIndex::default(),
            online_items: Vec::new(),
            provider_statuses: Vec::new(),
            expanded_releases: HashMap::new(),
            downloads: HashMap::new(),
            confirm_album_id: None,
            preview: PreviewStatus::Idle,
            preview_gen: 0,
            thumbs: HashMap::new(),
            thumbs_pending: HashSet::new(),
            downloader: CatalogDownloader::new(3),
        }
    }
}

impl SearchViewState {
    pub fn reset_transient(&mut self) {
        self.input_focused = false;
        self.selecting = false;
        self.marked_range = None;
        self.confirm_album_id = None;
    }

    pub fn set_query_end(&mut self, q: String) {
        let len = q.len();
        self.query = q;
        self.selected_range = len..len;
        self.selection_reversed = false;
        self.selecting = false;
        self.marked_range = None;
    }

    pub fn clear_query(&mut self) {
        self.query.clear();
        self.committed_query.clear();
        self.selected_range = 0..0;
        self.selection_reversed = false;
        self.selecting = false;
        self.marked_range = None;
        self.request_gen = self.request_gen.wrapping_add(1);
        self.offline_hits.clear();
        self.offline_hits_rev = self.offline_hits_rev.wrapping_add(1);
        self.offline_cache.clear();
        self.online_items.clear();
        self.provider_statuses.clear();
        self.online_loading = false;
        self.confirm_album_id = None;
    }

    pub fn sync_caches(&mut self, tracks: &[Track], track_index: &HashMap<String, usize>, tracks_rev: u64) {
        self.local_index.sync(tracks, tracks_rev);
        self.offline_cache.sync(tracks, track_index, &self.offline_hits, &self.committed_query, tracks_rev, self.offline_hits_rev);
    }

    pub fn filter(&self) -> SearchFilter {
        SearchFilter { source: self.source.as_online_source(), lossless_only: self.lossless_only }
    }

    pub fn is_stale_gen(&self, req_gen: u64) -> bool {
        req_gen != self.request_gen
    }

    pub fn filtered_online_items(&self) -> Vec<&OnlineItem> {
        self.online_items
            .iter()
            .filter(|it| {
                self.source.as_online_source().is_none_or(|src| it.source == src)
                    && (!self.lossless_only || it.format.is_lossless())
            })
            .collect()
    }

    pub fn active_download_count(&self) -> usize {
        self.downloads
            .values()
            .filter(|s| matches!(s, DownloadState::Queued { .. } | DownloadState::Downloading { .. } | DownloadState::Tagging))
            .count()
    }

    pub fn has_active_spinners(&self) -> bool {
        self.online_loading
            || matches!(self.preview, PreviewStatus::Buffering { .. })
            || self.expanded_releases.values().any(|s| matches!(s, ReleaseExpandState::Loading))
            || self.active_download_count() > 0
    }

    pub fn needs_album_confirm(total_bytes: u64) -> bool {
        total_bytes > ALBUM_CONFIRM_THRESHOLD_BYTES
    }

    pub fn match_library_track<'a>(
        tracks: &'a [Track],
        base_dir: &Path,
        artist: &str,
        album: &str,
        title: &str,
        track_num: Option<u16>,
        format: &AudioFormat,
    ) -> Option<&'a Track> {
        match_library_track(tracks, base_dir, artist, album, title, track_num, format)
    }
}
