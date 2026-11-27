use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use crate::toast::ToastKind;
use gpui::{Bounds, Context, Pixels};
use orbis_db::OrbisStore;
use orbis_db::scanner::scan_music_folder;
use orbis_deck::{DeckBundle, DeckHotWatcher, DeckStore, export_orbis_deck_dts, register_custom_font};
use orbis_types::{AlbumEdition, LensCriteria, LensResult, OrbisCommand, OrbisResponse, SearchHit};
use std::collections::HashSet;
use std::path::Path;
use std::time::{Duration, Instant};

pub struct EngineUiState {
    pub lens_criteria: LensCriteria,
    pub lens_result: Option<LensResult>,
    pub search_hits: Vec<SearchHit>,
    pub editions_cache: Vec<AlbumEdition>,
    pub ai_reply: Option<String>,
    pub ai_busy: bool,
    pub voice_listening: bool,
    pub peq_dragging_band: Option<usize>,
    pub peq_bounds: Option<Bounds<Pixels>>,
    pub deck_store: Option<DeckStore>,
    pub deck_bundle: DeckBundle,
    pub deck_watcher: Option<DeckHotWatcher>,
}

impl EngineUiState {
    pub fn init() -> Self {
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
            lens_criteria: LensCriteria { exclude_hidden: true, online_only: true, limit: 50, ..Default::default() },
            lens_result: None,
            search_hits: Vec::new(),
            editions_cache: Vec::new(),
            ai_reply: None,
            ai_busy: false,
            voice_listening: false,
            peq_dragging_band: None,
            peq_bounds: None,
            deck_store,
            deck_bundle,
            deck_watcher,
        }
    }
}

impl OrbisApp {
    pub(crate) fn on_tick(&mut self, cx: &mut Context<Self>) -> Duration {
        let mut dirty = false;
        self.tick_counter = self.tick_counter.wrapping_add(1);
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
            if self.session.slots.show_vu_strip || self.mini_player.active || self.tick_counter.is_multiple_of(5) {
                dirty = true;
            }
        }
        if let Some(ref watcher) = self.engine_ui.deck_watcher
            && !watcher.drain_changes().is_empty()
        {
            let cur = self.active_deck_id.clone();
            self.load_deck_bundle(&cur);
            self.notify_toast(format!("Hot-reloaded deck: {cur}"));
            dirty = true;
        }
        let now = Instant::now();
        self.flush_persist_if_due(now, false);
        if self.toasts.tick(now) || self.mini_player.tick_hud(now) {
            dirty = true;
        }
        self.sync_menubar();
        if dirty { cx.notify(); }
        let fast = self.is_playing()
            || self.mini_player.active
            || !self.toasts.is_empty()
            || self.output_picker.open
            || self.remote_bridge.is_booting()
            || self.persist_dirty
            || self.wave_dragging;
        Duration::from_millis(if fast { 33 } else { 200 })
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
        let cmd = OrbisCommand::SwitchDeck { deck_id: deck_id.to_string() };
        if self.remote_bridge.is_remote_client() {
            self.remote_bridge.send_async(cmd);
        } else {
            let _ = self.audio.send(cmd);
        }
        self.toast_success(format!("Deck: {deck_id}"));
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
        if let OrbisResponse::Search(hits) = self.audio.send(OrbisCommand::Search { query: q, limit: 12 }) {
            self.engine_ui.search_hits = hits;
        }
    }

    pub fn refresh_editions(&mut self, cluster_key: Option<String>) {
        if let OrbisResponse::Editions(eds) = self.audio.send(OrbisCommand::ListEditions { cluster_key }) {
            self.engine_ui.editions_cache = eds;
        }
    }

    pub fn sync_menubar(&mut self) {
        let playing = self.is_playing();
        let track = self
            .session
            .queue
            .get(self.session.slot)
            .and_then(|id| self.track_index.get(id))
            .and_then(|&i| self.tracks.get(i))
            .map(|t| (t.title.as_str(), t.artist.as_str()));
        self.menubar.sync(self.session.slots.show_menubar_marquee, playing, track, Instant::now());
    }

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
        let loc = self.session.locale;
        if self.remote_bridge.is_remote_client() {
            self.remote_bridge.send_async(OrbisCommand::SwitchOutput { name: name.to_string() });
            self.toast_success(tf(loc, "toast.output_switched", &[("device", name)]));
            self.close_output_picker();
            return;
        }
        let was_playing = self.is_playing();
        let prev_rate = self.audio.device_rate;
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

    pub fn import_default_music_folder(&mut self, cx: &mut Context<Self>) {
        if self.importing { return; }
        let loc = self.session.locale;
        let Some(music_dir) = dirs::audio_dir().or_else(|| dirs::home_dir().map(|h| h.join("Music"))) else {
            self.toast_error(t(loc, "toast.music_dir_missing"));
            return;
        };
        self.importing = true;
        let toast_id = self.toast_loading("Scanning ~/Music...");
        cx.spawn(async move |this, cx| {
            let (found, saved_ok) = cx
                .background_executor()
                .spawn(async move {
                    let list = scan_music_folder(&music_dir, 50_000);
                    let ok = if list.is_empty() {
                        true
                    } else {
                        OrbisStore::open_default()
                            .and_then(|st| st.save_user_tracks(&list))
                            .is_ok()
                    };
                    (list, ok)
                })
                .await;
            let _ = this.update(cx, |app, cx| {
                app.importing = false;
                let loc = app.session.locale;
                if found.is_empty() {
                    app.resolve_toast(toast_id, ToastKind::Blank, t(loc, "toast.music_empty"));
                    cx.notify();
                    return;
                }
                if !saved_ok {
                    app.resolve_toast(toast_id, ToastKind::Error, "Could not save imported tracks to disk");
                    cx.notify();
                    return;
                }
                let _ = app.audio.send(OrbisCommand::IngestTracks { tracks: found.clone() });
                let had_current = app.current_track().is_some();
                let mut existing: HashSet<String> = app.tracks.iter().map(|t| t.id.clone()).collect();
                let mut added = 0_usize;
                for tr in found {
                    if existing.insert(tr.id.clone()) {
                        app.session.base_queue.push(tr.id.clone());
                        app.session.queue.push(tr.id.clone());
                        app.track_index.insert(tr.id.clone(), app.tracks.len());
                        app.tracks.push(tr);
                        added += 1;
                    }
                }
                if added > 0 {
                    app.tracks_view.invalidate_cache();
                }
                if !had_current && !app.session.queue.is_empty() {
                    app.session.slot = 0;
                    app.load_current(false, 0.0);
                } else {
                    app.persist();
                }
                let n = added.to_string();
                app.resolve_toast(toast_id, ToastKind::Success, tf(loc, "toast.music_imported", &[("n", &n)]));
                cx.notify();
            });
        })
        .detach();
    }
}
