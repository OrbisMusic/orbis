mod server;

use async_channel::Receiver;
use orbis_control::{CoreHandle, TokioRuntimeHost, UdsDaemon, default_socket_path};
use orbis_remote::RemoteServer;
use orbis_types::{CoreEvent, CoreSnapshot, FidelityLedger, MeterTapSnapshot, OrbisCommand, OrbisResponse};
use std::path::PathBuf;
use std::time::Duration;

/// After an update the old app still holds the sockets while it quits: the new one asks again this often, this many times.
pub(crate) const SOCKET_TRIES: u32 = 10;
pub(crate) const SOCKET_RETRY: Duration = Duration::from_secs(1);

pub struct TagJobDoneUi {
    pub job_id: u64,
    pub tx_id: Option<String>,
    pub applied: u64,
    pub failed: u64,
    pub failures_sample: Vec<String>,
    pub touched_cover_paths: Vec<PathBuf>,
    pub renames: orbis_types::catalog_keys::Renames,
}

pub struct RemoteConnectSession {
    pub endpoint: String,
    pub rt: TokioRuntimeHost,
    pub handle: CoreHandle,
}

#[derive(Default)]
pub struct CoreEventBatch {
    pub snapshot: Option<CoreSnapshot>,
    pub ledger: Option<FidelityLedger>,
    pub meter: Option<MeterTapSnapshot>,
    pub deck_changed: Option<String>,
    pub load_failed: Option<String>,
    pub track_ended: bool,
    pub preview_ended: bool,
    pub toasts: Vec<String>,
    /// `(file name, error)` of each track that could not be read to its end.
    pub read_failed: Vec<(String, String)>,
    /// The catalog changed (scan batch, files found missing): paged listings reopen.
    pub library_updated: bool,
    pub tag_progress: Option<(u64, u64, u64, u64)>,
    pub tag_finished: Vec<TagJobDoneUi>,
}

enum ServerBootMsg {
    Ready { rt: TokioRuntimeHost, server: RemoteServer, host: String, port: u16, cert_fp: Option<String> },
    Failed(String),
}

pub struct RemoteBridge {
    rt: Option<TokioRuntimeHost>,
    uds_rt: Option<TokioRuntimeHost>,
    _uds: Option<UdsDaemon>,
    uds_rx: Option<Receiver<(TokioRuntimeHost, UdsDaemon)>>,
    server: Option<RemoteServer>,
    boot_rx: Option<Receiver<ServerBootMsg>>,
    core: CoreHandle,
    is_remote: bool,
    events_rx: Receiver<CoreEvent>,
    pub endpoint: Option<String>,
    pub remote_playing: bool,
    pub listen_host: String,
    pub listen_port: Option<u16>,
    pub cert_fingerprint_sha256: Option<String>,
    pub server_error: Option<String>,
}

impl RemoteBridge {
    pub fn local(core: CoreHandle) -> Self {
        let events_rx = core.subscribe_events();
        Self {
            rt: None,
            uds_rt: None,
            _uds: None,
            uds_rx: None,
            server: None,
            boot_rx: None,
            core,
            is_remote: false,
            events_rx,
            endpoint: None,
            remote_playing: false,
            listen_host: "orbis.local".into(),
            listen_port: None,
            cert_fingerprint_sha256: None,
            server_error: None,
        }
    }

    pub fn from_remote(session: RemoteConnectSession) -> Self {
        let events_rx = session.handle.subscribe_events();
        let h = session.handle.clone();
        session.rt.spawn(async move {
            let _ = h.send(OrbisCommand::GetSnapshot).await;
        });
        Self {
            rt: Some(session.rt),
            uds_rt: None,
            _uds: None,
            uds_rx: None,
            server: None,
            boot_rx: None,
            core: session.handle,
            is_remote: true,
            events_rx,
            endpoint: Some(session.endpoint),
            remote_playing: false,
            listen_host: "orbis.local".into(),
            listen_port: None,
            cert_fingerprint_sha256: None,
            server_error: None,
        }
    }

    pub fn stop_server(&mut self) {
        self.server = None;
        self.boot_rx = None;
        self.listen_port = None;
        self.cert_fingerprint_sha256 = None;
    }

