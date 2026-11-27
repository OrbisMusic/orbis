use crate::pairing_auth::PairingManager;
use axum::extract::ws::{CloseFrame, Message, WebSocket};
use futures_util::{SinkExt, StreamExt};
use orbis_control::CoreHandle;
use orbis_types::{CoreEvent, OrbisCommand, OrbisResponse};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::broadcast::error::RecvError;

pub const WS_CLOSE_REVOKED: u16 = 4001;

/// Handles one authenticated remote WebSocket session (Touch PWA or Mac-to-Mac `orbis --connect`):
/// pushes live `CoreEvent` deltas + VU/spectrum snapshots, routes incoming commands through
/// `CoreHandle`, and closes immediately if the device token is revoked.
pub async fn handle_ws_session(
    socket: WebSocket,
    core: CoreHandle,
    auth: Arc<PairingManager>,
    device_id: String,
) {
    let (mut ws_tx, mut ws_rx) = socket.split();
    let mut revoked_rx = auth.subscribe_revocations();
    if !auth.is_device_active(&device_id) {
        let _ = send_revoked_close(&mut ws_tx).await;
        return;
    }

    let events_rx = core.subscribe_events();
    let mut playing = false;

    // Push initial state as a CoreEvent so request/response RPC framing stays strictly 1-to-1.
    if let OrbisResponse::Snapshot(snap) = core.send(OrbisCommand::GetSnapshot).await {
        playing = snap.playing;
        if let Ok(txt) = serde_json::to_string(&CoreEvent::StateChanged(snap)) {
            let _ = ws_tx.send(Message::Text(txt.into())).await;
        }
    }

    let mut meter_tick = tokio::time::interval(Duration::from_millis(16));
    meter_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

    loop {
        tokio::select! {
            rev = revoked_rx.recv() => {
                match rev {
                    Ok(id) if id == device_id => {
                        let _ = send_revoked_close(&mut ws_tx).await;
                        break;
                    }
                    Err(RecvError::Lagged(_)) if !auth.is_device_active(&device_id) => {
                        let _ = send_revoked_close(&mut ws_tx).await;
                        break;
                    }
                    Err(RecvError::Closed) => break,
                    _ => {}
                }
            }
            incoming = ws_rx.next() => {
                match incoming {
                    Some(Ok(Message::Text(text))) => {
                        if !auth.is_device_active(&device_id) {
                            let _ = send_revoked_close(&mut ws_tx).await;
                            break;
                        }
                        let resp = match serde_json::from_str::<OrbisCommand>(&text) {
                            Ok(cmd) => core.send(cmd).await,
                            Err(err) => OrbisResponse::Error {
                                code: "invalid_command".into(),
                                message: err.to_string(),
                            },
                        };
                        if let OrbisResponse::Snapshot(ref snap) = resp {
                            playing = snap.playing;
                        }
                        if let Ok(out) = serde_json::to_string(&resp)
                            && ws_tx.send(Message::Text(out.into())).await.is_err()
                        {
                            break;
                        }
                    }
                    Some(Ok(Message::Ping(p))) => {
                        if ws_tx.send(Message::Pong(p)).await.is_err() {
                            break;
                        }
                    }
                    Some(Ok(Message::Close(_))) | None | Some(Err(_)) => break,
                    _ => {}
                }
            }
            ev = events_rx.recv() => {
                match ev {
                    Ok(event) => {
                        if let CoreEvent::StateChanged(ref snap) = event {
                            playing = snap.playing;
                        }
                        if let Ok(out) = serde_json::to_string(&event)
                            && ws_tx.send(Message::Text(out.into())).await.is_err()
                        {
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }
            _ = meter_tick.tick(), if playing => {
                if let OrbisResponse::Meter(m) = core.send(OrbisCommand::GetMeter).await {
                    let ev = CoreEvent::MeterUpdated(m);
                    if let Ok(out) = serde_json::to_string(&ev)
                        && ws_tx.send(Message::Text(out.into())).await.is_err()
                    {
                        break;
                    }
                }
            }
        }
    }
}

async fn send_revoked_close(
    ws_tx: &mut futures_util::stream::SplitSink<WebSocket, Message>,
) -> Result<(), axum::Error> {
    ws_tx
        .send(Message::Close(Some(CloseFrame {
            code: WS_CLOSE_REVOKED,
            reason: "device revoked".into(),
        })))
        .await
}
