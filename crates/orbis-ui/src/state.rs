use gpui::{Bounds, Context, FocusHandle, Pixels, Timer};
use orbis_audio::AudioEngine;
use orbis_db::{OrbisStore, PersistedSession};
use orbis_types::{Mix, Track};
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
    DeckStudio,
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
    pub modal: Option<ModalKind>,
    pub avatar_menu_open: bool,
    pub input_text: String,
    pub shelf_offset: usize,
    pub toast: Option<(String, Instant)>,
    pub wave_bounds: Option<Bounds<Pixels>>,
    pub vol_bounds: Option<Bounds<Pixels>>,
    pub sidebar_width: f32,
    pub resizing_sidebar: bool,
}

impl OrbisApp {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let store = OrbisStore::open_default().unwrap_or_else(|_| {
            let fallback = std::env::temp_dir().join("orbis-fallback.sqlite");
            OrbisStore::open(&fallback, OrbisStore::app_support_dir())
                .expect("sqlite fallback must open")
        });
        let (tracks, mixes) = store.load_catalog();
        let ids: Vec<String> = tracks.iter().map(|t| t.id.clone()).collect();
        let session = store.load_session(&ids);
        crate::theme::sync_native_appearance(session.color_mode);
        let eff_vol = if session.muted { 0.0 } else { f64::from(session.volume) / 100.0 };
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
            modal: None,
            avatar_menu_open: false,
            input_text: String::new(),
            shelf_offset: 0,
            toast: None,
            wave_bounds: None,
            vol_bounds: None,
            sidebar_width: SIDEBAR_MIN_WIDTH,
            resizing_sidebar: false,
        }
    }

    fn on_tick(&mut self, cx: &mut Context<Self>) {
        let mut dirty = false;
        if self.audio.is_playing() {
            self.session.elapsed = self.audio.elapsed();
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

    pub fn notify_toast(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), Instant::now()));
    }

    pub fn persist(&self) {
        let _ = self.store.save_session(&self.session);
    }

    pub fn track_by_id(&self, id: &str) -> Option<&Track> {
        self.tracks.iter().find(|t| t.id == id)
    }

    pub fn current_track(&self) -> Option<&Track> {
        let id = self.session.queue.get(self.session.slot)?;
        self.track_by_id(id)
    }

    pub fn sync_audio_dsp(&self) {
        let vol = if self.session.muted { 0.0 } else { f64::from(self.session.volume) / 100.0 };
        self.audio.update_dsp(self.session.dsp.clone(), vol);
    }
}
