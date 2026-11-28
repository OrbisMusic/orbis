use crate::i18n::tf;
use crate::metadata_actions::MetadataUiState;
use crate::state::OrbisApp;
use crate::tag_editor_modal::TagEditorState;
use crate::theme_metrics::ThemeMetrics;
use gpui::{Bounds, Context, Pixels};
use orbis_db::OrbisStore;
use orbis_deck::{
    DeckBundle, DeckHotWatcher, DeckStore, export_orbis_deck_dts, register_custom_font,
};
use orbis_types::{AlbumEdition, LensCriteria, LensResult, OrbisCommand, OrbisResponse, SearchHit};
use std::path::Path;
use std::sync::{Arc, atomic::AtomicBool};
use std::time::{Duration, Instant};

pub struct EngineUiState {
    pub lens_criteria: LensCriteria,
    pub lens_result: Option<LensResult>,
    pub search_hits: Vec<SearchHit>,
    pub editions_cache: Vec<AlbumEdition>,
    pub ai_reply: Option<String>,
    pub ai_stream_backend: Option<String>,
    pub ai_stream_raw: String,
    pub ai_actions_pending: bool,
    pub ai_history: Vec<(String, String)>,
    pub ai_busy: bool,
    pub voice_listening: bool,
    pub voice_stop: Option<Arc<AtomicBool>>,
    pub tag_editor: Option<TagEditorState>,
    pub meta: MetadataUiState,
    pub peq_dragging_band: Option<usize>,
    pub peq_selected_band: usize,
    pub peq_bounds: Option<Bounds<Pixels>>,
    pub deck_store: Option<DeckStore>,
    pub deck_bundle: DeckBundle,
    pub deck_watcher: Option<DeckHotWatcher>,
    pub theme_metrics: ThemeMetrics,
}

impl EngineUiState {
    pub fn init(store: &OrbisStore) -> Self {
        let decks_dir = OrbisStore::app_support_dir().join("decks");
        let deck_store = DeckStore::open(&decks_dir).ok();
        let _ = export_orbis_deck_dts(&decks_dir);
        let deck_bundle = deck_store
            .as_ref()
            .map(|s| s.load("studio-reference"))
            .unwrap_or_else(|| DeckBundle {
                layout: orbis_deck::studio_reference_layout(),
                theme: orbis_deck::DeckTheme::default(),
                widget_js: None,
            });
        let deck_watcher = DeckHotWatcher::start(&decks_dir).ok();
        Self {
            lens_criteria: LensCriteria {
                exclude_hidden: true,
                online_only: true,
                limit: 50,
                ..Default::default()
            },
            lens_result: None,
            search_hits: Vec::new(),
            editions_cache: Vec::new(),
            ai_reply: None,
            ai_stream_backend: None,
            ai_stream_raw: String::new(),
            ai_actions_pending: false,
            ai_history: Vec::new(),
            ai_busy: false,
            voice_listening: false,
            voice_stop: None,
            tag_editor: None,
            meta: MetadataUiState::load_from_store(store),
            peq_dragging_band: None,
            peq_selected_band: 0,
            peq_bounds: None,
            deck_store,
            deck_bundle,
            deck_watcher,
            theme_metrics: ThemeMetrics::default(),
        }
    }
}

