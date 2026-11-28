use crate::album_logic::AlbumSort;
use crate::artists::ArtistsViewState;
use crate::composers::ComposersViewState;
use crate::compositions::CompositionsViewState;
use crate::core_facade::CoreAudioFacade;
use crate::core_sync::EngineUiState;
use crate::favorites::FavoritesViewState;
use crate::history::HistoryViewState;
use crate::i18n::{t, tf};
use crate::library_logic::GenreSort;
use crate::listen_later::ListenLaterViewState;
use crate::menubar::MenuBarMarquee;
use crate::mini_player::MiniPlayerState;
use crate::output_picker::OutputPickerState;
use crate::playlist::PlaylistViewState;
use crate::queue::QueueUiState;
use crate::radio::{LiveRadioPlayer, RadioViewState};
use crate::remote_bridge::{RemoteBridge, RemoteConnectSession};
use crate::responsive::LayoutMetrics;
use crate::search::SearchViewState;
use crate::settings::ai_state::AiEngineUiState;
use crate::toast::{ToastKind, ToastQueue};
use crate::tracks::TracksViewState;
use crate::user_tags::UserTagsViewState;
use gpui::{Bounds, Context, FocusHandle, Pixels, Timer};
use orbis_control::OrbisCore;
use orbis_db::{ClassicalGraphIndex, OrbisDb, OrbisStore, PersistedSession};
use orbis_remote::PairingManager;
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
    About,
    AlbumDetail(String),
    TrackOptions(String),
    TrackMetadata(String),
    TagEditor(String),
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
    pub classical_graph: ClassicalGraphIndex,
    pub tracks_rev: u64,
    pub liked_rev: u64,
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
    pub artists_view: ArtistsViewState,
    pub modal: Option<ModalKind>,
    pub karaoke_open: bool,
    pub avatar_menu_open: bool,
    pub avatar_submenu: Option<AvatarSubmenu>,
    pub output_picker: OutputPickerState,
    pub vol_ui: crate::volume_morph::VolumeMorph,
    pub rating_hover: Option<(String, u8)>,
    pub mini_player: MiniPlayerState,
    pub queue_ui: QueueUiState,
    pub tracks_view: TracksViewState,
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
    pub input_text: String,
    pub lens_filter: String,
    pub active_deck_id: String,
    pub exclusive_mode: bool,
    pub resync_delay_ms: u16,
    pub remote_auth: Arc<PairingManager>,
    pub remote_port: u16, pub remote_bridge: RemoteBridge, pub shelf_offset: usize, pub toasts: ToastQueue,
    pub menubar: MenuBarMarquee, pub wave_bounds: Option<Bounds<Pixels>>, pub vol_bounds: Option<Bounds<Pixels>>,
    pub wave_dragging: bool, pub sidebar_width: f32, pub resizing_sidebar: bool, pub compact_sidebar_open: bool,
    pub layout: LayoutMetrics, pub(crate) applied_blur: bool, pub importing: bool,
    pub(crate) tick_counter: u8, pub(crate) persist_dirty: bool, pub(crate) last_persist: Instant,
}

impl OrbisApp {
    pub fn new(cx: &mut Context<Self>) -> Self { Self::new_with_remote(cx, None) }

    pub fn new_with_remote(cx: &mut Context<Self>, remote_session: Option<RemoteConnectSession>) -> Self {
        let mut toasts = ToastQueue::new();
        let mut db_fallback = false;
        let store = match OrbisStore::open_default() {
            Ok(s) => s,
            Err(_) => {
                db_fallback = true;
                let fallback = std::env::temp_dir().join(format!("orbis-fallback-{}.sqlite", std::process::id()));
                OrbisStore::open(&fallback, OrbisStore::app_support_dir()).expect("sqlite fallback must open")
            }
        };
        let (tracks, mixes) = store.load_catalog();
        let track_index: HashMap<String, usize> = tracks.iter().enumerate().map(|(i, t)| (t.id.clone(), i)).collect();
        let ids: Vec<String> = tracks.iter().map(|t| t.id.clone()).collect();
        let session = store.load_session(&ids);
        if db_fallback {
            toasts.push(ToastKind::Error, t(session.locale, "toast.db_fallback"));
        }
        let history_view = HistoryViewState::from_existing(&session.play_history);
        crate::theme::sync_native_appearance(session.color_mode);

        let app_dir = OrbisStore::app_support_dir();
        let is_remote = remote_session.is_some();
        let remote_bridge = match remote_session {
            Some(sess) => {
                toasts.push(ToastKind::Blank, tf(session.locale, "toast.remote_connected", &[("endpoint", &sess.endpoint)]));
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
            let _ = this.update(cx, |app, cx| app.spawn_startup_tasks(cx));
        })
        .detach();

        let engine_ui = EngineUiState::init(&store);
        let classical_graph = store.load_classical_graph();
        let user_tags_view = UserTagsViewState { tags: store.load_user_tags(), ..Default::default() };
        Self {
            focus_handle: cx.focus_handle(),
            store, audio, tracks, track_index, classical_graph, tracks_rev: 0, liked_rev: 0, mixes, session,
            nav: ActiveNav::Home, settings_tab: SettingsTab::General,
            genre_sort: GenreSort::ByAlbums, genre_only_library: false, selected_genre: None, genre_bio_expanded: false,
            album_sort: AlbumSort::ByArtist, album_fav_only: false, album_filter: String::new(), album_filter_active: false, selected_album: None,
            artists_view: ArtistsViewState::default(),
            modal: None, karaoke_open: false, avatar_menu_open: false, avatar_submenu: None,
            output_picker: OutputPickerState::default(), vol_ui: Default::default(), rating_hover: None, mini_player: MiniPlayerState::default(),
            queue_ui: QueueUiState::default(), tracks_view: TracksViewState::default(),
            hovered_track_row: None,
            favorites_view: FavoritesViewState::default(), history_view,
            listen_later_view: ListenLaterViewState::default(),
            composers_view: ComposersViewState::default(),
            compositions_view: CompositionsViewState::default(),
            radio_view: RadioViewState::default(), radio_player: LiveRadioPlayer::default(),
            user_tags_view, search_view: SearchViewState::default(),
            playlist_view: PlaylistViewState::default(), ai_ui: AiEngineUiState::default(),
            engine_ui,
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
}