    /// Starts the owner-only `0600` Unix Domain Socket listener on a background thread
    /// so `orbis ctl` and `orbis mcp` can attach to the live GUI without blocking startup.
    pub fn start_local_uds(&mut self) {
        if self.is_remote || self._uds.is_some() || self.uds_rx.is_some() {
            return;
        }
        let core = self.core.clone();
        let (tx, rx) = async_channel::bounded(1);
        self.uds_rx = Some(rx);
        std::thread::Builder::new()
            .name("orbis-uds-boot".into())
            .spawn(move || {
                let Ok(rt) = TokioRuntimeHost::start() else { return };
                for left in (0..SOCKET_TRIES).rev() {
                    match UdsDaemon::start(&rt, core.clone(), &default_socket_path()) {
                        Ok(uds) => {
                            let _ = tx.send_blocking((rt, uds));
                            return;
                        }
                        Err(orbis_control::Error::AlreadyRunning(_)) if left > 0 => std::thread::sleep(SOCKET_RETRY),
                        Err(_) => return,
                    }
                }
            })
            .ok();
    }

    pub fn uds_active(&self) -> bool {
        self._uds.is_some()
    }
    pub fn core_handle(&self) -> CoreHandle {
        self.core.clone()
    }
    pub fn tokio_host(&self) -> Option<&TokioRuntimeHost> {
        self.rt.as_ref().or(self.uds_rt.as_ref())
    }

    /// Runs an async background future on the shared Tokio runtime, falling back to a detached thread if not yet booted.
    pub fn spawn_bg<F>(&self, fut: F)
    where
        F: std::future::Future<Output = ()> + Send + 'static,
    {
        if let Some(rt) = self.tokio_host() {
            rt.spawn(fut);
        } else {
            std::thread::spawn(move || {
                if let Ok(rt) = TokioRuntimeHost::start() {
                    rt.block_on(fut);
                }
            });
        }
    }

    pub fn is_remote_client(&self) -> bool {
        self.is_remote
    }
    pub fn is_booting(&self) -> bool {
        self.boot_rx.is_some() || self.uds_rx.is_some()
    }

    /// Sends `cmd` without waiting and hands the answer to `done` on the runtime (remote clients only).
    pub fn request(&self, cmd: OrbisCommand, done: impl FnOnce(OrbisResponse) + Send + 'static) {
        if let Some(ref rt) = self.rt {
            let h = self.core.clone();
            rt.spawn(async move { done(h.send(cmd).await) });
        }
    }

    pub fn send_async(&self, cmd: OrbisCommand) {
        if let Some(ref rt) = self.rt {
            let h = self.core.clone();
            rt.spawn(async move {
                let _ = h.send(cmd).await;
            });
        }
    }

    pub fn drain_events(&mut self) -> CoreEventBatch {
        let mut batch = CoreEventBatch::default();
        while let Ok(ev) = self.events_rx.try_recv() {
            match ev {
                CoreEvent::StateChanged(snap) => {
                    self.remote_playing = snap.playing;
                    batch.snapshot = Some(snap);
                }
                CoreEvent::LedgerUpdated(l) => batch.ledger = Some(l),
                CoreEvent::MeterUpdated(m) => batch.meter = Some(m),
                CoreEvent::DeckChanged { deck_id } => batch.deck_changed = Some(deck_id),
                CoreEvent::LoadFailed { message } => batch.load_failed = Some(message),
                CoreEvent::TrackEnded => batch.track_ended = true,
                CoreEvent::PreviewEnded => batch.preview_ended = true,
                CoreEvent::Toast { message } => batch.toasts.push(message),
                CoreEvent::ReadFailed { name, error } => batch.read_failed.push((name, error)),
                CoreEvent::LibraryUpdated { .. } => batch.library_updated = true,
                CoreEvent::TagJobProgress { job_id, done, total, failed } => batch.tag_progress = Some((job_id, done, total, failed)),
                CoreEvent::TagJobFinished { job_id, tx_id, applied, failed, failures_sample, touched_cover_paths, renames } => {
                    batch.tag_finished.push(TagJobDoneUi { job_id, tx_id, applied, failed, failures_sample, touched_cover_paths, renames });
                }
            }
        }
        batch
    }
}
