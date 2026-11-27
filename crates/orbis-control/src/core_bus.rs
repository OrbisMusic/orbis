use crate::gear_profiles::GearProfileStore;
use anyhow::Result;
use async_channel::{Receiver, Sender};
use orbis_audio::AudioEngine;
use orbis_db::OrbisDb;
use orbis_deck::DeckStore;
use orbis_search::SearchIndex;
use orbis_types::{CoreEvent, CoreSnapshot, DspConfig, OrbisCommand, OrbisResponse, Track, VolumeMode};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::thread;

pub type RpcRequest = (OrbisCommand, Sender<OrbisResponse>);

/// Executor-agnostic handle (`async-channel`) shared by GPUI UI, UDS daemon, MCP server, and Remote WS.
/// Backed transparently by either local `OrbisCore` OR a remote Mac WebSocket client (`orbis --connect`).
#[derive(Clone)]
pub struct CoreHandle {
    req_tx: Sender<RpcRequest>,
    event_subs: Arc<Mutex<Vec<Sender<CoreEvent>>>>,
}

impl CoreHandle {
    pub fn from_channel(req_tx: Sender<RpcRequest>, event_subs: Arc<Mutex<Vec<Sender<CoreEvent>>>>) -> Self {
        Self { req_tx, event_subs }
    }

    pub async fn send(&self, cmd: OrbisCommand) -> OrbisResponse {
        let (tx, rx) = async_channel::bounded(1);
        if self.req_tx.send((cmd, tx)).await.is_err() {
            return OrbisResponse::Error { code: "disconnected".into(), message: "OrbisCore channel closed".into() };
        }
        rx.recv().await.unwrap_or_else(|_| OrbisResponse::Error {
            code: "dropped".into(),
            message: "OrbisCore dropped reply".into(),
        })
    }

    pub fn send_blocking(&self, cmd: OrbisCommand) -> OrbisResponse {
        let (tx, rx) = async_channel::bounded(1);
        if self.req_tx.send_blocking((cmd, tx)).is_err() {
            return OrbisResponse::Error { code: "disconnected".into(), message: "OrbisCore channel closed".into() };
        }
        rx.recv_blocking().unwrap_or_else(|_| OrbisResponse::Error {
            code: "dropped".into(),
            message: "OrbisCore dropped reply".into(),
        })
    }

    pub fn subscribe_events(&self) -> Receiver<CoreEvent> {
        let (tx, rx) = async_channel::bounded(64);
        if let Ok(mut subs) = self.event_subs.lock() {
            subs.retain(|s| !s.is_closed());
            subs.push(tx);
        }
        rx
    }
}

pub struct OrbisCore {
    pub db: OrbisDb,
    pub search: SearchIndex,
    pub decks: DeckStore,
    pub gear: GearProfileStore,
    pub audio: AudioEngine,
    pub tracks: Vec<Track>,
    pub queue: Vec<String>,
    pub slot: usize,
    pub volume: u8,
    pub volume_mode: VolumeMode,
    pub muted: bool,
    pub playing: bool,
    pub loaded_track_id: Option<String>,
    pub active_deck: String,
    pub dsp: DspConfig,
    event_subs: Arc<Mutex<Vec<Sender<CoreEvent>>>>,
}

impl OrbisCore {
    pub fn start(app_dir: &Path, initial_tracks: Vec<Track>) -> Result<CoreHandle> {
        let db = OrbisDb::open(&app_dir.join("orbis.sqlite"))?;
        let search = SearchIndex::open(&app_dir.join("search_idx"))?;
        let _ = search.sync_from_db(&db);
        let decks = DeckStore::open(&app_dir.join("decks"))?;
        let gear = GearProfileStore::load_with_db(&db);
        let (req_tx, req_rx) = async_channel::unbounded::<RpcRequest>();
        let event_subs = Arc::new(Mutex::new(Vec::new()));
        let handle = CoreHandle::from_channel(req_tx, Arc::clone(&event_subs));

        thread::Builder::new().name("orbis-core".into()).spawn(move || {
            let dsp = DspConfig::default();
            // Construct AudioEngine inside the core thread so non-Send CoreAudio stream stays pinned here.
            let audio = AudioEngine::start(&dsp, 0.72);
            let queue: Vec<String> = initial_tracks.iter().map(|t| t.id.clone()).collect();
            let loaded_track_id = initial_tracks.first().map(|first| {
                audio.load(first.audio_path.clone(), 0.0, false);
                first.id.clone()
            });
            let mut core = Self {
                db,
                search,
                decks,
                gear,
                audio,
                tracks: initial_tracks,
                queue,
                slot: 0,
                volume: 72,
                volume_mode: VolumeMode::Dsp64Bit,
                muted: false,
                playing: false,
                loaded_track_id,
                active_deck: "studio-reference".into(),
                dsp,
                event_subs,
            };
            while let Ok((cmd, reply)) = req_rx.recv_blocking() {
                let resp = core.handle_command(cmd);
                let _ = reply.send_blocking(resp);
            }
        })?;
        Ok(handle)
    }

    pub(crate) fn emit(&self, ev: CoreEvent) {
        if let Ok(mut subs) = self.event_subs.lock() {
            subs.retain(|s| !s.is_closed());
            for s in subs.iter() {
                let _ = s.try_send(ev.clone());
            }
        }
    }

    pub(crate) fn current_track(&self) -> Option<&Track> {
        let id = self.queue.get(self.slot)?;
        self.tracks.iter().find(|t| &t.id == id)
    }

    pub(crate) fn snapshot(&self) -> CoreSnapshot {
        let cur = self.current_track().cloned();
        let ledger = cur.as_ref().map(|t| self.audio.build_ledger(t, &self.dsp, self.volume_mode, self.volume));
        CoreSnapshot {
            playing: self.playing,
            elapsed: self.audio.elapsed(),
            volume: self.volume,
            volume_mode: self.volume_mode,
            muted: self.muted,
            current_track: cur,
            queue_ids: self.queue.clone(),
            slot: self.slot,
            active_deck: self.active_deck.clone(),
            dsp: self.dsp.clone(),
            ledger,
            target: self.audio.current_target(),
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
        self.audio.update_dsp(self.dsp.clone(), lin);
    }

    pub(crate) fn emit_state_and_ledger(&self) {
        let snap = self.snapshot();
        if let Some(ref l) = snap.ledger {
            self.emit(CoreEvent::LedgerUpdated(l.clone()));
        }
        self.emit(CoreEvent::StateChanged(snap));
    }
}
