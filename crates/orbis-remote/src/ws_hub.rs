use crate::pairing_auth::PairingManager;
use axum::extract::ws::{CloseFrame, Message, WebSocket};
use futures_util::{SinkExt, StreamExt};
use orbis_control::CoreHandle;
use orbis_types::{CoreEvent, OrbisCommand, OrbisResponse};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::OwnedSemaphorePermit;
use tokio::sync::broadcast::error::RecvError;

pub const WS_CLOSE_REVOKED: u16 = 4001;
const WS_WRITE_TIMEOUT: Duration = Duration::from_secs(5);

/// Strict remote trust-boundary allowlist: blocks host filesystem/hardware mutation commands over LAN.
pub fn is_remote_command_allowed(cmd: &OrbisCommand) -> bool {
    !matches!(
        cmd,
        OrbisCommand::IngestTracks { .. }
            | OrbisCommand::StageTagEdits { .. }
            | OrbisCommand::ApplyGeneratedDeck { .. }
            | OrbisCommand::LoadIr { .. }
            | OrbisCommand::SelectTarget { .. }
            | OrbisCommand::SwitchOutput { .. }
            | OrbisCommand::PreviewFile { .. }
            | OrbisCommand::StopPreview
    )
}

async fn send_timed(
    ws_tx: &mut futures_util::stream::SplitSink<WebSocket, Message>,
    msg: Message,
) -> bool {
    tokio::time::timeout(WS_WRITE_TIMEOUT, ws_tx.send(msg))
        .await
        .is_ok_and(|r| r.is_ok())
}

/// Handles one authenticated remote WebSocket session with allowlisted commands, lock-free metering,
/// write timeouts, and immediate revocation termination.
pub async fn handle_ws_session(
    socket: WebSocket,
    core: CoreHandle,
    auth: Arc<PairingManager>,
    device_id: String,
    _permit: OwnedSemaphorePermit,
) {
    let (mut ws_tx, mut ws_rx) = socket.split();
    let mut revoked_rx = auth.subscribe_revocations();
    if !auth.is_device_active(&device_id) {
        let _ = send_revoked_close(&mut ws_tx).await;
        return;
    }

    let events_rx = core.subscribe_events();
    let mut playing = false;

    if let OrbisResponse::Snapshot(snap) = core.send(OrbisCommand::GetSnapshot).await {
        playing = snap.playing;
        if let Ok(txt) = serde_json::to_string(&CoreEvent::StateChanged(snap))
            && !send_timed(&mut ws_tx, Message::Text(txt.into())).await
        {
            return;
        }
    }

    let mut meter_tick = tokio::time::interval(Duration::from_millis(33));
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
                            Ok(cmd) if is_remote_command_allowed(&cmd) => core.send(cmd).await,
                            Ok(_) => OrbisResponse::Error {
                                code: "forbidden_remote_command".into(),
                                message: "command is restricted to local desktop control".into(),
                            },
                            Err(err) => OrbisResponse::Error {
                                code: "invalid_command".into(),
                                message: err.to_string(),
                            },
                        };
                        if let OrbisResponse::Snapshot(ref snap) = resp {
                            playing = snap.playing;
                        }
                        if let Ok(out) = serde_json::to_string(&resp)
                            && !send_timed(&mut ws_tx, Message::Text(out.into())).await
                        {
                            break;
                        }
                    }
                    Some(Ok(Message::Ping(p))) => {
                        if !send_timed(&mut ws_tx, Message::Pong(p)).await {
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
                            && !send_timed(&mut ws_tx, Message::Text(out.into())).await
                        {
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }
            _ = meter_tick.tick(), if playing => {
                if let Some(m) = core.meter_snapshot_fast()
                    && let Ok(out) = serde_json::to_string(&CoreEvent::MeterUpdated(m))
                    && !send_timed(&mut ws_tx, Message::Text(out.into())).await
                {
                    break;
                }
            }
        }
    }
}

async fn send_revoked_close(
    ws_tx: &mut futures_util::stream::SplitSink<WebSocket, Message>,
) {
    let _ = send_timed(
        ws_tx,
        Message::Close(Some(CloseFrame {
            code: WS_CLOSE_REVOKED,
            reason: "device revoked".into(),
        })),
    )
    .await;
}

#[cfg(test)]
mod tests {
    use super::is_remote_command_allowed;
    use orbis_types::OrbisCommand;

    #[test]
    fn remote_allowlist_blocks_local_preview_and_fs_commands() {
        assert!(!is_remote_command_allowed(&OrbisCommand::PreviewFile { path: "/etc/passwd".into() }));
        assert!(!is_remote_command_allowed(&OrbisCommand::StopPreview));
        assert!(!is_remote_command_allowed(&OrbisCommand::IngestTracks { tracks: vec![], append_to_queue: false }));
        assert!(is_remote_command_allowed(&OrbisCommand::Play));
        assert!(is_remote_command_allowed(&OrbisCommand::TogglePlay));
    }
}
