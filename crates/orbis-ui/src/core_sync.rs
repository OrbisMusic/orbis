use crate::i18n::tf;
use crate::metadata_actions::MetadataUiState;
use crate::slot_view::region;
use crate::state::{ActiveNav, OrbisApp};
use crate::tag_editor_modal::TagEditorState;
use crate::theme_metrics::ThemeMetrics;
use gpui::{Bounds, Context, Pixels};
use orbis_db::OrbisStore;
use orbis_deck::{DeckBundle, DeckHotWatcher, DeckStore, export_orbis_deck_dts, register_deck_font};
use orbis_mcp::updater::UpdateStatus;
use orbis_types::{AlbumEdition, LensCriteria, LensResult, OrbisCommand, OrbisResponse, SearchHit};
use std::path::Path;
use std::sync::{Arc, atomic::AtomicBool};
use std::time::{Duration, Instant};

pub struct EngineUiState {
    pub lens_criteria: LensCriteria,
    pub lens_result: Option<LensResult>,
    pub search_hits: Vec<SearchHit>,
    /// Bumped per Cmd+K edit; a debounced search runs only if no newer edit came in.
    pub search_gen: u64,
    pub editions_cache: Vec<AlbumEdition>,
    pub ai_reply: Option<String>,
    pub ai_stream_backend: Option<String>,
    pub ai_stream_raw: String,
    pub ai_actions_pending: bool,
    pub ai_history: Vec<(String, String)>,
    pub ai_busy: bool,
    pub ai_started_at: Option<Instant>,
    pub anim_epoch: Instant,
    pub voice_listening: bool,
    pub voice_busy: bool,
    pub voice_session_id: u64,
    pub voice_stop: Option<Arc<AtomicBool>>,
    pub tag_editor: Option<TagEditorState>,
    pub meta: MetadataUiState,
    pub peq_dragging_band: Option<usize>,
    pub peq_selected_band: usize,
    pub peq_bounds: Option<Bounds<Pixels>>,
    /// Active HeadSpace drag: parameter and whether it started on the speaker stage.
    pub hs_drag: Option<(crate::settings::headspace::HsParam, bool)>,
    pub hs_bands_open: bool,
    /// Installed AU effects (scanned on first view), live slot status, and the add-plugin picker.
    pub au_plugins: Option<Vec<orbis_types::AuPluginInfo>>,
    pub au_status: Vec<orbis_types::AuSlotStatus>,
    pub au_picker_open: bool,
    pub deck_store: Option<DeckStore>,
    pub deck_bundle: DeckBundle,
    pub deck_watcher: Option<DeckHotWatcher>,
    pub hp_form_filter: Option<orbis_dsp::HeadphoneForm>,
    pub update_status: UpdateStatus,
    pub ipc_cache: std::cell::RefCell<crate::lens_bookmarks::UiIpcCache>,
    pub theme_metrics: ThemeMetrics,
}

impl EngineUiState {
    pub fn init(store: &OrbisStore, decks_dir: &Path) -> Self {
        let deck_store = DeckStore::open(decks_dir).ok();
        let _ = export_orbis_deck_dts(decks_dir);
        let deck_bundle = deck_store.as_ref().map(|s| s.load("studio-reference")).unwrap_or_else(|| DeckBundle {
            layout: orbis_deck::studio_reference_layout(),
            theme: orbis_deck::DeckTheme::default(),
            widget_js: None,
        });
        // Tests: a file event from the watcher thread would repaint at a random point of a render count.
        let deck_watcher = if cfg!(test) { None } else { DeckHotWatcher::start(decks_dir).ok() };
        Self {
            lens_criteria: LensCriteria { exclude_hidden: true, online_only: true, limit: 50, ..Default::default() },
            lens_result: None,
            search_hits: Vec::new(),
            search_gen: 0,
            editions_cache: Vec::new(),
            ai_reply: None,
            ai_stream_backend: None,
            ai_stream_raw: String::new(),
            ai_actions_pending: false,
            ai_history: Vec::new(),
            ai_busy: false,
            ai_started_at: None,
            anim_epoch: Instant::now(),
            voice_listening: false,
            voice_busy: false,
            voice_session_id: 0,
            voice_stop: None,
            tag_editor: None,
            meta: MetadataUiState::load_from_store(store),
            peq_dragging_band: None,
            peq_selected_band: 0,
            peq_bounds: None,
            hs_drag: None,
            hs_bands_open: false,
            au_plugins: None,
            au_status: Vec::new(),
            au_picker_open: false,
            deck_store,
            deck_bundle,
            deck_watcher,
            hp_form_filter: None,
            update_status: UpdateStatus::Idle,
            ipc_cache: std::cell::RefCell::new(crate::lens_bookmarks::UiIpcCache::default()),
            theme_metrics: ThemeMetrics::default(),
        }
    }
}

