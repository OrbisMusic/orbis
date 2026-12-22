//! Host snapshot, action queue, timers, and async call state shared with QuickJS.

use crate::io_backend::AsyncIoBackend;
use crate::snapshot_sections::SnapshotParts;
use crate::storage::LocalStorageState;
use orbis_deck::{ModManifest, OrbisHome, SharedStore, UserSettings};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fmt;
use std::pin::Pin;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

/// Most track or album rows a host snapshot carries: mods see a page, never the whole library.
pub const SNAPSHOT_ROWS: usize = 200;

/// Host-supplied read-only snapshot exposed synchronously to `"orbis"` readers.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct OrbisHostSnapshot {
    pub playback: Value,
    pub current_track: Option<Value>,
    pub queue: Value,
    pub tracks: Vec<Value>,
    pub albums: Vec<Value>,
    pub playlists: Vec<Value>,
    pub ledger: Vec<Value>,
    pub dsp: Value,
    pub targets: Vec<Value>,
    pub theme: Value,
    pub themes: Vec<Value>,
    pub mods: Vec<Value>,
    pub settings: Value,
    pub layout: Value,
    pub placement: Value,
    pub window: Value,
    pub keys: Value,
    pub shared: BTreeMap<String, Value>,
    pub revision: u64,
}

impl Default for OrbisHostSnapshot {
    fn default() -> Self {
        Self {
            playback: json!({
                "playing": false,
                "elapsed": 0.0,
                "duration": 0.0,
                "volume": 100.0,
                "muted": false,
                "sampleRate": 44100,
                "format": "",
                "integrityTier": "BitPerfect",
            }),
            current_track: None,
            queue: json!({ "index": 0, "items": [], "repeat": "off", "shuffle": false }),
            tracks: Vec::new(),
            albums: Vec::new(),
            playlists: Vec::new(),
            ledger: Vec::new(),
            dsp: json!({ "profileId": null, "crossfeed": false, "headroomDb": 0.0 }),
            targets: Vec::new(),
            theme: json!({
                "id": "studio-reference",
                "name": "Studio Reference",
                "mode": "dark",
                "takeover": false,
                "colors": {},
            }),
            themes: Vec::new(),
            mods: Vec::new(),
            settings: json!({
                "zoom": 1.0,
                "appearance": "system",
                "theme": "studio-reference",
                "locale": "en",
            }),
            layout: json!({
                "id": "studio-reference",
                "name": "Studio Reference",
                "titlebar": "system",
            }),
            placement: json!({ "id": "", "place": "none", "width": 0.0, "height": 0.0 }),
            window: json!({ "width": 1280.0, "height": 800.0, "focused": true, "fullscreen": false }),
            keys: json!({}),
            shared: BTreeMap::new(),
            revision: 0,
        }
    }
}

/// Side-effect request queued by JS `"orbis"` or `cx.notify()` for execution by the shell host.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum ModActionRequest {
    RunCommand { name: String, args: Value },
    OpenOverlay { mod_name: String, props: Value },
    CloseOverlay { id: Option<String> },
    Notify { title: String, body: Option<String>, level: String },
    SetShared { key: String, value: Value },
    NotifyRedraw,
}

/// Kind of Tokio-backed async host call started by a mod.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AsyncOpKind {
    Fetch,
    ReadText,
    WriteText,
    Exec,
    Library,
}

/// Metadata and cancellation handle for an active Tokio async host call.
#[derive(Debug)]
pub struct PendingAsyncCall {
    pub id: u64,
    pub kind: AsyncOpKind,
    pub started_at: Instant,
    pub(crate) task: Option<JoinHandle<()>>,
}

/// Scheduled `cx.timer.after` / `cx.timer.every` timer entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModTimer {
    pub id: u64,
    pub interval: Option<Duration>,
    pub next_fire: Instant,
}

type LibraryAnswer = Pin<Box<dyn Future<Output = Result<Value, String>> + Send>>;

