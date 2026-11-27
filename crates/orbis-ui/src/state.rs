use crate::album_logic::AlbumSort;
use crate::core_facade::CoreAudioFacade;
use crate::core_sync::EngineUiState;
use crate::favorites::FavoritesViewState;
use crate::history::HistoryViewState;
use crate::library_logic::GenreSort;
use crate::menubar::MenuBarMarquee;
use crate::mini_player::MiniPlayerState;
use crate::output_picker::OutputPickerState;
use crate::playlist::PlaylistViewState;
use crate::queue::QueueUiState;
use crate::remote_bridge::{RemoteBridge, RemoteConnectSession};
use crate::responsive::LayoutMetrics;
use crate::settings::ai_state::AiEngineUiState;
use crate::toast::{ToastKind, ToastQueue};
use crate::tracks::TracksViewState;
use gpui::{Bounds, Context, FocusHandle, Pixels, Timer};
use orbis_control::OrbisCore;
use orbis_db::{OrbisDb, OrbisStore, PersistedSession};
use orbis_remote::PairingManager;
use orbis_types::{Mix, Track, VolumeMode};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const SIDEBAR_MIN_WIDTH: f32 = 232.0;
pub const SIDEBAR_MAX_WIDTH: f32 = 360.0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActiveNav {
    Home,
    Genres,
    Queue,
    History,
    Albums,
    Tracks,
    Favorites,
    Playlist(String),
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SettingsTab {
    #[default]
    General,
    Audio,
    AiEngine,
    Library,
    About,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AvatarSubmenu {
    Theme,
    UiSurface,
    DeckPreset,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModalKind {
    Search,
    AlbumDetail(String),
    TrackOptions(String),
    NewPlaylist(Option<String>),
    AddToPlaylist(String),
    FidelityLedger,
    FacetLens,
    RemotePair,
    Shortcuts,
}

pub struct OrbisApp {
    pub focus_handle: FocusHandle,
    pub store: OrbisStore,
    pub audio: CoreAudioFacade,
    pub tracks: Vec<Track>,
    pub track_index: HashMap<String, usize>,
    pub mixes: Vec<Mix>,
    pub session: PersistedSession,
    pub nav: ActiveNav,
    pub settings_tab: SettingsTab,
    pub genre_sort: GenreSort,
    pub genre_only_library: bool,
    pub selected_genre: Option<String>,
    pub genre_bio_expanded: bool,
    pub album_sort: AlbumSort,
    pub album_fav_only: bool,
    pub album_filter: String,
    pub album_filter_active: bool,
    pub selected_album: Option<String>,
    pub modal: Option<ModalKind>,
    pub avatar_menu_open: bool,
    pub avatar_submenu: Option<AvatarSubmenu>,
    pub output_picker: OutputPickerState,
    pub mini_player: MiniPlayerState,
    pub queue_ui: QueueUiState,
    pub tracks_view: TracksViewState,
    pub favorites_view: FavoritesViewState,
    pub history_view: HistoryViewState,
    pub playlist_view: PlaylistViewState,
    pub ai_ui: AiEngineUiState,
    pub engine_ui: EngineUiState,
    pub input_text: String,
    pub lens_filter: String,
    pub active_deck_id: String,
    pub exclusive_mode: bool,
    pub resync_delay_ms: u16,
    pub remote_auth: Arc<PairingManager>,
    pub remote_port: u16,
    pub remote_bridge: RemoteBridge,
    pub shelf_offset: usize,
    pub toasts: ToastQueue,
    pub menubar: MenuBarMarquee,
    pub wave_bounds: Option<Bounds<Pixels>>,
    pub vol_bounds: Option<Bounds<Pixels>>,
    pub wave_dragging: bool,
    pub sidebar_width: f32,
    pub resizing_sidebar: bool,
    pub compact_sidebar_open: bool,
    pub layout: LayoutMetrics,
    pub(crate) applied_blur: bool,
    pub importing: bool,
    pub(crate) tick_counter: u8,
    pub(crate) persist_dirty: bool,
    pub(crate) last_persist: Instant,
}

impl OrbisApp {
    pub fn new(cx: &mut Context<Self>) -> Self { Self::new_with_remote(cx, None) }

    pub fn new_with_remote(cx: &mut Context<Self>, remote_session: Option<RemoteConnectSession>) -> Self {
        let mut toasts = ToastQueue::new();
        let store = match OrbisStore::open_default() {
            Ok(s) => s,
            Err(_) => {
                toasts.push(ToastKind::Error, "Database unavailable — running temporary session");
                let fallback = std::env::temp_dir().join(format!("orbis-fallback-{}.sqlite", std::process::id()));
                OrbisStore::open(&fallback, OrbisStore::app_support_dir()).expect("sqlite fallback must open")
            }
        };
        let (tracks, mixes) = store.load_catalog();
        let track_index: HashMap<String, usize> = tracks.iter().enumerate().map(|(i, t)| (t.id.clone(), i)).collect();
        let ids: Vec<String> = tracks.iter().map(|t| t.id.clone()).collect();
        let session = store.load_session(&ids);
        let history_view = HistoryViewState::from_existing(&session.play_history);
        crate::theme::sync_native_appearance(session.color_mode);

        let app_dir = OrbisStore::app_support_dir();
        let is_remote = remote_session.is_some();
        let remote_bridge = match remote_session {
            Some(sess) => {
                toasts.push(ToastKind::Blank, format!("Remote GPUI Mode -> {}", sess.endpoint));
                RemoteBridge::from_remote(sess)
            }
            None => {
                let core = OrbisCore::start(&app_dir, tracks.clone()).expect("OrbisCore must start");
                RemoteBridge::local(core)
            }
        };

        let mut audio = CoreAudioFacade::from_handle(remote_bridge.core_handle(), is_remote);
        if !is_remote {
            audio.sync_dsp(session.dsp.clone(), session.volume_mode, session.volume, session.muted);
            if !session.queue.is_empty() {
                audio.set_queue(session.queue.clone(), session.slot, false, session.elapsed);
            }
        }
        let remote_db = OrbisDb::open(&app_dir.join("orbis.sqlite")).ok();

        cx.spawn(async move |this, cx| loop {
            let delay = match this.update(cx, |app, cx| app.on_tick(cx)) {
                Ok(d) => d,
                Err(_) => break,
            };
            Timer::after(delay).await;
        })
        .detach();

        cx.spawn(async move |this, cx| {
            let _ = this.update(cx, |app, cx| app.scan_ai_engines(false, cx));
        })
        .detach();

        Self {
            focus_handle: cx.focus_handle(),
            store, audio, tracks, track_index, mixes, session,
            nav: ActiveNav::Home, settings_tab: SettingsTab::General,
            genre_sort: GenreSort::ByAlbums, genre_only_library: false, selected_genre: None, genre_bio_expanded: false,
            album_sort: AlbumSort::ByArtist, album_fav_only: false, album_filter: String::new(), album_filter_active: false, selected_album: None,
            modal: None, avatar_menu_open: false, avatar_submenu: None,
            output_picker: OutputPickerState::default(), mini_player: MiniPlayerState::default(),
            queue_ui: QueueUiState::default(), tracks_view: TracksViewState::default(),
            favorites_view: FavoritesViewState::default(), history_view,
            playlist_view: PlaylistViewState::default(), ai_ui: AiEngineUiState::default(),
            engine_ui: EngineUiState::init(),
            input_text: String::new(), lens_filter: String::new(),
            active_deck_id: "studio-reference".into(), exclusive_mode: false, resync_delay_ms: 50,
            remote_auth: Arc::new(PairingManager::new(remote_db)),
            remote_port: 47_675, remote_bridge, shelf_offset: 0, toasts,
            menubar: MenuBarMarquee::new(), wave_bounds: None, vol_bounds: None, wave_dragging: false,
            sidebar_width: SIDEBAR_MIN_WIDTH, resizing_sidebar: false, compact_sidebar_open: false,
            layout: LayoutMetrics::default(), applied_blur: true, importing: false, tick_counter: 0,
            persist_dirty: false, last_persist: Instant::now(),
        }
    }

    pub fn close_modal(&mut self) {
        self.modal = None;
        if !matches!(self.nav, ActiveNav::Settings | ActiveNav::Genres | ActiveNav::Queue | ActiveNav::History | ActiveNav::Albums | ActiveNav::Tracks | ActiveNav::Favorites | ActiveNav::Playlist(_)) {
            self.nav = ActiveNav::Home;
        }
    }

    pub(crate) fn reset_overlays(&mut self) {
        self.modal = None;
        self.album_filter_active = false;
        self.favorites_view.filter_active = false;
        self.history_view.close_menus();
        self.history_view.filter_active = false;
        self.playlist_view.reset_transient();
        self.compact_sidebar_open = false;
        self.queue_ui.close_menus();
        self.tracks_view.close_popovers();
        self.tracks_view.active_search = None;
        self.flush_ai_config();
        self.ai_ui.active_field = None;
        self.close_avatar_menu();
        self.close_output_picker();
    }

    pub fn go_home(&mut self) { self.reset_overlays(); self.selected_genre = None; self.selected_album = None; self.genre_bio_expanded = false; self.nav = ActiveNav::Home; }
    pub fn open_genres(&mut self) { self.reset_overlays(); self.selected_genre = None; self.genre_bio_expanded = false; self.nav = ActiveNav::Genres; }
    pub fn open_queue(&mut self) { self.reset_overlays(); self.nav = ActiveNav::Queue; }
    pub fn open_history(&mut self) { self.reset_overlays(); self.nav = ActiveNav::History; }
    pub fn open_albums(&mut self) { self.reset_overlays(); self.selected_album = None; self.nav = ActiveNav::Albums; }
    pub fn open_tracks(&mut self) { self.reset_overlays(); self.nav = ActiveNav::Tracks; }
    pub fn open_favorites(&mut self) { self.reset_overlays(); self.nav = ActiveNav::Favorites; }
    pub fn open_settings(&mut self) { self.reset_overlays(); self.nav = ActiveNav::Settings; }
    pub fn open_remote_pair(&mut self) {
        self.close_avatar_menu();
        self.close_output_picker();
        if let Some(port) = self.remote_bridge.ensure_server(Arc::clone(&self.remote_auth)) {
            self.remote_port = port;
        }
        self.modal = Some(ModalKind::RemotePair);
    }
    pub fn close_avatar_menu(&mut self) { self.avatar_menu_open = false; self.avatar_submenu = None; }
    pub fn close_output_picker(&mut self) { self.output_picker.set_open(false, None); }

    pub fn notify_toast(&mut self, msg: impl Into<String>) { self.toasts.push(ToastKind::Blank, msg); }
    pub fn toast_success(&mut self, msg: impl Into<String>) { self.toasts.push(ToastKind::Success, msg); }
    pub fn toast_error(&mut self, msg: impl Into<String>) { self.toasts.push(ToastKind::Error, msg); }
    pub fn toast_loading(&mut self, msg: impl Into<String>) -> u64 { self.toasts.push(ToastKind::Loading, msg) }
    pub fn resolve_toast(&mut self, id: u64, kind: ToastKind, msg: impl Into<String>) { self.toasts.resolve(id, kind, msg); }

    pub fn persist(&mut self) {
        self.persist_dirty = false;
        self.last_persist = Instant::now();
        if self.store.save_session(&self.session).is_err() {
            self.toast_error("Could not save session to disk");
        }
    }

    pub fn mark_persist_dirty(&mut self) {
        self.persist_dirty = true;
    }

    pub fn flush_persist_if_due(&mut self, now: Instant, force: bool) {
        if self.persist_dirty && (force || now.duration_since(self.last_persist) >= Duration::from_millis(500)) {
            self.persist();
        }
    }

    pub fn is_dop_locked(&self) -> bool {
        self.current_track().is_some_and(|t| t.is_dsd)
            && matches!(self.session.volume_mode, VolumeMode::Fixed | VolumeMode::DeviceHardware)
    }

    pub fn is_playing(&self) -> bool {
        if self.remote_bridge.is_remote_client() { self.remote_bridge.remote_playing } else { self.audio.is_playing() }
    }

    pub fn track_by_id(&self, id: &str) -> Option<&Track> { self.track_index.get(id).and_then(|&idx| self.tracks.get(idx)) }
    pub fn current_track(&self) -> Option<&Track> { self.session.queue.get(self.session.slot).and_then(|id| self.track_by_id(id)) }

    pub fn sync_audio_dsp(&mut self) {
        self.audio.sync_dsp(self.session.dsp.clone(), self.session.volume_mode, self.session.volume, self.session.muted);
    }
}
