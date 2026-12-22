use crate::i18n::tf;
use crate::metadata_actions::MetadataUiState;
use crate::region_views::{Dirty, marks};
use crate::render_counters::{LayerKind, ViewKey};
use crate::state::OrbisApp;
use crate::tag_inspector::TagInspectorState;
use crate::theme_metrics::ThemeMetrics;
use gpui::{Bounds, Context, Pixels};
use orbis_deck::{DeckBundle, DeckHotWatcher, DeckStore, NativeSlot, export_orbis_deck_dts, register_deck_font};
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
    pub ai_gen: u64,
    pub ai_stop: Option<Arc<AtomicBool>>,
    pub ai_started_at: Option<Instant>,
    pub anim_epoch: Instant,
    pub voice_listening: bool,
    pub voice_busy: bool,
    pub voice_session_id: u64,
    pub voice_stop: Option<Arc<AtomicBool>>,
    pub tag_inspector: TagInspectorState,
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
    pub hp_form_filter: Option<orbis_types::HeadphoneForm>,
    pub update_status: UpdateStatus,
    pub ipc_cache: std::cell::RefCell<crate::lens_bookmarks::UiIpcCache>,
    pub theme_metrics: ThemeMetrics,
}

impl EngineUiState {
    pub fn init(meta: MetadataUiState, decks_dir: &Path) -> Self {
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
            ai_gen: 0,
            ai_stop: None,
            ai_started_at: None,
            anim_epoch: Instant::now(),
            voice_listening: false,
            voice_busy: false,
            voice_session_id: 0,
            voice_stop: None,
            tag_inspector: TagInspectorState::default(),
            meta,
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
    /// Each change redraws only the views that draw it (`dirty_regions`); with nothing changed nothing redraws.
    pub(crate) fn on_tick(&mut self, cx: &mut Context<'_, Self>) -> Option<Duration> {
        if self.apply_media_remote() {
            self.invalidate_each([Dirty::Transport, Dirty::Track], cx);
            self.notify_other_windows(cx);
        }
        if self.poll_sleep_timer(cx) {
            self.invalidate_each([Dirty::Transport, Dirty::ClockSecond, Dirty::Toast], cx);
            self.notify_other_windows(cx);
        }
        if self.desktop_widgets.displays_changed(cx) {
            self.sync_desktop_widgets(cx);
        }
        if let Some(port_opt) = self.remote_bridge.poll_server_ready() {
            if let Some(port) = port_opt {
                self.remote_port = port;
            }
            self.invalidate_each([Dirty::Layer(LayerKind::Modal), Dirty::Local(ViewKey::Slot(NativeSlot::Settings))], cx);
        }
        let batch = self.remote_bridge.drain_events();
        if let Some(m) = batch.meter {
            self.audio.last_meter = m;
            if self.mini_player.active {
                self.invalidate(Dirty::Meter, cx);
            }
        }
        if let Some(l) = batch.ledger {
            if self.audio.last_ledger.as_ref() != Some(&l) {
                self.invalidate(Dirty::Fidelity, cx);
                self.notify_other_windows(cx);
            }
            self.audio.last_ledger = Some(l);
        }
        if let Some(snap) = batch.snapshot {
            self.apply_core_snapshot(snap, cx);
        }
        if let Some(deck_id) = batch.deck_changed {
            self.load_deck_bundle(&deck_id);
            self.invalidate(Dirty::All, cx);
        }
        let toasts = batch.load_failed.is_some() || !batch.toasts.is_empty() || !batch.read_failed.is_empty();
        if let Some(msg) = batch.load_failed {
            self.toast_error(msg);
        }
        if batch.track_ended && !self.remote_bridge.is_remote_client() {
            self.move_track(1, true);
            self.invalidate_each([Dirty::Transport, Dirty::Track, Dirty::Toast], cx);
            self.notify_other_windows(cx);
        }
        if batch.preview_ended {
            self.search_view.preview = crate::search::PreviewStatus::Idle;
            self.audio.preview_active = false;
            self.invalidate(Dirty::Local(ViewKey::Slot(NativeSlot::Stage)), cx);
        }
        for msg in batch.toasts {
            self.notify_toast(msg);
        }
        for (name, error) in batch.read_failed {
            self.toast_error(tf(self.session.locale, "toast.read_failed", &[("name", &name), ("error", &error)]));
        }
        if toasts {
            self.invalidate(Dirty::Toast, cx);
        }
        // Only a listing that was drawn asks for a repaint, and once per change: its page then reopens it.
        if batch.library_updated && self.pages.invalidate() {
            self.invalidate(Dirty::Library, cx);
        }
        if let Some(prog) = batch.tag_progress {
            self.engine_ui.tag_inspector.active_job = Some(prog);
            self.invalidate(Dirty::Layer(LayerKind::Drawers), cx);
        }
        for fin in batch.tag_finished {
            if self.engine_ui.tag_inspector.active_job.is_some_and(|(id, ..)| id == fin.job_id) {
                self.engine_ui.tag_inspector.active_job = None;
            }
            self.carry_renamed(&fin.renames);
            let scope = self.engine_ui.tag_inspector.active_job_scope.take();
            let clear_staged_cover = !fin.touched_cover_paths.is_empty()
                || (fin.failed == 0
                    && matches!(scope, Some(crate::tag_inspector::ActiveJobScope::CoverOnly | crate::tag_inspector::ActiveJobScope::CoreAndCover)));
            if !fin.touched_cover_paths.is_empty() {
                crate::thumb_cache::invalidate_paths(&fin.touched_cover_paths);
                crate::cover::invalidate_paths(&fin.touched_cover_paths);
                self.engine_ui.tag_inspector.art.loaded_for = None;
            }
            if clear_staged_cover {
                self.engine_ui.tag_inspector.art.staged = None;
                self.engine_ui.tag_inspector.art.staged_img = None;
            }
            if fin.applied > 0 {
                use crate::tag_inspector::ActiveJobScope;
                if matches!(scope, None | Some(ActiveJobScope::CoreFields | ActiveJobScope::CoreAndCover)) {
                    self.engine_ui.tag_inspector.fields.clear();
                }
                if matches!(scope, None | Some(ActiveJobScope::ExtendedFields)) {
                    self.engine_ui.tag_inspector.ext.edits.clear();
                }
                if self.pages.invalidate() {
                    self.invalidate_each([Dirty::Library, Dirty::Track], cx);
                }
            }
            if let Some(first_err) = fin.failures_sample.first()
                && fin.failed > 0
                && fin.applied == 0
            {
                self.engine_ui.tag_inspector.error = Some(first_err.clone());
            } else {
                self.engine_ui.tag_inspector.preview = None;
                let msg_key = if fin.applied > 0 { "tags.applied_toast" } else { "tags.no_changes" };
                self.notify_toast(crate::i18n::t(self.session.locale, msg_key));
            }
            if self.engine_ui.tag_inspector.open {
                self.start_inspect_async(cx);
                self.refresh_tag_undo_async(cx);
            }
            self.invalidate_each([Dirty::Layer(LayerKind::Drawers), Dirty::Toast], cx);
        }
        if self.audio.is_playing() {
            let (old, new) = (self.session.elapsed, self.audio.elapsed());
            self.session.elapsed = new;
            let dur = self.current_track().map_or(0.0, |t| t.duration);
            for d in marks(old, dur).changes(marks(new, dur)) {
                self.invalidate(d, cx);
            }
            // Karaoke words and the live spectrogram move with the position.
            if self.karaoke_open {
                self.invalidate(Dirty::Layer(LayerKind::Karaoke), cx);
            }
            if self.spectro_drawer.open {
                self.invalidate(Dirty::Layer(LayerKind::Drawers), cx);
            }
            if self.session.slots.logo_pulse && self.layout.sidebar_shown() {
                self.invalidate(Dirty::Local(ViewKey::Slot(NativeSlot::Sidebar)), cx);
            }
        }
        if let Some(cur_id) = self.current_track().map(|t| t.id.clone())
            && !self.engine_ui.meta.local_lyrics.contains_key(&cur_id)
        {
            self.probe_local_lyrics_async(cur_id, cx);
        }
        self.refresh_current_waveform();
        // Rows by id that renders looked up and missed (`track_by_id`): read them; their landing repaints.
        self.pages.cache.ask_looked_up(cx);
        self.ask_track_meta(cx);
        self.fetch_queue_window();
        if self.queue.take_landed() {
            self.invalidate(Dirty::Queue, cx);
            self.notify_other_windows(cx);
        }
        if crate::thumb_cache::take_ready() {
            self.invalidate_each([Dirty::Library, Dirty::Track], cx);
        }
        if crate::cover::drawings_landed() {
            self.notify_region(crate::region_views::Region::MOD_ALL, cx);
        }
        // The preset name shows in the titlebar and in the Settings browser.
        if self.viz_poll() {
            let changed = [Dirty::Layer(LayerKind::VizOverlay), Dirty::Layer(LayerKind::Titlebar), Dirty::Local(ViewKey::Slot(NativeSlot::Settings))];
            self.invalidate_each(changed, cx);
        }
        if self.spectro.poll(self.spectro_drawer.track_id.as_deref()) {
            self.invalidate(Dirty::Layer(LayerKind::Drawers), cx);
        }
        if let Some(ref watcher) = self.engine_ui.deck_watcher
            && !watcher.drain_changes().is_empty()
        {
            let cur = self.active_deck_id.clone();
            self.load_deck_bundle(&cur);
            self.notify_toast(tf(self.session.locale, "toast.deck_reloaded", &[("name", &cur)]));
            self.invalidate(Dirty::All, cx);
        }
        if self.poll_live_radio_health() {
            self.invalidate(Dirty::Toast, cx);
            self.notify_other_windows(cx);
        }
        let now = Instant::now();
        // A reloaded layout, theme or mod can change any view.
        if self.poll_home_changes(now) {
            self.invalidate(Dirty::All, cx);
        }
        self.flush_persist_if_due(now, false);
        if self.toasts.tick(now) {
            self.invalidate(Dirty::Toast, cx);
        } else if self.mini_player.tick_hud(now) {
            self.invalidate(Dirty::Layer(LayerKind::MiniPlayer), cx);
        }
        // Mod trees and actions land from the shell thread whenever it wakes us; actions run any UI command, so they
        // redraw everything.
        if self.pump_shell(cx) {
            self.invalidate(Dirty::All, cx);
        }
        // The menu bar item and dock icon are AppKit; headless tests (`render_tests`) leave them alone.
        if !cfg!(test) {
            self.sync_menubar();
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
                let wake = self.wake_tx.clone();
                self.remote_bridge.request(cmd, move |r| {
                    if let OrbisResponse::QueueWindow { start, ids } = r {
                        store_window(&sink, start, ids);
                        let _ = wake.try_send(());
                    }
                });
            } else {
                self.audio.request(cmd, move |app, r, cx| {
                    if let OrbisResponse::QueueWindow { start, ids } = r {
                        store_window(&sink, start, ids);
                    }
                    if app.queue.take_landed() {
                        app.invalidate(Dirty::Queue, cx);
                    }
                });
            }
        }
    }