/// Answers `orbis.library(query)`: the app reads its library, a page at a time.
#[derive(Clone)]
pub struct LibraryReader(Arc<dyn Fn(Value) -> LibraryAnswer + Send + Sync>);

impl LibraryReader {
    pub fn new<F: Future<Output = Result<Value, String>> + Send + 'static>(read: impl Fn(Value) -> F + Send + Sync + 'static) -> Self {
        Self(Arc::new(move |query| -> LibraryAnswer { Box::pin(read(query)) }))
    }

    pub(crate) async fn read(&self, query: Value) -> Result<Value, String> {
        (self.0)(query).await
    }
}

impl fmt::Debug for LibraryReader {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("LibraryReader")
    }
}

/// Optional host services injected when mounting [`crate::ModVmInstance`].
#[derive(Clone, Default)]
pub struct ModVmServices {
    pub home: Option<OrbisHome>,
    pub io: Option<AsyncIoBackend>,
    pub settings: UserSettings,
    pub shipped_verified: bool,
    pub shared_store: Option<Rc<RefCell<SharedStore>>>,
    pub library: Option<LibraryReader>,
}

#[derive(Debug)]
pub(crate) struct AsyncCompletion {
    pub id: u64,
    pub result: Result<String, String>,
}

pub(crate) struct HostBridgeState {
    pub manifest: ModManifest,
    pub checking: bool,
    pub services: ModVmServices,
    pub props_json: String,
    pub parts: SnapshotParts,
    pub shared_overrides: BTreeMap<String, Value>,
    /// Serialized size of `shared_overrides`, capped like `shared.json`.
    pub shared_override_bytes: usize,
    pub pending_actions: Vec<ModActionRequest>,
    pub dirty: bool,
    pub in_render: bool,
    pub storage: LocalStorageState,
    pub next_timer_id: u64,
    pub timers: BTreeMap<u64, ModTimer>,
    pub pending_async: BTreeMap<u64, PendingAsyncCall>,
    pub completion_tx: mpsc::UnboundedSender<AsyncCompletion>,
    pub completion_rx: mpsc::UnboundedReceiver<AsyncCompletion>,
    pub check_warnings: Vec<String>,
    pub async_errors: Vec<String>,
}

impl HostBridgeState {
    pub fn new(manifest: ModManifest, props: Value, checking: bool, snapshot: OrbisHostSnapshot, services: ModVmServices) -> Self {
        let storage = LocalStorageState::load(services.home.as_ref(), &manifest.name, checking);
        let props_json = serde_json::to_string(&props).unwrap_or_else(|_| "{}".into());
        let (completion_tx, completion_rx) = mpsc::unbounded_channel();
        Self {
            manifest,
            checking,
            services,
            props_json,
            parts: SnapshotParts::new(snapshot),
            shared_overrides: BTreeMap::new(),
            shared_override_bytes: 0,
            pending_actions: Vec::new(),
            dirty: true,
            in_render: false,
            storage,
            next_timer_id: 1,
            timers: BTreeMap::new(),
            pending_async: BTreeMap::new(),
            completion_tx,
            completion_rx,
            check_warnings: Vec::new(),
            async_errors: Vec::new(),
        }
    }

    /// Takes over `next`; `true` when that changes something the last render read.
    pub fn set_snapshot(&mut self, next: &OrbisHostSnapshot) -> bool {
        let had_overrides = !self.shared_overrides.is_empty();
        self.shared_overrides.clear();
        self.shared_override_bytes = 0;
        self.parts.update(next) || had_overrides
    }

    pub fn mark_dirty(&mut self) {
        self.dirty = true;
        if !self.in_render && !matches!(self.pending_actions.last(), Some(ModActionRequest::NotifyRedraw)) {
            self.pending_actions.push(ModActionRequest::NotifyRedraw);
        }
    }

    pub fn cancel_all_background_work(&mut self) {
        self.timers.clear();
        for (_, mut call) in std::mem::take(&mut self.pending_async) {
            if let Some(handle) = call.task.take() {
                handle.abort();
            }
        }
    }
}
