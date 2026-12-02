use async_channel::Receiver;
use orbis_control::{CoreHandle, TokioRuntimeHost, UdsDaemon, default_socket_path};
use orbis_remote::{PairingManager, RemoteConfig, RemoteServer};
use orbis_types::{CoreEvent, CoreSnapshot, FidelityLedger, MeterTapSnapshot, OrbisCommand, OrbisResponse};
use std::net::{SocketAddr, UdpSocket};
use std::sync::Arc;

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
                let sock = default_socket_path();
                #[cfg(unix)]
                if std::os::unix::net::UnixStream::connect(&sock).is_ok() {
                    return;
                }
                if let Ok(rt) = TokioRuntimeHost::start()
                    && let Ok(uds) = UdsDaemon::start(&rt, core, &sock)
                {
                    let _ = tx.send_blocking((rt, uds));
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
                CoreEvent::LibraryUpdated { .. } => {}
            }
        }
        batch
    }

    /// Starts the HTTPS/WSS Remote Server asynchronously using the shared `CoreHandle`
    /// without blocking the GPUI UI thread or spawning a duplicate `OrbisCore`.
    pub fn ensure_server(&mut self, auth: Arc<PairingManager>) -> Option<u16> {
        if let Some(port) = self.listen_port {
            return Some(port);
        }
        if self.boot_rx.is_some() || self.is_remote {
            return None;
        }
        let core = self.core.clone();
        let (boot_tx, boot_rx) = async_channel::bounded::<ServerBootMsg>(1);
        self.boot_rx = Some(boot_rx);
        self.server_error = None;

        std::thread::Builder::new()
            .name("orbis-remote-boot".into())
            .spawn(move || {
                let rt = match TokioRuntimeHost::start() {
                    Ok(r) => r,
                    Err(e) => {
                        let _ = boot_tx.send_blocking(ServerBootMsg::Failed(format!("Runtime error: {e}")));
                        return;
                    }
                };
                let host = detect_lan_host();
                let primary: SocketAddr = "0.0.0.0:47675".parse().unwrap();
                let fallback: SocketAddr = "0.0.0.0:0".parse().unwrap();
                let start_on = |bind_addr| {
                    RemoteServer::start(
                        &rt,
                        core.clone(),
                        Arc::clone(&auth),
                        RemoteConfig {
                            bind_addr,
                            instance_name: "Orbis Music".into(),
                            advertise_mdns: true,
                            enable_tls: true,
                            tls_dir: Some(orbis_db::OrbisStore::app_support_dir().join("remote-tls")),
                        },
                    )
                };
                match start_on(primary).or_else(|_| start_on(fallback)) {
                    Ok(srv) => {
                        let (port, cert_fp) = (srv.local_addr.port(), srv.cert_fingerprint_sha256.clone());
                        let _ = boot_tx.send_blocking(ServerBootMsg::Ready { rt, server: srv, host, port, cert_fp });
                    }
                    Err(e) => {
                        let _ = boot_tx.send_blocking(ServerBootMsg::Failed(format!("Remote server failed: {e}")));
                    }
                }
            })
            .ok();
        None
    }

    pub fn poll_server_ready(&mut self) -> Option<Option<u16>> {
        if let Some(rx) = &self.uds_rx {
            match rx.try_recv() {
                Ok((rt, uds)) => {
                    self.uds_rt = Some(rt);
                    self._uds = Some(uds);
                    self.uds_rx = None;
                }
                Err(async_channel::TryRecvError::Closed) => self.uds_rx = None,
                Err(async_channel::TryRecvError::Empty) => {}
            }
        }
        let rx = self.boot_rx.as_ref()?;
        match rx.try_recv() {
            Ok(ServerBootMsg::Ready { rt, server, host, port, cert_fp }) => {
                self.rt = Some(rt);
                self.listen_host = host;
                self.listen_port = Some(port);
                self.cert_fingerprint_sha256 = cert_fp;
                self.server = Some(server);
                self.server_error = None;
                self.boot_rx = None;
                Some(Some(port))
            }
            Ok(ServerBootMsg::Failed(msg)) => {
                self.server_error = Some(msg);
                self.boot_rx = None;
                Some(None)
            }
            Err(async_channel::TryRecvError::Empty) => None,
            Err(async_channel::TryRecvError::Closed) => {
                self.boot_rx = None;
                Some(None)
            }
        }
    }
}

fn detect_lan_host() -> String {
    if let Ok(sock) = UdpSocket::bind("0.0.0.0:0")
        && sock.connect("8.8.8.8:80").is_ok()
        && let Ok(addr) = sock.local_addr()
    {
        return addr.ip().to_string();
    }
    "orbis.local".into()
}