    /// Reads the playing track's waveform when the track changes, then re-checks every 5s until the background
    /// analysis replaces the scanner's placeholder with the analysed 256-band wave.
    fn refresh_current_waveform(&mut self) {
        let Some(cur) = self.current_track() else { return };
        let id = cur.id.clone();
        let analysed = |w: &[u8]| w.len() == 256;
        if analysed(&cur.wave) || self.current_wave.as_ref().is_some_and(|(wid, w)| *wid == id && analysed(w)) {
            return;
        }
        if self.wave_probe.as_ref().is_some_and(|(pid, at)| *pid == id && at.elapsed() < Duration::from_secs(5)) {
            return;
        }
        self.wave_probe = Some((id.clone(), Instant::now()));
        let queries = self.queries.clone();
        self.audio.when(
            async move { queries.ask(|r| orbis_types::QueryRequest::Waveform(id.clone(), r)).await.flatten().map(|(w, _)| (id, w)) },
            |app, res, cx| {
                let Some((id, wave)) = res else { return };
                if app.current_wave.as_ref().is_some_and(|(wid, w)| *wid == id && *w == wave) {
                    return;
                }
                app.current_wave = Some((id, wave));
                app.invalidate(Dirty::BarColumn, cx);
                app.notify_other_windows(cx);
            },
        );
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
        // The Facet Lens modal shows the result.
        self.audio.request(OrbisCommand::QueryLens { criteria }, |app, r, cx| {
            if let OrbisResponse::Lens(res) = r {
                app.engine_ui.lens_result = Some(res);
                app.invalidate(Dirty::Layer(LayerKind::Modal), cx);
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
                    app.invalidate(Dirty::Layer(LayerKind::Modal), cx);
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
        let search_gen = self.engine_ui.search_gen;
        // The Cmd+K modal shows the hits.
        self.audio.request(OrbisCommand::Search { query: q, limit: 12 }, move |app, r, cx| {
            if app.engine_ui.search_gen != search_gen {
                return;
            }
            if let OrbisResponse::Search(hits) = r {
                app.engine_ui.search_hits = hits;
                app.invalidate(Dirty::Layer(LayerKind::Modal), cx);
            }
        });
    }

    /// Nothing draws `editions_cache`, so its answer redraws nothing.
    pub fn refresh_editions(&mut self, cluster_key: Option<String>) {
        self.audio.request(OrbisCommand::ListEditions { cluster_key }, |app, r, _| {
            if let OrbisResponse::Editions(eds) = r {
                app.engine_ui.editions_cache = eds;
            }
        });
    }
}