impl OrbisApp {
    /// Host bookkeeping on every wake; returns the next timer deadline (`None` = sleep until event).
    pub(crate) fn on_tick(&mut self, cx: &mut Context<Self>) -> Option<Duration> {
        let mut dirty = false;
        if let Some(port_opt) = self.remote_bridge.poll_server_ready() {
            if let Some(port) = port_opt {
                self.remote_port = port;
            }
            dirty = true;
        }
        let batch = self.remote_bridge.drain_events();
        if let Some(m) = batch.meter {
            self.audio.last_meter = m;
            if self.session.slots.show_vu_strip || self.mini_player.active {
                dirty = true;
            }
        }
        if let Some(l) = batch.ledger {
            self.audio.last_ledger = Some(l);
            dirty = true;
        }
        if let Some(snap) = batch.snapshot {
            self.audio.apply_snapshot(&snap);
            self.exclusive_mode = snap.target.exclusive_hog;
            self.resync_delay_ms = snap.target.resync_delay_ms;
            self.session.elapsed = snap.elapsed;
            self.session.volume = snap.volume;
            self.session.volume_mode = snap.volume_mode;
            self.session.muted = snap.muted;
            self.session.dsp = snap.dsp;
            if !snap.queue_ids.is_empty() {
                self.session.queue = snap.queue_ids;
                self.session.slot = snap.slot.min(self.session.queue.len().saturating_sub(1));
            }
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
        for msg in batch.toasts {
            self.notify_toast(msg);
            dirty = true;
        }
        if self.audio.is_playing() {
            self.session.elapsed = self.audio.elapsed();
            dirty = true;
        }
        if let Some(cur_id) = self.current_track().map(|t| t.id.clone())
            && !self.engine_ui.meta.local_lyrics.contains_key(&cur_id)
        {
            self.probe_local_lyrics_async(cur_id, cx);
        }
        if let Some(ref watcher) = self.engine_ui.deck_watcher
            && !watcher.drain_changes().is_empty()
        {
            let cur = self.active_deck_id.clone();
            self.load_deck_bundle(&cur);
            self.notify_toast(tf(
                self.session.locale,
                "toast.deck_reloaded",
                &[("name", &cur)],
            ));
            dirty = true;
        }
        let now = Instant::now();
        dirty |= self.poll_home_changes(now);
        self.flush_persist_if_due(now, false);
        if self.toasts.tick(now) || self.mini_player.tick_hud(now) || self.pump_shell(cx) {
            dirty = true;
        }
        self.sync_menubar();
        if dirty {
            cx.notify();
        }
        self.next_tick_delay()
    }

    /// Debounces config-home file events (~80ms) and hot-reloads keeping last good versions.
    fn poll_home_changes(&mut self, now: Instant) -> bool {
        if let Some(w) = &self.shell.watcher {
            let changes = w.drain_classified();
            if !changes.is_empty() {
                self.shell.pending.extend(changes);
                self.shell.reload_due = Some(now + Duration::from_millis(80));
            }
        }
        if self.shell.reload_due.is_none_or(|due| now < due) {
            return false;
        }
        self.shell.reload_due = None;
        let changes = std::mem::take(&mut self.shell.pending);
        let snap = self.shell_snapshot();
        self.shell.apply_changes(&changes, &snap);
        self.sync_theme_metrics();
        true
    }

    pub fn load_deck_bundle(&mut self, deck_id: &str) {
        self.active_deck_id = deck_id.to_string();
        if let Some(ref store) = self.engine_ui.deck_store {
            let bundle = store.load(deck_id);
            if let Some(ref font_path) = bundle.theme.custom_font_path {
                let _ = register_custom_font(Path::new(font_path));
            }
            self.engine_ui.deck_bundle = bundle;
        }
    }

    pub fn switch_deck(&mut self, deck_id: &str) {
        self.load_deck_bundle(deck_id);
        let cmd = OrbisCommand::SwitchDeck {
            deck_id: deck_id.to_string(),
        };
        if self.remote_bridge.is_remote_client() {
            self.remote_bridge.send_async(cmd);
        } else {
            let _ = self.audio.send(cmd);
        }
        self.toast_success(tf(
            self.session.locale,
            "toast.deck_switched",
            &[("name", deck_id)],
        ));
    }

    pub fn refresh_lens(&mut self) {
        let criteria = self.engine_ui.lens_criteria.clone();
        if let OrbisResponse::Lens(res) = self.audio.send(OrbisCommand::QueryLens { criteria }) {
            self.engine_ui.lens_result = Some(res);
        }
    }

    pub fn refresh_search(&mut self) {
        let q = self.input_text.trim().to_string();
        if q.is_empty() || q.starts_with('/') {
            self.engine_ui.search_hits.clear();
            return;
        }
        if let OrbisResponse::Search(hits) = self.audio.send(OrbisCommand::Search {
            query: q,
            limit: 12,
        }) {
            self.engine_ui.search_hits = hits;
        }
    }

    pub fn refresh_editions(&mut self, cluster_key: Option<String>) {
        if let OrbisResponse::Editions(eds) =
            self.audio.send(OrbisCommand::ListEditions { cluster_key })
        {
            self.engine_ui.editions_cache = eds;
        }
    }
}
