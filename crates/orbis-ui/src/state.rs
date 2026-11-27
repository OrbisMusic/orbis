use crate::album_logic::AlbumSort;
use crate::i18n::{t, tf};
use crate::library_logic::GenreSort;
use crate::menubar::MenuBarMarquee;
use crate::output_picker::OutputPickerState;
use crate::queue::QueueUiState;
use crate::toast::{ToastKind, ToastQueue};
use crate::tracks::TracksViewState;
use gpui::{Bounds, Context, FocusHandle, Pixels, Timer};
use orbis_audio::AudioEngine;
use orbis_db::{OrbisStore, PersistedSession};
use orbis_remote::PairingManager;
use orbis_types::{Mix, Track, VolumeMode};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const SIDEBAR_MIN_WIDTH: f32 = 232.0;
pub const SIDEBAR_MAX_WIDTH: f32 = 360.0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActiveNav {
    Home,
    Genres,
    Queue,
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
    Library,
    About,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AvatarSubmenu {
    Theme,
    UiSurface,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModalKind {
    Search,
    Albums,
    Queue,
    Favorites,
    AlbumDetail(String),
    TrackOptions(String),
    PlaylistDetail(String),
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
    pub audio: AudioEngine,
    pub tracks: Vec<Track>,
    pub mixes: Vec<Mix>,
    pub session: PersistedSession,
    pub nav: ActiveNav,
    pub settings_tab: SettingsTab,
    pub genre_sort: GenreSort,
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
    pub queue_ui: QueueUiState,
    pub tracks_view: TracksViewState,
    pub input_text: String,
    pub lens_filter: String,
    pub active_deck_id: String,
    pub exclusive_mode: bool,
    pub resync_delay_ms: u16,
    pub remote_auth: Arc<PairingManager>,
    pub remote_port: u16,
    pub remote_endpoint: Option<String>,
    pub shelf_offset: usize,
    pub toasts: ToastQueue,
    pub menubar: MenuBarMarquee,
    pub wave_bounds: Option<Bounds<Pixels>>,
    pub vol_bounds: Option<Bounds<Pixels>>,
    pub sidebar_width: f32,
    pub resizing_sidebar: bool,
    pub(crate) applied_blur: bool,
    pub importing: bool,
    tick_counter: u8,
}

impl OrbisApp {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self::new_with_remote(cx, None)
    }

    pub fn new_with_remote(cx: &mut Context<Self>, remote_endpoint: Option<String>) -> Self {
        let mut toasts = ToastQueue::new();
        if let Some(host) = remote_endpoint.as_ref() {
            toasts.push(ToastKind::Blank, format!("Remote GPUI Mode -> {host}"));
        }
        let store = match OrbisStore::open_default() {
            Ok(s) => s,
            Err(_) => {
                toasts.push(ToastKind::Error, "Database unavailable — running temporary session");
                let fallback = std::env::temp_dir()
                    .join(format!("orbis-fallback-{}.sqlite", std::process::id()));
                OrbisStore::open(&fallback, OrbisStore::app_support_dir())
                    .expect("sqlite fallback must open")
            }
        };
        let (tracks, mixes) = store.load_catalog();
        let ids: Vec<String> = tracks.iter().map(|t| t.id.clone()).collect();
        let session = store.load_session(&ids);
        crate::theme::sync_native_appearance(session.color_mode);
        let eff_vol = linear_volume_for(session.muted, session.volume_mode, session.volume);
        let audio = AudioEngine::start(&session.dsp, eff_vol);

        if let Some(cur_id) = session.queue.get(session.slot)
            && let Some(cur) = tracks.iter().find(|t| &t.id == cur_id)
        {
            audio.load(cur.audio_path.clone(), session.elapsed, false);
        }

        cx.spawn(async move |this, cx| {
            loop {
                Timer::after(Duration::from_millis(33)).await;
                if this.update(cx, |app, cx| app.on_tick(cx)).is_err() {
                    break;
                }
            }
        })
        .detach();

        Self {
            focus_handle: cx.focus_handle(),
            store,
            audio,
            tracks,
            mixes,
            session,
            nav: ActiveNav::Home,
            settings_tab: SettingsTab::General,
            genre_sort: GenreSort::ByAlbums,
            selected_genre: None,
            genre_bio_expanded: false,
            album_sort: AlbumSort::ByArtist,
            album_fav_only: false,
            album_filter: String::new(),
            album_filter_active: false,
            selected_album: None,
            modal: None,
            avatar_menu_open: false,
            avatar_submenu: None,
            output_picker: OutputPickerState::default(),
            queue_ui: QueueUiState::default(),
            tracks_view: TracksViewState::default(),
            input_text: String::new(),
            lens_filter: String::new(),
            active_deck_id: "studio-reference".into(),
            exclusive_mode: false,
            resync_delay_ms: 50,
            remote_auth: Arc::new(PairingManager::new(None)),
            remote_port: 47_675,
            remote_endpoint,
            shelf_offset: 0,
            toasts,
            menubar: MenuBarMarquee::new(),
            wave_bounds: None,
            vol_bounds: None,
            sidebar_width: SIDEBAR_MIN_WIDTH,
            resizing_sidebar: false,
            applied_blur: true,
            importing: false,
            tick_counter: 0,
        }
    }

    fn on_tick(&mut self, cx: &mut Context<Self>) {
        let mut dirty = false;
        self.tick_counter = self.tick_counter.wrapping_add(1);
        if self.audio.is_playing() {
            self.session.elapsed = self.audio.elapsed();
            if self.session.slots.show_vu_strip || self.tick_counter.is_multiple_of(5) {
                dirty = true;
            }
        }
        if self.audio.take_load_failed() {
            self.toast_error("Could not decode or open audio file");
            dirty = true;
        }
        if self.audio.take_ended() {
            self.move_track(1, true);
            dirty = true;
        }
        if self.toasts.tick(Instant::now()) {
            dirty = true;
        }
        self.sync_menubar();
        if dirty { cx.notify(); }
    }

    pub fn sync_menubar(&mut self) {
        let playing = self.audio.is_playing();
        let track = self
            .session
            .queue
            .get(self.session.slot)
            .and_then(|id| self.tracks.iter().find(|t| &t.id == id))
            .map(|t| (t.title.as_str(), t.artist.as_str()));
        self.menubar.sync(self.session.slots.show_menubar_marquee, playing, track, Instant::now());
    }

    pub fn close_modal(&mut self) {
        self.modal = None;
        if !matches!(self.nav, ActiveNav::Settings | ActiveNav::Genres | ActiveNav::Queue | ActiveNav::Albums | ActiveNav::Tracks) {
            self.nav = ActiveNav::Home;
        }
    }

    pub fn go_home(&mut self) { self.modal = None; self.selected_genre = None; self.selected_album = None; self.genre_bio_expanded = false; self.album_filter_active = false; self.queue_ui.close_menus(); self.tracks_view.close_popovers(); self.tracks_view.active_search = None; self.close_avatar_menu(); self.close_output_picker(); self.nav = ActiveNav::Home; }
    pub fn open_genres(&mut self) { self.modal = None; self.selected_genre = None; self.genre_bio_expanded = false; self.album_filter_active = false; self.queue_ui.close_menus(); self.tracks_view.close_popovers(); self.tracks_view.active_search = None; self.close_avatar_menu(); self.close_output_picker(); self.nav = ActiveNav::Genres; }
    pub fn open_queue(&mut self) { self.modal = None; self.album_filter_active = false; self.queue_ui.close_menus(); self.tracks_view.close_popovers(); self.tracks_view.active_search = None; self.close_avatar_menu(); self.close_output_picker(); self.nav = ActiveNav::Queue; }
    pub fn open_albums(&mut self) { self.modal = None; self.selected_album = None; self.album_filter_active = false; self.queue_ui.close_menus(); self.tracks_view.close_popovers(); self.tracks_view.active_search = None; self.close_avatar_menu(); self.close_output_picker(); self.nav = ActiveNav::Albums; }
    pub fn open_tracks(&mut self) { self.modal = None; self.album_filter_active = false; self.queue_ui.close_menus(); self.tracks_view.close_popovers(); self.tracks_view.active_search = None; self.close_avatar_menu(); self.close_output_picker(); self.nav = ActiveNav::Tracks; }
    pub fn open_settings(&mut self) { self.modal = None; self.album_filter_active = false; self.queue_ui.close_menus(); self.tracks_view.close_popovers(); self.tracks_view.active_search = None; self.close_avatar_menu(); self.close_output_picker(); self.nav = ActiveNav::Settings; }
    pub fn close_avatar_menu(&mut self) { self.avatar_menu_open = false; self.avatar_submenu = None; }
    pub fn close_output_picker(&mut self) { self.output_picker.set_open(false, None); }

    pub fn toggle_output_picker(&mut self) {
        let next = !self.output_picker.open;
        if next {
            self.close_avatar_menu();
            let list = self.audio.list_targets();
            self.output_picker.set_open(true, Some(list));
        } else {
            self.output_picker.set_open(false, None);
        }
    }

    pub fn select_output_device(&mut self, name: &str) {
        if self.audio.device_name.eq_ignore_ascii_case(name) {
            self.close_output_picker();
            return;
        }
        let was_playing = self.audio.is_playing();
        let prev_rate = self.audio.device_rate;
        let loc = self.session.locale;
        match self.audio.switch_output(name) {
            Ok(info) => {
                self.sync_audio_dsp();
                if info.nominal_rate != prev_rate && self.current_track().is_some() {
                    self.load_current(was_playing, self.session.elapsed);
                }
                let dev = self.audio.device_name.clone();
                self.toast_success(tf(loc, "toast.output_switched", &[("device", &dev)]));
            }
            Err(_) => self.toast_error(t(loc, "toast.output_failed")),
        }
        self.close_output_picker();
    }

    pub fn notify_toast(&mut self, msg: impl Into<String>) { self.toasts.push(ToastKind::Blank, msg); }
    pub fn toast_success(&mut self, msg: impl Into<String>) { self.toasts.push(ToastKind::Success, msg); }
    pub fn toast_error(&mut self, msg: impl Into<String>) { self.toasts.push(ToastKind::Error, msg); }
    pub fn toast_loading(&mut self, msg: impl Into<String>) -> u64 { self.toasts.push(ToastKind::Loading, msg) }
    pub fn resolve_toast(&mut self, id: u64, kind: ToastKind, msg: impl Into<String>) { self.toasts.resolve(id, kind, msg); }

    pub fn persist(&mut self) {
        if self.store.save_session(&self.session).is_err() {
            self.toast_error("Could not save session to disk");
        }
    }

    pub fn track_by_id(&self, id: &str) -> Option<&Track> { self.tracks.iter().find(|t| t.id == id) }

    pub fn current_track(&self) -> Option<&Track> {
        let id = self.session.queue.get(self.session.slot)?;
        self.track_by_id(id)
    }

    pub fn sync_audio_dsp(&self) {
        let vol = linear_volume_for(self.session.muted, self.session.volume_mode, self.session.volume);
        self.audio.update_dsp(self.session.dsp.clone(), vol);
    }
}

fn linear_volume_for(muted: bool, mode: VolumeMode, volume: u8) -> f64 {
    if muted { 0.0 } else if matches!(mode, VolumeMode::Fixed | VolumeMode::DeviceHardware) { 1.0 } else { f64::from(volume.min(100)) / 100.0 }
}
