mod boot;
mod init;
mod store_sink;
#[cfg(test)]
pub(crate) mod test_boot;

pub use store_sink::StoreSink;

use crate::album_logic::AlbumSort;
use crate::artists::ArtistsViewState;
use crate::composers::ComposersViewState;
use crate::compositions::CompositionsViewState;
use crate::core_facade::CoreAudioFacade;
use crate::core_sync::EngineUiState;
use crate::favorites::FavoritesViewState;
use crate::history::HistoryViewState;
use crate::library_logic::GenreSort;
use crate::listen_later::ListenLaterViewState;
use crate::menubar::MenuBarMarquee;
use crate::mini_player::MiniPlayerState;
use crate::output_picker::OutputPickerState;
use crate::playlist::PlaylistViewState;
use crate::queue::QueueUiState;
use crate::radio::{LiveRadioPlayer, RadioViewState};
use crate::remote_bridge::RemoteBridge;
use crate::responsive::LayoutMetrics;
use crate::search::SearchViewState;
use crate::settings::ai_state::AiEngineUiState;
use crate::shell_state::ShellHostState;
use crate::toast::ToastQueue;
use crate::tracks::TracksViewState;
use crate::user_tags::UserTagsViewState;
use gpui::{Bounds, FocusHandle, Pixels};
use orbis_db::OrbisStore;
use orbis_remote::PairingManager;
use orbis_types::{ClassicalGraphIndex, PersistedSession};
use orbis_types::{Mix, Track};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