impl OrbisApp {
    /// Host bookkeeping on every wake; returns the next timer deadline (`None` = sleep until event).
    pub(crate) fn on_tick(&mut self, cx: &mut Context<'_, Self>) -> Option<Duration> {
        let mut dirty = self.apply_media_remote();
        dirty |= self.poll_sleep_timer(cx);
        if self.desktop_widgets.displays_changed(cx) {
            self.sync_desktop_widgets(cx);
        }
        if let Some(port_opt) = self.remote_bridge.poll_server_ready() {
            if let Some(port) = port_opt {
                self.remote_port = port;
            }
            dirty = true;
        }
        let batch = self.remote_bridge.drain_events();
        if let Some(m) = batch.meter {
            self.audio.last_meter = m;
            if self.mini_player.active {
                dirty = true;
            }
        }
        if let Some(l) = batch.ledger {
            self.audio.last_ledger = Some(l);
            dirty = true;
        }
        if let Some(snap) = batch.snapshot {
            self.audio.apply_snapshot(&snap);
            if !snap.preview_active && matches!(self.search_view.preview, crate::search::PreviewStatus::Playing { .. }) {
                self.search_view.preview = crate::search::PreviewStatus::Idle;
            }
            self.exclusive_mode = snap.target.exclusive_hog;
            self.resync_delay_ms = snap.target.resync_delay_ms;
            self.session.elapsed = snap.elapsed;
            self.session.volume = snap.volume;
            self.session.volume_mode = snap.volume_mode;
            self.session.muted = snap.muted;
            self.sync_radio_volume();
            // The core owns the queue; every snapshot carries what the UI shows of it.
            self.queue.apply(&snap);
            self.session.dsp = snap.dsp;
            if !snap.active_deck.is_empty() && snap.active_deck != self.active_deck_id {
                self.load_deck_bundle(&snap.active_deck);
            }
            dirty = true;
        }
        if let Some(deck_id) = batch.deck_changed {
            self.load_deck_bundle(&deck_id);
            dirty = true;
        }
        if let Some(msg) = batch.load_failed {
            self.toast_error(msg);
            dirty = true;
        }
        if batch.track_ended && !self.remote_bridge.is_remote_client() {
            self.move_track(1, true);
            dirty = true;
        }
        if batch.preview_ended {
            self.search_view.preview = crate::search::PreviewStatus::Idle;
            self.audio.preview_active = false;
            dirty = true;
        }
        for msg in batch.toasts {
            self.notify_toast(msg);
            dirty = true;
        }
        for (name, error) in batch.read_failed {
            self.toast_error(tf(self.session.locale, "toast.read_failed", &[("name", &name), ("error", &error)]));
            dirty = true;
        }
        // Only a listing that was drawn asks for a repaint, and once per change: its page then reopens it.
        if batch.library_updated && self.pages.invalidate() {
            self.repaint(region::STAGE, cx);
        }
        if self.audio.is_playing() {
            let (old, new) = (self.session.elapsed, self.audio.elapsed());
            self.session.elapsed = new;
            let dur = self.current_track().map_or(0.0, |t| t.duration);
            let mut regions = 0;
            // Whole seconds repaint the clocks: player, inline slots, and only the pages that show progress
            // (Home deck widgets, queue, history). A full notify here rebuilt every page once a second.
            if old.floor() != new.floor() {
                regions |= region::PLAYER | region::ROOT;
                if matches!(self.nav, ActiveNav::Home | ActiveNav::Queue | ActiveNav::History) {
                    regions |= region::STAGE;
                }
            }
            if elapsed_moved(old, new, dur) {
                regions |= region::PLAYER;
            }
            if self.karaoke_open || self.spectro_drawer.open {
                regions |= region::ROOT;
            }
            if self.session.slots.logo_pulse && self.layout.sidebar_shown() {
                regions |= region::SIDEBAR;
            }
            if !dirty {
                self.repaint(regions, cx);
            }
        }
        if let Some(cur_id) = self.current_track().map(|t| t.id.clone())
            && !self.engine_ui.meta.local_lyrics.contains_key(&cur_id)
        {
            self.probe_local_lyrics_async(cur_id, cx);
        }
        dirty |= self.refresh_current_waveform();
        // A table / list built on a worker landed: draw it.
        dirty |= crate::bg_cache::take_landed();
        self.fetch_queue_window();
        dirty |= self.queue.take_landed();
        dirty |= self.viz_poll();
        dirty |= self.spectro.poll(self.spectro_drawer.track_id.as_deref());
        if let Some(ref watcher) = self.engine_ui.deck_watcher
            && !watcher.drain_changes().is_empty()
        {
            let cur = self.active_deck_id.clone();
            self.load_deck_bundle(&cur);
            self.notify_toast(tf(self.session.locale, "toast.deck_reloaded", &[("name", &cur)]));
            dirty = true;
        }
        if self.poll_live_radio_health() {
            dirty = true;
        }
        let now = Instant::now();
        dirty |= self.poll_home_changes(now);
        self.flush_persist_if_due(now, false);
        if self.toasts.tick(now) || self.mini_player.tick_hud(now) || self.pump_shell(cx) {
            dirty = true;
        }
        // The menu bar item and dock icon are AppKit; headless tests (`render_tests`) leave them alone.
        if !cfg!(test) {
            self.sync_menubar();
        }
        if dirty {
            cx.notify();
        }
        self.next_tick_delay()
    }

