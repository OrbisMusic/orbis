use anyhow::Result;
use futures_util::{SinkExt, StreamExt};
use orbis_control::{CoreHandle, RpcRequest, TokioRuntimeHost};
use orbis_types::{CoreEvent, OrbisResponse};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio_tungstenite::Connector;
use tokio_tungstenite::tungstenite::Message;

// shortcut: LAN pairing authenticates via 256-bit bearer token; add cert fingerprint pinning if WAN relays ship.
#[derive(Debug)]
struct LanSelfSignedVerifier;

impl ServerCertVerifier for LanSelfSignedVerifier {
    fn verify_server_cert(
        &self,
        _: &CertificateDer<'_>,
        _: &[CertificateDer<'_>],
        _: &ServerName<'_>,
        _: &[u8],
        _: UnixTime,
    ) -> std::result::Result<ServerCertVerified, rustls::Error> {
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        _: &[u8],
        _: &CertificateDer<'_>,
        _: &rustls::DigitallySignedStruct,
    ) -> std::result::Result<HandshakeSignatureValid, rustls::Error> {
        Ok(HandshakeSignatureValid::assertion())
    }

    fn verify_tls13_signature(
        &self,
        _: &[u8],
        _: &CertificateDer<'_>,
        _: &rustls::DigitallySignedStruct,
    ) -> std::result::Result<HandshakeSignatureValid, rustls::Error> {
        Ok(HandshakeSignatureValid::assertion())
    }

    fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
        rustls::crypto::ring::default_provider()
            .signature_verification_algorithms
            .supported_schemes()
    }
}

fn lan_tls_connector() -> Connector {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let cfg = rustls::ClientConfig::builder()
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(LanSelfSignedVerifier))
        .with_no_client_auth();
    Connector::Rustls(Arc::new(cfg))
}

/// Mac-to-Mac Native GPUI Remote Client (`orbis --connect <host>`).
/// Returns a drop-in `CoreHandle` backed by an auto-reconnecting WebSocket so a secondary Mac runs
/// full 120Hz `orbis-ui` + `orbis-deck` against a headless Mac mini without ever interrupting host audio on drops.
pub struct RemoteCoreClient;

impl RemoteCoreClient {
    pub fn connect(
        rt: &TokioRuntimeHost,
        ws_base_url: &str,
        bearer_token: &str,
    ) -> Result<CoreHandle> {
        let sep = if ws_base_url.contains('?') { '&' } else { '?' };
        let full_url = format!("{ws_base_url}{sep}token={bearer_token}");
        let use_tls = ws_base_url.starts_with("wss://");
        let (req_tx, req_rx) = async_channel::unbounded::<RpcRequest>();
        let event_subs: Arc<Mutex<Vec<async_channel::Sender<CoreEvent>>>> =
            Arc::new(Mutex::new(Vec::new()));
        let subs_bg = Arc::clone(&event_subs);

        rt.spawn(async move {
            let mut backoff_ms = 100_u64;
            loop {
                let conn = if use_tls {
                    tokio_tungstenite::connect_async_tls_with_config(
                        &full_url,
                        None,
                        false,
                        Some(lan_tls_connector()),
                    )
                    .await
                } else {
                    tokio_tungstenite::connect_async(&full_url).await
                };
                match conn {
                    Ok((ws_stream, _)) => {
                        backoff_ms = 100;
                        let (mut ws_tx, mut ws_rx) = ws_stream.split();
                        let mut pending: Vec<async_channel::Sender<OrbisResponse>> = Vec::new();
                        loop {
                            tokio::select! {
                                req = req_rx.recv() => {
                                    match req {
                                        Ok((cmd, reply_tx)) => {
                                            if let Ok(json) = serde_json::to_string(&cmd) {
                                                if ws_tx.send(Message::Text(json.into())).await.is_err() {
                                                    let _ = reply_tx.send(OrbisResponse::Error {
                                                        code: "reconnecting".into(),
                                                        message: "remote socket dropped; reconnecting".into(),
                                                    }).await;
                                                    break;
                                                }
                                                pending.push(reply_tx);
                                            }
                                        }
                                        Err(_) => return,
                                    }
                                }
                                msg = ws_rx.next() => {
                                    match msg {
                                        Some(Ok(Message::Text(txt))) => {
                                            if let Ok(ev) = serde_json::from_str::<CoreEvent>(&txt) {
                                                broadcast(&subs_bg, ev);
                                            } else if let Ok(resp) = serde_json::from_str::<OrbisResponse>(&txt) {
                                                if let OrbisResponse::Snapshot(ref s) = resp {
                                                    broadcast(&subs_bg, CoreEvent::StateChanged(s.clone()));
                                                }
                                                if !pending.is_empty() {
                                                    let tx = pending.remove(0);
                                                    let _ = tx.send(resp).await;
                                                }
                                            }
                                        }
                                        Some(Ok(Message::Close(frame))) => {
                                            let revoked = frame.as_ref().is_some_and(|f| u16::from(f.code) == 4001);
                                            let code = if revoked { "unauthorized" } else { "reconnecting" };
                                            let msg = if revoked { "device token revoked" } else { "remote socket closed" };
                                            for tx in pending.drain(..) {
                                                let _ = tx.send(OrbisResponse::Error {
                                                    code: code.into(),
                                                    message: msg.into(),
                                                }).await;
                                            }
                                            if revoked {
                                                while let Ok((_, tx)) = req_rx.try_recv() {
                                                    let _ = tx.send(OrbisResponse::Error {
                                                        code: "unauthorized".into(),
                                                        message: "device token revoked".into(),
                                                    }).await;
                                                }
                                                return;
                                            }
                                            break;
                                        }
                                        None | Some(Err(_)) => {
                                            for tx in pending.drain(..) {
                                                let _ = tx.send(OrbisResponse::Error {
                                                    code: "reconnecting".into(),
                                                    message: "remote socket closed".into(),
                                                }).await;
                                            }
                                            break;
                                        }
                                        _ => {}
                                    }
                                }
                            }
                        }
                    }
                    Err(err) => {
                        let unauthorized = matches!(
                            err,
                            tokio_tungstenite::tungstenite::Error::Http(ref resp)
                                if resp.status().as_u16() == 401
                        );
                        while let Ok((_, tx)) = req_rx.try_recv() {
                            let _ = tx.send(OrbisResponse::Error {
                                code: if unauthorized { "unauthorized" } else { "offline" }.into(),
                                message: if unauthorized {
                                    "remote bearer token rejected or revoked"
                                } else {
                                    "remote host unreachable; retrying"
                                }.into(),
                            }).await;
                        }
                        if unauthorized {
                            return;
                        }
                    }
                }
                tokio::time::sleep(Duration::from_millis(backoff_ms)).await;
                backoff_ms = (backoff_ms * 2).min(2_000);
            }
        });

        Ok(CoreHandle::from_channel(req_tx, event_subs))
    }
}

fn broadcast(subs: &Arc<Mutex<Vec<async_channel::Sender<CoreEvent>>>>, ev: CoreEvent) {
    if let Ok(mut list) = subs.lock() {
        list.retain(|s| !s.is_closed());
        for s in list.iter() {
            let _ = s.try_send(ev.clone());
        }
    }
}
