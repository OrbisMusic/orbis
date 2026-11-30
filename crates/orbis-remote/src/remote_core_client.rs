use crate::tls_pin::pinned_rustls_client_config;
use crate::ws_hub::WS_CLOSE_REVOKED;
use anyhow::{Result, bail};
use futures_util::{SinkExt, StreamExt};
use orbis_control::{CoreHandle, RpcRequest, TokioRuntimeHost};
use orbis_types::{CoreEvent, OrbisResponse};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio_tungstenite::Connector;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::protocol::WebSocketConfig;

const MAX_PENDING_RPCS: usize = 64;
const MAX_WS_READ_BYTES: usize = 2 * 1024 * 1024;
const WS_IDLE_TIMEOUT: Duration = Duration::from_secs(30);

fn pinned_tls_connector(expected_sha256: Option<String>) -> Connector {
    Connector::Rustls(Arc::new(pinned_rustls_client_config(expected_sha256)))
}

/// Mac-to-Mac Native GPUI Remote Client (`orbis --connect <host>`).
pub struct RemoteCoreClient;

impl RemoteCoreClient {
    pub fn connect(rt: &TokioRuntimeHost, ws_base_url: &str, bearer_token: &str) -> Result<CoreHandle> {
        Self::connect_pinned(rt, ws_base_url, bearer_token, None)
    }