    /// Fetches the queue window a render asked for (history rows); remote hosts answer off the UI thread.
    fn fetch_queue_window(&mut self) {
        use crate::queue::view::store_window;
        for (start, limit) in self.queue.take_wanted() {
            let sink = self.queue.window_sink();
            let cmd = OrbisCommand::QueueWindow { start, limit };
            if self.remote_bridge.is_remote_client() {
                self.remote_bridge.request(cmd, move |r| {
                    if let OrbisResponse::QueueWindow { start, ids } = r {
                        store_window(&sink, start, ids)
                    }
                });
            } else {
                self.audio.request(cmd, move |_, r, _| {
                    if let OrbisResponse::QueueWindow { start, ids } = r {
                        store_window(&sink, start, ids);
                    }
                });
            }
        }
    }

    /// Reads the playing track's waveform when the track changes, then re-checks every 5s until the background
    /// analysis replaces the scanner's placeholder with the analysed 256-band wave.
    fn refresh_current_waveform(&mut self) -> bool {
        let Some(cur) = self.current_track() else { return false };
        let id = cur.id.clone();
        let analysed = |w: &[u8]| w.len() == 256;
        if analysed(&cur.wave) || self.current_wave.as_ref().is_some_and(|(wid, w)| *wid == id && analysed(w)) {
            return false;
        }
        if self.wave_probe.as_ref().is_some_and(|(pid, at)| *pid == id && at.elapsed() < Duration::from_secs(5)) {
            return false;
        }
        self.wave_probe = Some((id.clone(), Instant::now()));
        let Some((wave, _)) = self.store.waveform(&id) else { return false };
        if self.current_wave.as_ref().is_some_and(|(wid, w)| *wid == id && *w == wave) {
            return false;
        }
        self.current_wave = Some((id, wave));
        true
    }

