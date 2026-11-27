use async_channel::Receiver;
use orbis_control::{CoreHandle, OrbisCore, TokioRuntimeHost};
use orbis_db::OrbisStore;
use orbis_remote::{PairingManager, RemoteConfig, RemoteServer};
use orbis_types::{CoreEvent, CoreSnapshot, OrbisCommand, Track};
use std::net::{SocketAddr, UdpSocket};
use std::sync::Arc;

pub struct RemoteConnectSession {
    pub endpoint: String,
    pub rt: TokioRuntimeHost,
    pub handle: CoreHandle,
}

pub struct RemoteBridge {
    rt: Option<TokioRuntimeHost>,
    server: Option<RemoteServer>,
    client: Option<CoreHandle>,
    events_rx: Option<Receiver<CoreEvent>>,
    pub endpoint: Option<String>,
    pub remote_playing: bool,
    pub listen_host: String,
    pub listen_port: Option<u16>,
    pub server_error: Option<String>,
}

impl RemoteBridge {
    pub fn local() -> Self {
        Self {
            rt: None,
            server: None,
            client: None,
            events_rx: None,
            endpoint: None,
            remote_playing: false,
            listen_host: detect_lan_host(),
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
            client: Some(session.handle),
            events_rx: Some(events_rx),
            endpoint: Some(session.endpoint),
            remote_playing: false,
            listen_host: detect_lan_host(),
            listen_port: None,
            server_error: None,
        }
    }

    pub fn is_remote_client(&self) -> bool {
        self.client.is_some()
    }

    pub fn send_async(&self, cmd: OrbisCommand) {
        if let (Some(rt), Some(handle)) = (&self.rt, &self.client) {
            let h = handle.clone();
            rt.spawn(async move {
                let _ = h.send(cmd).await;
            });
        }
    }

    pub fn drain_latest_snapshot(&mut self) -> Option<CoreSnapshot> {
        let rx = self.events_rx.as_ref()?;
        let mut latest = None;
        while let Ok(ev) = rx.try_recv() {
            if let CoreEvent::StateChanged(snap) = ev {
                self.remote_playing = snap.playing;
                latest = Some(snap);
            }
        }
        latest
    }

    pub fn ensure_server(&mut self, tracks: &[Track], auth: Arc<PairingManager>) -> Option<u16> {
        if let Some(port) = self.listen_port {
            return Some(port);
        }
        if self.rt.is_none() {
            match TokioRuntimeHost::start() {
                Ok(rt) => self.rt = Some(rt),
                Err(e) => {
                    self.server_error = Some(format!("Runtime error: {e}"));
                    return None;
                }
            }
        }
        let app_dir = OrbisStore::app_support_dir();
        let core = match OrbisCore::start(&app_dir, tracks.to_vec()) {
            Ok(c) => c,
            Err(e) => {
                self.server_error = Some(format!("Core error: {e}"));
                return None;
            }
        };
        let rt = self.rt.as_ref()?;
        let primary: SocketAddr = "0.0.0.0:47675".parse().unwrap();
        let fallback: SocketAddr = "0.0.0.0:0".parse().unwrap();
        let start_on = |bind_addr| {
            RemoteServer::start(
                rt,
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
                self.listen_port = Some(port);
                self.server_error = None;
                self.server = Some(srv);
                Some(port)
            }
            Err(e) => {
                self.server_error = Some(format!("Remote server failed: {e}"));
                None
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
