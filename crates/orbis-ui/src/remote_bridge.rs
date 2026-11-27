use async_channel::Receiver;
use orbis_control::{CoreHandle, TokioRuntimeHost};
use orbis_remote::{PairingManager, RemoteConfig, RemoteServer};
use orbis_types::{CoreEvent, CoreSnapshot, FidelityLedger, MeterTapSnapshot, OrbisCommand};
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
    pub toasts: Vec<String>,
}

enum ServerBootMsg {
    Ready { rt: TokioRuntimeHost, server: RemoteServer, host: String, port: u16 },
    Failed(String),
}

pub struct RemoteBridge {
    rt: Option<TokioRuntimeHost>,
    server: Option<RemoteServer>,
    boot_rx: Option<Receiver<ServerBootMsg>>,
    core: CoreHandle,
    is_remote: bool,
    events_rx: Receiver<CoreEvent>,
    pub endpoint: Option<String>,
    pub remote_playing: bool,
    pub listen_host: String,
    pub listen_port: Option<u16>,
    pub server_error: Option<String>,
}

impl RemoteBridge {
    pub fn local(core: CoreHandle) -> Self {
        let events_rx = core.subscribe_events();
        Self {
            rt: None,
            server: None,
            boot_rx: None,
            core,
            is_remote: false,
            events_rx,
            endpoint: None,
            remote_playing: false,
            listen_host: "orbis.local".into(),
            listen_port: None,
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
            server: None,
            boot_rx: None,
            core: session.handle,
            is_remote: true,
            events_rx,
            endpoint: Some(session.endpoint),
            remote_playing: false,
            listen_host: "orbis.local".into(),
            listen_port: None,
            server_error: None,
        }
    }

    pub fn core_handle(&self) -> CoreHandle {
        self.core.clone()
    }

    pub fn tokio_host(&self) -> Option<&TokioRuntimeHost> {
        self.rt.as_ref()
    }

    pub fn is_remote_client(&self) -> bool {
        self.is_remote
    }

    pub fn is_booting(&self) -> bool {
        self.boot_rx.is_some()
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
                        },
                    )
                };
                match start_on(primary).or_else(|_| start_on(fallback)) {
                    Ok(srv) => {
                        let port = srv.local_addr.port();
                        let _ = boot_tx.send_blocking(ServerBootMsg::Ready { rt, server: srv, host, port });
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
        let rx = self.boot_rx.as_ref()?;
        match rx.try_recv() {
            Ok(ServerBootMsg::Ready { rt, server, host, port }) => {
                self.rt = Some(rt);
                self.listen_host = host;
                self.listen_port = Some(port);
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