pub const SIDEBAR_MIN_WIDTH: f32 = 232.0;
pub const SIDEBAR_MAX_WIDTH: f32 = 360.0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActiveNav {
    Home,
    Search,
    Genres,
    ListenLater,
    Tags,
    Queue,
    History,
    Albums,
    Artists,
    Tracks,
    Favorites,
    Composers,
    Compositions,
    LiveRadio,
    Playlist(String),
    Settings,
    Bookmarks,
    MadeForYou,
    Mix(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SettingsTab {
    #[default]
    General,
    ThemesMods,
    Audio,
    Visualizer,
    AiEngine,
    Library,
    Shortcuts,
    About,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AvatarSubmenu {
    Theme,
    Layout,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModalKind {
    Search,
    About,
    AlbumDetail(String),
    TrackOptions(String),
    TrackMetadata(String),
    TagEditor(String),
    NewPlaylist(Option<String>),
    SmartPlaylist(Box<crate::smart_playlist::SmartEditor>),
    NewTag,
    AddToPlaylist(String),
    FidelityLedger,
    FacetLens,
    VersionsLab(String),
    /// "Wrong match?" for an album (cluster key): pick another catalog release and pin it.
    ReleasePicker(String),
    RemotePair,
    Shortcuts,
    Confirm(ConfirmAction),
}

/// A destructive action held until the user confirms it in [`ModalKind::Confirm`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfirmAction {
    DeleteTag(String),
    DeletePlaylist(String),
    ClearListenLater,
    /// Track ids; the dialog offers library-only removal or deleting the files too.
    RemoveTracks(Vec<String>),
}

pub struct OrbisApp {
    pub focus_handle: FocusHandle,
    pub store: OrbisStore,
    /// Every write the UI makes (see `StoreSink`); `store` only reads.
    pub writes: StoreSink,
    /// Catalog reads off the UI thread (`orbis_db` reader threads).
    pub queries: orbis_types::QueryHandle,
    /// Paged library listings and rows by id; see `library_view`.
    pub pages: crate::library_view::LibraryPages,
    pub audio: CoreAudioFacade,
    /// Shared copy-on-write: workers (display sync, background builds) take a snapshot by cloning the `Arc`;
    /// edits go through `Arc::make_mut`, which copies only while a worker still holds the old snapshot.
    pub tracks: std::sync::Arc<Vec<Track>>,
    pub track_index: HashMap<String, usize>,
    pub classical_graph: ClassicalGraphIndex,
    pub tracks_rev: u64,
    /// Keeps the catalog's display mirror current (`None` on the throwaway fallback db).
    pub display_sync: Option<crate::display_sync::DisplaySync>,
    /// `tracks_rev` last handed to `display_sync`; startup hands over rev 0 itself.
    pub display_synced_rev: u64,
    pub liked_rev: u64,
    /// Bumped on every rating or counted-play change; track tables key their sort on it.
    pub stats_rev: u64,
    pub mixes: Vec<Mix>,
    /// The mixes' (possibly background) build; see `refresh_mixes`.
    pub mixes_bg: crate::bg_cache::BgCache<Vec<Mix>>,
    /// (tracks_rev, day, locale) the mixes were last built for; see `refresh_mixes`.
    pub mixes_stamp: Option<(u64, u64, u8, orbis_types::LocaleId)>,
    pub session: PersistedSession,
    pub nav: ActiveNav,
    pub settings_tab: SettingsTab,
    pub genre_sort: GenreSort,
    pub genre_only_library: bool,
    pub selected_genre: Option<String>,
    pub genre_bio_expanded: bool,
    pub album_sort: AlbumSort,
    pub shelf_sort: AlbumSort,
    // shortcut: loaded once at startup; tracks scanned later sort as newest and show no year until restart.
    pub album_dates: std::sync::Arc<crate::album_logic::AlbumDates>,
    pub album_cache: crate::album_logic::AlbumCache,
    pub album_fav_only: bool,
    pub album_filter: String,
    pub album_filter_active: bool,
    pub album_grid_window: crate::tracks::page_rows::RowWindow,
    pub selected_album: Option<String>,
    /// Album key whose page shows the About tab; any other album opens on Tracks.
    pub album_about: Option<String>,
    pub nav_history: crate::nav_history::NavHistory,
    /// Album / artist / genre page info keyed by route; valid for one (`tracks_rev`, locale) pair.
    pub page_info_cache: std::cell::RefCell<(u64, orbis_types::LocaleId, std::collections::HashMap<String, Option<crate::bookmarks::PageInfo>>)>,
    /// Library groupings keyed by (`tracks_rev`, view inputs): Home, Artists and Genres redraw every frame.
    pub artist_groups_cache: crate::library_logic::KeyedCache<Vec<crate::artists::state::ArtistIndexGroup>>,
    pub genre_groups_cache: crate::library_logic::KeyedCache<Vec<crate::library_logic::GenreIndexGroup>>,
    /// Albums of the artist or genre page on screen (one detail page shows at a time).
    pub detail_page_cache: crate::library_logic::KeyedCache<crate::detail_page::DetailPage>,
    /// `session.liked` as a set, keyed on `liked_rev`; see `is_liked`.
    /// Home's most played artists (positions in `artist_groups()`), keyed on the catalog and the play history.
    pub top_artists_cache: crate::library_logic::KeyedCache<Vec<usize>>,
    /// Listen Later items resolved to track ids; see `listen_later_resolved`.
    pub listen_later_cache: crate::library_logic::KeyedCache<crate::listen_later::ops::ListenLaterResolved>,
    pub liked_set_cache: crate::library_logic::KeyedCache<std::collections::HashSet<String>>,
    pub artists_view: ArtistsViewState,
    pub modal: Option<ModalKind>,
    pub karaoke_open: bool,
    pub visualizer: crate::visualizer::VisualizerState,
    /// Time of the last karaoke glide step, for a frame-rate independent glide.
    pub karaoke_glide_at: Option<std::time::Instant>,
    /// Pause auto-scroll until this instant while the user manually scrolls karaoke lyrics.
    pub karaoke_manual_until: Option<std::time::Instant>,
    /// Per-track manual sync offset `(track_id, seconds)` adjusted from the karaoke controls.
    pub karaoke_offset: Option<(String, f64)>,
    pub karaoke_hovered: bool,
    pub karaoke_controls_alpha: f32,
    pub karaoke_peek_until: Option<std::time::Instant>,
    /// Track id and time of the last DB look-up for its analysed waveform (the scanner's placeholder is shown until then).
    pub wave_probe: Option<(String, std::time::Instant)>,
    /// The playing track's waveform (track id, wave), read on demand: the catalog loads without waves.
    pub current_wave: Option<(String, Vec<u8>)>,
    /// Cached region views (sidebar, stage, player bar); see `region_views`.
    pub region_views: std::cell::RefCell<crate::region_views::RegionViews>,
    /// Renders per view, for tests that prove only changed regions redraw.
    pub counters: crate::render_counters::RenderCounters,
    pub avatar_menu_open: bool,
    /// Notification center panel under the titlebar bell.
    pub notif_open: bool,
    pub avatar_submenu: Option<AvatarSubmenu>,
    /// Hover-open sort dropdown (its id) and whether the pointer is still over its button or list.
    pub open_select: Option<&'static str>,
    pub select_hot: bool,
    pub output_picker: OutputPickerState,
    pub vol_ui: crate::volume_morph::VolumeMorph,
    pub rating_hover: Option<(String, u8)>,
    pub mini_player: MiniPlayerState,
    pub spotlight: crate::spotlight::SpotlightState,
    pub desktop_widgets: crate::desktop_widgets::DesktopWidgets,
    pub queue_ui: QueueUiState,
    /// The core-owned queue as the UI sees it (see `queue::view`).
    pub queue: crate::queue::view::QueueView,
    pub tracks_view: TracksViewState,
    /// The album page's tracks table; `only_album` follows `selected_album`.
    pub album_table: TracksViewState,
    /// The genre page's tracks table; `focus_genre` follows `selected_genre`.
    pub genre_table: TracksViewState,
    /// The open playlist's tracks table (sort, column search, columns); rows come from the playlist.
    pub playlist_table: TracksViewState,
    pub mix_table: TracksViewState,
    pub hovered_track_row: Option<String>,
    pub favorites_view: FavoritesViewState,
    pub history_view: HistoryViewState,
    pub listen_later_view: ListenLaterViewState,
    pub composers_view: ComposersViewState,
    pub compositions_view: CompositionsViewState,
    pub radio_view: RadioViewState,
    pub radio_player: LiveRadioPlayer,
    pub user_tags_view: UserTagsViewState,
    pub search_view: SearchViewState,
    pub playlist_view: PlaylistViewState,
    pub ai_ui: AiEngineUiState,
    pub engine_ui: EngineUiState,
    pub shell: ShellHostState,
    pub input_text: String,
    pub lens_filter: String,
    pub active_deck_id: String,
    pub exclusive_mode: bool,
    pub resync_delay_ms: u16,
    pub remote_auth: Arc<PairingManager>,
    pub remote_port: u16,
    pub remote_bridge: RemoteBridge,
    pub shelf_offset: usize,
    pub shelf_wheel_accum: f32,
    pub carousel_drag: Option<crate::carousel_drag::CarouselDrag>,
    pub mfy_menu: Option<String>,
    pub detail_menu: Option<&'static str>,
    pub menu_hot: Option<bool>,
    pub shelf_step_px: f32,
    pub toasts: ToastQueue,
    pub menubar: MenuBarMarquee,
    pub dock_icon: crate::dock_icon::DockIcon,
    pub spectro: crate::spectrogram_view::SpectroState,
    pub spectro_drawer: crate::spectrogram_view::SpectroDrawer,
    pub wave_bounds: Option<Bounds<Pixels>>,
    pub vol_bounds: Option<Bounds<Pixels>>,
    pub wave_dragging: bool,
    pub sidebar_width: f32,
    pub resizing_sidebar: bool,
    pub compact_sidebar_open: bool,
    pub layout: LayoutMetrics,
    pub(crate) applied_blur: bool,
    pub importing: bool,
    /// Wakes the demand-driven event loop (core events, config watcher).
    pub wake_tx: async_channel::Sender<()>,
    pub(crate) sleep_timer: Option<crate::sleep_timer::SleepTimer>,
    /// Live `ui.sock` control plane; dropping it removes the socket file.
    pub(crate) ui_socket: Option<crate::ui_socket::UiSocketServer>,
    pub(crate) persist_dirty: bool,
    pub(crate) last_persist: Instant,
    /// Shortcut overrides last bound to GPUI (`None` until the first frame binds them).
    pub(crate) applied_shortcuts: Option<std::collections::BTreeMap<String, String>>,
    /// Settings ▸ Shortcuts row waiting for a chord, and why the last one was refused.
    pub(crate) shortcut_rec: Option<&'static str>,
    pub(crate) shortcut_rec_error: Option<String>,
    /// When ⌘ went down with no key yet (sidebar badges show after a beat); modifiers held now.
    pub(crate) cmd_down_at: Option<Instant>,
    pub(crate) held_mods: gpui::Modifiers,
}