    pub fn connect_pinned(
        rt: &TokioRuntimeHost,
        ws_base_url: &str,
        bearer_token: &str,
        expected_cert_sha256: Option<&str>,
    ) -> Result<CoreHandle> {
        let use_tls = ws_base_url.get(..6).is_some_and(|p| p.eq_ignore_ascii_case("wss://"));
        let is_plain = ws_base_url.get(..5).is_some_and(|p| p.eq_ignore_ascii_case("ws://"));
        if !use_tls && !is_plain {
            bail!("remote WebSocket URL must start with wss:// or ws://");
        }
        let url_owned = ws_base_url.to_string();
        let auth_header = format!("Bearer {}", bearer_token.trim());
        let expected_fp = expected_cert_sha256.map(|s| s.trim().to_ascii_lowercase()).filter(|s| !s.is_empty());

        let (req_tx, req_rx) = async_channel::bounded::<RpcRequest>(MAX_PENDING_RPCS);
        let event_subs: Arc<Mutex<Vec<async_channel::Sender<CoreEvent>>>> = Arc::new(Mutex::new(Vec::new()));
        let subs_bg = Arc::clone(&event_subs);

        rt.spawn(async move {
            let mut backoff_ms = 100_u64;
            let mut ws_cfg = WebSocketConfig::default();
            ws_cfg.max_message_size = Some(MAX_WS_READ_BYTES);
            ws_cfg.max_frame_size = Some(MAX_WS_READ_BYTES);
            loop {
                let Ok(mut req) = url_owned.as_str().into_client_request() else { return };
                if let Ok(hv) = auth_header.parse() {
                    req.headers_mut().insert("Authorization", hv);
                }
                let conn = if use_tls {
                    tokio_tungstenite::connect_async_tls_with_config(
                        req,
                        Some(ws_cfg),
                        false,
                        Some(pinned_tls_connector(expected_fp.clone())),
                    )
                    .await
                } else {
                    tokio_tungstenite::connect_async_with_config(req, Some(ws_cfg), false).await
                };
                match conn {
                    Ok((ws_stream, _)) => {
                        backoff_ms = 100;
                        let (mut ws_tx, mut ws_rx) = ws_stream.split();
                        // Replies carry the request `id` back; pending is keyed by it so a lost reply can't shift the rest.
                        let mut pending: BTreeMap<u64, async_channel::Sender<OrbisResponse>> = BTreeMap::new();
                        let mut next_id = 0_u64;
                        let mut ping_tick = tokio::time::interval(WS_IDLE_TIMEOUT);
                        ping_tick.reset();
                        let mut last_rx = Instant::now();
                        loop {
                            tokio::select! {
                                req = req_rx.recv() => {
                                    match req {
                                        Ok((cmd, reply_tx)) => {
                                            if pending.len() >= MAX_PENDING_RPCS {
                                                let _ = reply_tx.send(OrbisResponse::Error {
                                                    code: "busy".into(),
                                                    message: "too many in-flight remote commands".into(),
                                                }).await;
                                                continue;
                                            }
                                            let Ok(mut json) = serde_json::to_value(&cmd) else {
                                                let _ = reply_tx.send(OrbisResponse::Error { code: "bad_command".into(), message: "command failed to serialize".into() }).await;
                                                continue;
                                            };
                                            next_id += 1;
                                            if let Some(obj) = json.as_object_mut() {
                                                obj.insert("id".into(), next_id.into());
                                            }
                                            if ws_tx.send(Message::Text(json.to_string().into())).await.is_err() {
                                                let _ = reply_tx.send(OrbisResponse::Error {
                                                    code: "reconnecting".into(),
                                                    message: "remote socket dropped; reconnecting".into(),
                                                }).await;
                                                fail_pending(&mut pending, "reconnecting", "remote socket dropped; reconnecting").await;
                                                break;
                                            }
                                            pending.insert(next_id, reply_tx);
                                        }
                                        Err(_) => return,
                                    }
                                }
                                msg = ws_rx.next() => {
                                    last_rx = Instant::now();
                                    match msg {
                                        Some(Ok(Message::Text(txt))) => {
                                            if let Ok(ev) = serde_json::from_str::<CoreEvent>(&txt) {
                                                broadcast(&subs_bg, ev);
                                            } else if let Ok(mut raw) = serde_json::from_str::<serde_json::Value>(&txt) {
                                                let id = raw.as_object_mut().and_then(|o| o.remove("id")).and_then(|v| v.as_u64());
                                                // A host without id echo answers in order: fall back to the oldest request.
                                                let tx = match id {
                                                    Some(id) => pending.remove(&id),
                                                    None => pending.pop_first().map(|(_, tx)| tx),
                                                };
                                                let resp = serde_json::from_value::<OrbisResponse>(raw).unwrap_or_else(|e| OrbisResponse::Error {
                                                    code: "bad_reply".into(),
                                                    message: format!("unparseable remote reply: {e}"),
                                                });
                                                if let OrbisResponse::Snapshot(ref s) = resp {
                                                    broadcast(&subs_bg, CoreEvent::StateChanged(s.clone()));
                                                }
                                                if let Some(tx) = tx {
                                                    let _ = tx.send(resp).await;
                                                }
                                            }
                                        }
                                        Some(Ok(Message::Close(frame))) => {
                                            let revoked = frame.as_ref().is_some_and(|f| u16::from(f.code) == WS_CLOSE_REVOKED);
                                            fail_pending(&mut pending, if revoked { "unauthorized" } else { "reconnecting" }, if revoked { "device token revoked" } else { "remote socket closed" }).await;
                                            if revoked {
                                                drain_req_rx(&req_rx, "unauthorized", "device token revoked").await;
                                                return;
                                            }
                                            break;
                                        }
                                        Some(Ok(Message::Pong(_))) | Some(Ok(Message::Ping(_))) => {}
                                        _ => {
                                            fail_pending(&mut pending, "reconnecting", "remote socket closed").await;
                                            break;
                                        }
                                    }
                                }
                                _ = ping_tick.tick() => {
                                    if last_rx.elapsed() > WS_IDLE_TIMEOUT * 2 {
                                        fail_pending(&mut pending, "reconnecting", "remote host stopped responding").await;
                                        break;
                                    }
                                    if ws_tx.send(Message::Ping(Vec::new().into())).await.is_err() {
                                        fail_pending(&mut pending, "reconnecting", "remote keepalive failed").await;
                                        break;
                                    }
                                }
                            }
                        }
                    }
                    Err(err) => {
                        let unauthorized = matches!(
                            err,
                            tokio_tungstenite::tungstenite::Error::Http(ref resp) if resp.status().as_u16() == 401
                        );
                        drain_req_rx(
                            &req_rx,
                            if unauthorized { "unauthorized" } else { "offline" },
                            if unauthorized { "remote bearer token rejected or revoked" } else { "remote host unreachable; retrying" },
                        ).await;
                        if unauthorized { return; }
                    }
                }
                tokio::time::sleep(Duration::from_millis(backoff_ms)).await;
                backoff_ms = (backoff_ms * 2).min(2_000);
            }
        });

        Ok(CoreHandle::from_channel(req_tx, event_subs))
    }
}

async fn fail_pending(pending: &mut BTreeMap<u64, async_channel::Sender<OrbisResponse>>, code: &str, msg: &str) {
    while let Some((_, tx)) = pending.pop_first() {
        let _ = tx.send(OrbisResponse::Error { code: code.into(), message: msg.into() }).await;
    }
}

async fn drain_req_rx(req_rx: &async_channel::Receiver<RpcRequest>, code: &str, msg: &str) {
    while let Ok((_, tx)) = req_rx.try_recv() {
        let _ = tx.send(OrbisResponse::Error { code: code.into(), message: msg.into() }).await;
    }
}

fn broadcast(subs: &Arc<Mutex<Vec<async_channel::Sender<CoreEvent>>>>, ev: CoreEvent) {
    let mut list = subs.lock().unwrap_or_else(|e| e.into_inner());
    list.retain(|s| !s.is_closed());
    for s in list.iter() { let _ = s.try_send(ev.clone()); }
}