    pub fn load_deck_bundle(&mut self, deck_id: &str) {
        self.active_deck_id = deck_id.to_string();
        if let Some(ref store) = self.engine_ui.deck_store {
            if let Some(ref w) = self.engine_ui.deck_watcher {
                w.set_active_dir(store.deck_dir(deck_id).as_deref());
            }
            let bundle = store.load(deck_id);
            if let Some(ref font_path) = bundle.theme.custom_font_path
                && let Some(deck_dir) = store.deck_dir(deck_id)
            {
                let _ = register_deck_font(&deck_dir, font_path);
            }
            self.engine_ui.deck_bundle = bundle;
        }
    }

    pub fn switch_deck(&mut self, deck_id: &str) {
        self.load_deck_bundle(deck_id);
        let cmd = OrbisCommand::SwitchDeck { deck_id: deck_id.to_string() };
        if self.remote_bridge.is_remote_client() {
            self.remote_bridge.send_async(cmd);
        } else {
            self.audio.dispatch(cmd);
        }
        self.toast_success(tf(self.session.locale, "toast.deck_switched", &[("name", deck_id)]));
    }

    pub fn refresh_lens(&mut self) {
        let criteria = self.engine_ui.lens_criteria.clone();
        self.audio.request(OrbisCommand::QueryLens { criteria }, |app, r, _| {
            if let OrbisResponse::Lens(res) = r {
                app.engine_ui.lens_result = Some(res);
            }
        });
    }

    /// Cmd+K queries the engine after `SEARCH_DEBOUNCE_MS` of quiet typing; clearing the box is immediate.
    pub fn schedule_search(&mut self, cx: &mut Context<'_, Self>) {
        self.engine_ui.search_gen = self.engine_ui.search_gen.wrapping_add(1);
        let q = self.input_text.trim();
        if q.is_empty() || q.starts_with('/') {
            self.refresh_search();
            return;
        }
        let search_gen = self.engine_ui.search_gen;
        cx.spawn(async move |this, cx| {
            gpui::Timer::after(Duration::from_millis(crate::search::SEARCH_DEBOUNCE_MS)).await;
            let _ = this.update(cx, |app, cx| {
                if app.engine_ui.search_gen == search_gen && matches!(app.modal, Some(crate::state::ModalKind::Search)) {
                    app.refresh_search();
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub fn refresh_search(&mut self) {
        let q = self.input_text.trim().to_string();
        if q.is_empty() || q.starts_with('/') {
            self.engine_ui.search_hits.clear();
            return;
        }
        self.audio.request(OrbisCommand::Search { query: q, limit: 12 }, |app, r, _| {
            if let OrbisResponse::Search(hits) = r {
                app.engine_ui.search_hits = hits;
            }
        });
    }

    pub fn refresh_editions(&mut self, cluster_key: Option<String>) {
        self.audio.request(OrbisCommand::ListEditions { cluster_key }, |app, r, _| {
            if let OrbisResponse::Editions(eds) = r {
                app.engine_ui.editions_cache = eds;
            }
        });
    }
}

/// True when the clock's second or the seek-bar head (one of up to `MAX_WAVE_COLS` bars) moved.
fn elapsed_moved(old: f64, new: f64, duration: f64) -> bool {
    let step = (duration / crate::wave_canvas::MAX_WAVE_COLS as f64).clamp(0.05, 1.0);
    (old / step).floor() != (new / step).floor()
}

#[cfg(test)]
mod elapsed_moved_tests {
    use super::elapsed_moved;

    #[test]
    fn repaints_only_on_visible_steps() {
        assert!(!elapsed_moved(10.1, 10.9, 600.0)); // long track: same second, same bar
        assert!(elapsed_moved(10.9, 11.0, 600.0)); // clock ticks
        assert!(elapsed_moved(1.0, 1.12, 26.0)); // short track: head crosses a 0.1s bar
        assert!(elapsed_moved(5.0, 2.0, 0.0)); // seek back, unknown duration
    }
}
