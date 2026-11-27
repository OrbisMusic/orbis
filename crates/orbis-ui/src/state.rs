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
    Mixes,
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
    Mixes,
    Albums,
    Tracks,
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
    pub modal: Option<ModalKind>,
    pub avatar_menu_open: bool,
    pub avatar_submenu: Option<AvatarSubmenu>,
    pub input_text: String,
    pub lens_filter: String,
    pub active_deck_id: String,
    pub exclusive_mode: bool,
    pub resync_delay_ms: u16,
    pub remote_auth: Arc<PairingManager>,
    pub remote_port: u16,
    pub remote_endpoint: Option<String>,
    pub shelf_offset: usize,
    pub toast: Option<(String, Instant)>,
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
        let mut startup_toast: Option<(String, Instant)> = remote_endpoint
            .as_ref()
            .map(|host| (format!("Remote GPUI Mode -> {host}"), Instant::now()));
        let store = match OrbisStore::open_default() {
            Ok(s) => s,
            Err(_) => {
                startup_toast = Some((
                    "Database unavailable — running temporary session".into(),
                    Instant::now(),
                ));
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
            modal: None,
            avatar_menu_open: false,
            avatar_submenu: None,
            input_text: String::new(),
            lens_filter: String::new(),
            active_deck_id: "studio-reference".into(),
            exclusive_mode: false,
            resync_delay_ms: 50,
            remote_auth: Arc::new(PairingManager::new(None)),
            remote_port: 47_675,
            remote_endpoint,
            shelf_offset: 0,
            toast: startup_toast,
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
            self.notify_toast("Could not decode or open audio file");
            dirty = true;
        }
        if self.audio.take_ended() {
            self.move_track(1, true);
            dirty = true;
        }
        if let Some((_, ts)) = &self.toast
            && ts.elapsed() > Duration::from_millis(2400)
        {
            self.toast = None;
            dirty = true;
        }
        if dirty {
            cx.notify();
        }
    }

    pub fn start_orbit_radio_from(&mut self, seed_id: &str) {
        let seed_genre = self.track_by_id(seed_id).map(|t| t.genre.clone()).unwrap_or_default();
        let mut picks: Vec<String> = self
            .tracks
            .iter()
            .filter(|t| t.id != seed_id && (seed_genre.is_empty() || t.genre.eq_ignore_ascii_case(&seed_genre)))
            .map(|t| t.id.clone())
            .collect();
        if picks.is_empty() {
            picks = self.tracks.iter().filter(|t| t.id != seed_id).map(|t| t.id.clone()).collect();
        }
        if picks.is_empty() {
            self.notify_toast("Orbit Radio needs more tracks in library");
            return;
        }
        if self.audio.is_playing() {
            let mut at = (self.session.slot + 1).min(self.session.queue.len());
            for id in picks.into_iter().take(12) {
                self.session.queue.insert(at, id);
                at += 1;
            }
            self.persist();
            self.notify_toast("Orbit Radio queued next (active playback protected)");
        } else {
            self.start_queue(picks, 0, "Orbit Radio", None);
            self.notify_toast("Started Orbit Radio");
        }
    }

    pub fn close_modal(&mut self) {
        self.modal = None;
        if self.nav != ActiveNav::Settings { self.nav = ActiveNav::Home; }
    }

    pub fn go_home(&mut self) { self.modal = None; self.close_avatar_menu(); self.nav = ActiveNav::Home; }
    pub fn open_settings(&mut self) { self.modal = None; self.close_avatar_menu(); self.nav = ActiveNav::Settings; }
    pub fn close_avatar_menu(&mut self) { self.avatar_menu_open = false; self.avatar_submenu = None; }
    pub fn notify_toast(&mut self, msg: impl Into<String>) { self.toast = Some((msg.into(), Instant::now())); }

    pub fn persist(&mut self) {
        if self.store.save_session(&self.session).is_err() {
            self.notify_toast("Could not save session to disk");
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
    if muted {
        0.0
    } else if matches!(mode, VolumeMode::Fixed | VolumeMode::DeviceHardware) {
        1.0
    } else {
        f64::from(volume.min(100)) / 100.0
    }
}
