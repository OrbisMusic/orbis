use orbis_control::TokioRuntimeHost;
use orbis_remote::{PairingManager, RemoteConfig, RemoteServer};
use std::net::{SocketAddr, UdpSocket};
use std::sync::Arc;

use super::{RemoteBridge, ServerBootMsg};

impl RemoteBridge {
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
                        let _ = boot_tx
                            .send_blocking(ServerBootMsg::Failed(format!("Runtime error: {e}")));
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
                        let _ = boot_tx.send_blocking(ServerBootMsg::Ready {
                            rt,
                            server: srv,
                            host,
                            port,
                        });
                    }
                    Err(e) => {
                        let _ = boot_tx.send_blocking(ServerBootMsg::Failed(format!(
                            "Remote server failed: {e}"
                        )));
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
            Ok(ServerBootMsg::Ready {
                rt,
                server,
                host,
                port,
            }) => {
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
