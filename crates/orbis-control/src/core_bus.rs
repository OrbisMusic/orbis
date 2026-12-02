use crate::error::Result;
use crate::gear_profiles::GearProfileStore;
use crate::queue_ops::{QueueSaver, UPCOMING, gapless_slot, restore_queue};
use async_channel::{Receiver, Sender};
use orbis_analysis::{AnalysisCoordinator, OrbitIndex};
use orbis_audio::{AudioDeviceWatcher, AudioEngine};
use orbis_db::OrbisDb;
use orbis_db::queue_store::QueueModel;
use orbis_deck::DeckStore;
use orbis_dsp::MeterTap;
use orbis_library::MacLibraryWatcher;
use orbis_search::SearchIndex;
use orbis_types::{CoreEvent, CoreSnapshot, DspConfig, MeterTapSnapshot, OrbisCommand, OrbisResponse, Track, VolumeMode};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

pub type RpcRequest = (OrbisCommand, Sender<OrbisResponse>);
/// (analysed row count, listening pairs, index) the cached Orbit Radio index was built from.
pub(crate) type OrbitCache = (u64, Vec<(String, String, bool)>, OrbitIndex);

/// Executor-agnostic handle (`async-channel`) shared by GPUI UI, UDS daemon, MCP server, and Remote WS.
/// Backed transparently by local `OrbisCore`, UDS `orbis.sock`, or remote Mac WebSocket (`orbis --connect`).
#[derive(Clone)]
pub struct CoreHandle {
    req_tx: Sender<RpcRequest>,
    event_subs: Arc<Mutex<Vec<Sender<CoreEvent>>>>,
    meter_tap: Option<Arc<MeterTap>>,
}

impl CoreHandle {
    pub fn from_channel(req_tx: Sender<RpcRequest>, event_subs: Arc<Mutex<Vec<Sender<CoreEvent>>>>) -> Self {
        Self { req_tx, event_subs, meter_tap: None }
    }
    pub fn with_meter_tap(mut self, tap: Arc<MeterTap>) -> Self {
        self.meter_tap = Some(tap);
        self
    }
    pub fn meter_snapshot_fast(&self) -> Option<MeterTapSnapshot> {
        self.meter_tap.as_ref().map(|t| t.snapshot())
    }
    pub fn set_pcm_capture(&self, on: bool) {
        if let Some(t) = &self.meter_tap {
            t.set_pcm_capture(on);
        }
    }
    /// Output PCM since `cursor` for the visualizer; nothing for a remote core.
    pub fn meter_pcm_since(&self, cursor: &mut u64, out: &mut Vec<f32>) {
        if let Some(t) = &self.meter_tap {
            t.read_pcm_since(cursor, out);
        }
    }

    pub async fn send(&self, cmd: OrbisCommand) -> OrbisResponse {
        let (tx, rx) = async_channel::bounded(1);
        if self.req_tx.send((cmd, tx)).await.is_err() {
            return OrbisResponse::Error { code: "disconnected".into(), message: "OrbisCore channel closed".into() };
        }
        rx.recv().await.unwrap_or_else(|_| OrbisResponse::Error { code: "dropped".into(), message: "OrbisCore dropped reply".into() })
    }

    pub fn send_blocking(&self, cmd: OrbisCommand) -> OrbisResponse {
        let (tx, rx) = async_channel::bounded(1);
        if self.req_tx.send_blocking((cmd, tx)).is_err() {
            return OrbisResponse::Error { code: "disconnected".into(), message: "OrbisCore channel closed".into() };
        }
        rx.recv_blocking().unwrap_or_else(|_| OrbisResponse::Error { code: "dropped".into(), message: "OrbisCore dropped reply".into() })
    }

    pub fn subscribe_events(&self) -> Receiver<CoreEvent> {
        let (tx, rx) = async_channel::bounded(64);
        let mut subs = self.event_subs.lock().unwrap_or_else(|e| e.into_inner());
        subs.retain(|s| !s.is_closed());
        subs.push(tx);
        rx
    }
}

pub struct OrbisCore {
    pub db: OrbisDb,
    pub search: SearchIndex,
    pub decks: DeckStore,
    pub gear: GearProfileStore,
    pub audio: AudioEngine,
    pub analyzer: AnalysisCoordinator,
    pub watcher: Option<MacLibraryWatcher>,
    pub device_watcher: AudioDeviceWatcher,
    pub known_device_names: HashSet<String>,
    /// True once the user picks an output in Orbis; the macOS default is then no longer followed.
    pub output_pinned: bool,
    pub tracks: Vec<Track>,
    /// id -> position in `tracks` (tracks are only appended or replaced in place).
    pub(crate) track_index: HashMap<String, usize>,
    /// `None` forces a rebuild on the next Orbit Radio request.
    pub(crate) orbit_cache: Option<OrbitCache>,
    pub queue: QueueModel,
    pub slot: u64,
    pub(crate) queue_saver: Option<QueueSaver>,
    /// The library database, for materialising query-filled queues (`ReplaceQueue::Query`).
    pub(crate) db_path: PathBuf,
    pub volume: u8,
    pub volume_mode: VolumeMode,
    pub muted: bool,
    pub playing: bool,
    pub loaded_track_id: Option<String>,
    pub preview_cache_dir: PathBuf,
    pub preview_path: Option<PathBuf>,
    pub resume_elapsed: Option<f64>,
    pub active_deck: String,
    pub dsp: DspConfig,
    event_subs: Arc<Mutex<Vec<Sender<CoreEvent>>>>,
    last_reconcile: Instant,
}

