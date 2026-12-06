mod playback;
mod send;

use crate::core_loop;
use crate::error::Result;
use crate::gear_profiles::GearProfileStore;
use crate::queue_ops::{QueueSaver, restore_queue};
use async_channel::{Receiver, Sender};
use orbis_analysis::AnalysisCoordinator;
use orbis_audio::{AudioDeviceWatcher, AudioEngine};
use orbis_db::OrbisDb;
use orbis_db::queue_store::QueueModel;
use orbis_deck::DeckStore;
use orbis_dsp::MeterTap;
use orbis_library::MacLibraryWatcher;
use orbis_search::SearchIndex;
use orbis_types::{CoreEvent, DspConfig, MeterTapSnapshot, OrbisCommand, OrbisResponse, QueryHandle, Track, VolumeMode};
use std::cell::RefCell;
use std::collections::{HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

/// Catalog reader threads behind `CoreHandle::queries`.
const READERS: usize = 2;
/// Tracks the core keeps of what it read lately (the playing one, the next, the snapshot's).
const TRACK_CACHE: usize = 64;

pub type RpcRequest = (OrbisCommand, Sender<OrbisResponse>);

/// Executor-agnostic handle (`async-channel`) shared by GPUI UI, UDS daemon, MCP server, and Remote WS.
/// Backed transparently by local `OrbisCore`, UDS `orbis.sock`, or remote Mac WebSocket (`orbis --connect`).
#[derive(Clone)]
pub struct CoreHandle {
    req_tx: Sender<RpcRequest>,
    event_subs: Arc<Mutex<Vec<Sender<CoreEvent>>>>,
    meter_tap: Option<Arc<MeterTap>>,
    /// The local core's catalog readers; `None` for a core reached over a socket.
    queries: Option<QueryHandle>,
    /// The local core's writer: `Store` writes go straight to it, so the core thread never waits on the disk.
    writer: Option<OrbisDb>,
}

impl CoreHandle {
    pub fn from_channel(req_tx: Sender<RpcRequest>, event_subs: Arc<Mutex<Vec<Sender<CoreEvent>>>>) -> Self {
        Self { req_tx, event_subs, meter_tap: None, queries: None, writer: None }
    }
    /// Reads of the local catalog, served off the core thread.
    pub fn queries(&self) -> Option<QueryHandle> {
        self.queries.clone()
    }
    pub(crate) fn writer(&self) -> Option<&OrbisDb> {
        self.writer.as_ref()
    }
    /// This handle reading `queries`, and writing to `writer` when one is given (see `LocalCatalog::attach`).
    pub(crate) fn serving(mut self, queries: QueryHandle, writer: Option<OrbisDb>) -> Self {
        self.queries = Some(queries);
        if writer.is_some() {
            self.writer = writer;
        }
        self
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
    pub search: Arc<SearchIndex>,
    pub decks: DeckStore,
    pub gear: GearProfileStore,
    pub audio: AudioEngine,
    pub analyzer: AnalysisCoordinator,
    pub watcher: Option<MacLibraryWatcher>,
    pub device_watcher: AudioDeviceWatcher,
    /// CoreAudio UIDs of the outputs seen last time (hotplug diff).
    pub known_device_uids: HashSet<String>,
    /// True once the user picks an output in Orbis; the macOS default is then no longer followed.
    pub output_pinned: bool,
    /// Library tracks read lately, newest first: the core keeps no copy of the library and reads the catalog.
    track_cache: RefCell<VecDeque<Track>>,
    /// The catalog generation `track_cache` was read at: UI writes reach the writer without the core, so a moved
    /// generation is what tells the cache its rows may be stale.
    track_cache_at: std::cell::Cell<u64>,
    /// `LibraryUpdated`'s count: catalog rows at start, plus what the core ingested, minus what it removed.
    pub(crate) library_len: usize,
    pub queue: QueueModel,
    pub slot: u64,
    pub(crate) queue_saver: Option<QueueSaver>,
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
    pub(crate) background: crate::scan_job::Background,
}

impl OrbisCore {
    /// `db` is the process's one writer (the caller opened it to read the catalog first). `initial_tracks` (the demo
    /// seed, or nothing) only seeds an empty catalog and the first queue; the core keeps no copy of it.
    pub fn start(app_dir: &Path, db: OrbisDb, initial_tracks: impl Into<Arc<Vec<Track>>>) -> Result<CoreHandle> {
        let initial_tracks: Arc<Vec<Track>> = initial_tracks.into();
        let queries = orbis_db::start_readers(&db, READERS)?;
        let writer = db.clone();
        let paths = orbis_types::OrbisPaths::from_root(app_dir);
        let search = Arc::new(SearchIndex::open(&paths.search_idx)?);
        search.catch_up(&db);
        let decks = DeckStore::open(&paths.decks)?;
        let gear = GearProfileStore::new();
        let preview_cache_dir = paths.previews;
        // Unbounded: the UI posts without waiting (`CoreHandle::post`), so a full queue must not drop its commands.
        let (req_tx, req_rx) = async_channel::unbounded::<RpcRequest>();
        let event_subs = Arc::new(Mutex::new(Vec::new()));
        let (tap_tx, tap_rx) = std::sync::mpsc::channel::<Arc<MeterTap>>();
        let subs_bg = Arc::clone(&event_subs);
        let wait_rt = tokio::runtime::Builder::new_current_thread().enable_time().build()?;

        thread::Builder::new().name("orbis-core".into()).spawn(move || {
            let dsp = DspConfig::default();
            // Construct AudioEngine inside core thread so non-Send CoreAudio stream stays pinned here.
            let audio = AudioEngine::start(&dsp, 0.72);
            let _ = tap_tx.send(audio.meter_tap());
            let analyzer = AnalysisCoordinator::start(db.clone(), audio.headroom_atomic());
            // The UI replaces this with the user's folder list via WatchFolders.
            let default_roots: Vec<PathBuf> = orbis_types::default_music_dir().into_iter().collect();
            let watcher = MacLibraryWatcher::start(&default_roots, 800).ok();

            let known_device_uids = audio.list_targets().into_iter().map(|d| d.uid).filter(|u| !u.is_empty()).collect();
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
                known_device_uids,
                output_pinned: false,
                track_cache: RefCell::default(),
                track_cache_at: std::cell::Cell::new(0),
                library_len: 0,
                queue: QueueModel::default(),
                slot: 0,
                queue_saver: None,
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
                background: Default::default(),
            };
            core.bootstrap_graph_and_analysis(&initial_tracks);
            core.library_len = core.db.track_count().unwrap_or(0);
            // After the ingest above: the queue holds catalog rows, which a fresh catalog only has from there.
            (core.queue, core.slot, core.queue_saver) = restore_queue(&core.db, &initial_tracks);
            // The core keeps no copy of the library: from here on it reads the catalog.
            drop(initial_tracks);
            let _ = core.restore_device_profile();
            core.spawn_reconcile();
            if let Some(first) = core.current_track() {
                core.audio.load(first.audio_path, 0.0, first.duration, false);
                core.loaded_track_id = Some(first.id);
                core.preload_next_slot();
            }
            let wait = |c: &Self| core_loop::next_wait(c.playing || c.preview_path.is_some());
            core_loop::run(&mut core, &wait_rt, &req_rx, wait, Self::poll_background, Self::handle_command);
            core.close_queue_saver();
        })?;

        let queries = crate::local_work::serve_local_work_with_db(queries, Some(writer.clone()));
        let mut handle = CoreHandle { queries: Some(queries), writer: Some(writer), ..CoreHandle::from_channel(req_tx, event_subs) };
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
}