impl OrbisCore {
    /// `initial_tracks` may be the UI's shared library: the core's own copy is made on the core thread.
    pub fn start(app_dir: &Path, initial_tracks: impl Into<Arc<Vec<Track>>>) -> Result<CoreHandle> {
        let initial_tracks: Arc<Vec<Track>> = initial_tracks.into();
        let db_path = app_dir.join("orbis.sqlite");
        let db = OrbisDb::open(&db_path)?;
        let search = SearchIndex::open(&app_dir.join("search_idx"))?;
        let decks = DeckStore::open(&app_dir.join("decks"))?;
        let gear = GearProfileStore::new();
        let preview_cache_dir = app_dir.join("preview-cache");
        let (req_tx, req_rx) = async_channel::bounded::<RpcRequest>(256);
        let event_subs = Arc::new(Mutex::new(Vec::new()));
        let (tap_tx, tap_rx) = std::sync::mpsc::channel::<Arc<MeterTap>>();
        let subs_bg = Arc::clone(&event_subs);

        thread::Builder::new().name("orbis-core".into()).spawn(move || {
            let dsp = DspConfig::default();
            // Construct AudioEngine inside core thread so non-Send CoreAudio stream stays pinned here.
            let audio = AudioEngine::start(&dsp, 0.72);
            let _ = tap_tx.send(audio.meter_tap());
            let analyzer = AnalysisCoordinator::start(db.clone(), audio.headroom_atomic());
            // The UI replaces this with the user's folder list via WatchFolders.
            let default_roots: Vec<PathBuf> = orbis_db::default_music_dir().into_iter().collect();
            let watcher = MacLibraryWatcher::start(&default_roots, 800).ok();

            let initial_tracks = Arc::unwrap_or_clone(initial_tracks);
            let track_index: HashMap<String, usize> = initial_tracks.iter().enumerate().map(|(i, t)| (t.id.clone(), i)).collect();
            let (queue, slot, queue_saver) = restore_queue(&db_path, &initial_tracks, &track_index);
            let known_device_names = audio.list_targets().into_iter().map(|d| d.name.to_ascii_lowercase()).collect();
            let device_watcher = AudioDeviceWatcher::start();
            let mut core = Self {
                db,
                search,
                decks,
                gear,
                audio,
                analyzer,
                watcher,
                device_watcher,
                known_device_names,
                output_pinned: false,
                tracks: initial_tracks,
                track_index,
                orbit_cache: None,
                queue,
                slot,
                queue_saver,
                db_path: db_path.clone(),
                volume: 72,
                volume_mode: VolumeMode::Dsp64Bit,
                muted: false,
                playing: false,
                loaded_track_id: None,
                preview_cache_dir,
                preview_path: None,
                resume_elapsed: None,
                active_deck: "studio-reference".into(),
                dsp,
                event_subs: subs_bg,
                last_reconcile: Instant::now(),
            };
            let init_dev = core.audio.device_name.clone();
            let _ = core.restore_device_profile(&init_dev);
            core.bootstrap_graph_and_analysis();
            if let Some(first) = core.current_track().cloned() {
                core.audio.load(first.audio_path, 0.0, first.duration, false);
                core.loaded_track_id = Some(first.id);
                core.preload_next_slot();
            }
            let mut last_bg_poll = Instant::now();
            loop {
                if last_bg_poll.elapsed() >= Duration::from_millis(20) {
                    core.poll_background();
                    last_bg_poll = Instant::now();
                }
                match req_rx.try_recv() {
                    Ok((cmd, reply)) => {
                        // A panicking command must not take the core thread (and every client) down with it.
                        let resp = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| core.handle_command(cmd)))
                            .unwrap_or_else(|_| OrbisResponse::Error { code: "core_panic".into(), message: "command panicked; core kept running".into() });
                        let _ = reply.send_blocking(resp);
                    }
                    Err(async_channel::TryRecvError::Empty) => {
                        core.poll_background();
                        last_bg_poll = Instant::now();
                        let active = core.playing || core.preview_path.is_some();
                        thread::sleep(Duration::from_millis(if active { 20 } else { 50 }));
                    }
                    Err(async_channel::TryRecvError::Closed) => break,
                }
            }
            core.close_queue_saver();
        })?;

        let mut handle = CoreHandle::from_channel(req_tx, event_subs);
        if let Ok(tap) = tap_rx.recv_timeout(Duration::from_secs(3)) {
            handle = handle.with_meter_tap(tap);
        }
        Ok(handle)
    }

    pub(crate) fn emit(&self, ev: CoreEvent) {
        let mut subs = self.event_subs.lock().unwrap_or_else(|e| e.into_inner());
        subs.retain(|s| !s.is_closed());
        for s in subs.iter() {
            let _ = s.try_send(ev.clone());
        }
    }

    pub(crate) fn track(&self, id: &str) -> Option<&Track> {
        self.track_index.get(id).map(|&i| &self.tracks[i])
    }

    pub(crate) fn current_track(&self) -> Option<&Track> {
        self.track(self.queue.id_at(self.slot)?)
    }

    pub(crate) fn snapshot(&self) -> CoreSnapshot {
        let cur = self.current_track().cloned();
        let ledger = cur.as_ref().map(|t| self.audio.build_ledger(t, &self.dsp, self.volume_mode, self.volume));
        let preview_active = self.preview_path.is_some();
        let elapsed = if preview_active { self.resume_elapsed.unwrap_or(0.0) } else { self.audio.elapsed() };
        CoreSnapshot {
            playing: self.playing,
            preview_active,
            elapsed,
            volume: self.volume,
            volume_mode: self.volume_mode,
            muted: self.muted,
            current_track: cur,
            // shortcut: the whole queue is still copied for the UI, which mirrors it until it reads windows (Task 4).
            slot: self.slot as usize,
            active_deck: self.active_deck.clone(),
            dsp: self.dsp.clone(),
            ledger,
            target: self.audio.current_target(),
            protocol: 2,
            queue_len: self.queue.len(),
            queue_rev: self.queue.rev(),
            upcoming: self.queue.window(self.slot + 1, UPCOMING).iter().map(|e| e.id.to_string()).collect(),
            remaining_secs: self.queue.remaining_secs(self.slot),
            queue_can_undo: self.queue.can_undo(),
        }
    }

    pub(crate) fn sync_dsp(&self) {
        let lin = if self.muted {
            0.0
        } else if matches!(self.volume_mode, VolumeMode::Fixed | VolumeMode::DeviceHardware) {
            1.0
        } else {
            f64::from(self.volume) / 100.0
        };
        let lufs_db = self.current_track().and_then(|t| self.db.track_loudness_db(&t.id, self.dsp.loudness_norm)).unwrap_or(0.0);
        self.audio.update_dsp_full(self.dsp.clone(), lin, lufs_db, self.volume_mode, self.volume);
    }

    pub(crate) fn sync_now_playing(&self) {
        if let Some(cur) = self.current_track() {
            let elapsed = if self.preview_path.is_some() { self.resume_elapsed.unwrap_or(0.0) } else { self.audio.elapsed() };
            self.audio.update_now_playing(cur, elapsed, self.playing);
        }
    }

    pub(crate) fn emit_state_and_ledger(&self) {
        self.sync_now_playing();
        let snap = self.snapshot();
        if let Some(ref l) = snap.ledger {
            self.emit(CoreEvent::LedgerUpdated(l.clone()));
        }
        self.emit(CoreEvent::StateChanged(snap));
    }

    pub(crate) fn preload_next_slot(&self) {
        if let Some(next_id) = self.queue.id_at(self.slot + 1)
            && let Some(tr) = self.track(next_id)
        {
            let same_album = self.current_track().is_some_and(|cur| cur.cluster_key() == tr.cluster_key());
            self.audio.preload_next(tr.audio_path.clone(), tr.duration, same_album);
        }
    }

    pub(crate) fn poll_background(&mut self) {
        if self.device_watcher.take_changed() {
            self.handle_audio_device_hotplug();
        }
        if self.device_watcher.take_default_changed() {
            self.follow_system_default_output();
        }
        if self.audio.sync_hal_output() {
            self.emit_state_and_ledger();
        }
        if self.audio.take_load_failed() {
            if self.preview_path.is_some() {
                self.on_preview_load_failed();
            } else {
                self.playing = false;
                self.emit(CoreEvent::LoadFailed { message: "Could not decode or open audio file".into() });
                self.emit_state_and_ledger();
            }
        }
        if self.preview_path.is_none()
            && self.audio.take_gapless_advanced()
            && let Some(next) = gapless_slot(self.queue.len(), self.slot)
        {
            self.slot = next;
            self.loaded_track_id = self.queue.id_at(self.slot).map(String::from);
            self.sync_dsp();
            self.preload_next_slot();
            self.emit_state_and_ledger();
        } else if self.audio.take_ended() {
            if self.preview_path.is_some() {
                self.on_preview_ended();
            } else {
                self.playing = false;
                self.emit(CoreEvent::TrackEnded);
                self.emit_state_and_ledger();
            }
        }
        let disk_ev = self.watcher.as_ref().is_some_and(|w| w.take_volume_event());
        if disk_ev || self.last_reconcile.elapsed() >= Duration::from_secs(15) {
            self.last_reconcile = Instant::now();
            self.poll_watcher(disk_ev);
        }
        self.poll_queue_save(false);
    }
}
