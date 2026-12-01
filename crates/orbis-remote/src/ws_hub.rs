use crate::pairing_auth::PairingManager;
use axum::extract::ws::{CloseFrame, Message, WebSocket};
use futures_util::{SinkExt, StreamExt};
use orbis_control::CoreHandle;
use orbis_types::{CoreEvent, OrbisCommand, OrbisResponse, QueueEdit, QueueFill};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::OwnedSemaphorePermit;
use tokio::sync::broadcast::error::RecvError;

pub const WS_CLOSE_REVOKED: u16 = 4001;
const WS_WRITE_TIMEOUT: Duration = Duration::from_secs(5);

const MAX_REMOTE_QUEUE_IDS: usize = 10_000;
const MAX_REMOTE_TRACK_ID_BYTES: usize = 1024;
/// Track names one phone request may read: a queue window, not the whole library.
const MAX_REMOTE_TRACK_LOOKUP: usize = 200;
const WS_PING_INTERVAL: Duration = Duration::from_secs(20);
const WS_DEAD_PEER_TIMEOUT: Duration = Duration::from_secs(60);

/// Strict remote trust-boundary allowlist: only transport, safe volume, queue navigation and read-only
/// browse/snapshot commands needed by the phone PWA and `orbis --connect` (Mac-to-Mac) are accepted over LAN.
/// Everything else (DB writes, DSP/gear/output/volume-mode changes, filesystem, decks) stays local-only.
pub fn is_remote_command_allowed(cmd: &OrbisCommand) -> bool {
    match cmd {
        OrbisCommand::SetQueue { queue_ids, .. } => queue_ids.len() <= MAX_REMOTE_QUEUE_IDS,
        OrbisCommand::GetAlbumGraph { track_ids } => track_ids.len() <= MAX_REMOTE_QUEUE_IDS,
        OrbisCommand::ReplaceQueue { fill: QueueFill::Ids { ids, .. }, .. } => ids.len() <= MAX_REMOTE_QUEUE_IDS,
        OrbisCommand::QueueEdit { edit: QueueEdit::Append { ids } } => ids.len() <= MAX_REMOTE_QUEUE_IDS,
        OrbisCommand::ReplaceQueue { fill: QueueFill::Query { .. }, .. }
        | OrbisCommand::QueueEdit { .. }
        | OrbisCommand::QueueJump { .. }
        | OrbisCommand::QueueWindow { .. } => true,
        OrbisCommand::GetTracks { track_ids } => track_ids.len() <= MAX_REMOTE_TRACK_LOOKUP,
        OrbisCommand::PlayTrack { track_id, .. } | OrbisCommand::EnqueueTrack { track_id } => {
            track_id.len() <= MAX_REMOTE_TRACK_ID_BYTES
        }
        OrbisCommand::Play
        | OrbisCommand::Pause
        | OrbisCommand::TogglePlay
        | OrbisCommand::Next
        | OrbisCommand::Prev
        | OrbisCommand::Seek { .. }
        | OrbisCommand::SetVolume { .. }
        | OrbisCommand::SetMute { .. }
        | OrbisCommand::StartOrbitRadio { .. }
        | OrbisCommand::GetSnapshot
        | OrbisCommand::GetLedger
        | OrbisCommand::GetMeter
        // Phone PWA gear buttons. Safe: DSP goes through enforce_safe_headroom and all gear profiles are
        // built-in with output_device = None. shortcut: re-check this if user-defined profiles with outputs return.
        | OrbisCommand::ApplyGearProfile { .. }
        // Read-only browsing used by the Mac-to-Mac GPUI client.
        | OrbisCommand::Search { .. }
        | OrbisCommand::QueryLens { .. }
        | OrbisCommand::ListEditions { .. }
        | OrbisCommand::ListDecks
        | OrbisCommand::ListTargets
        | OrbisCommand::ListLensBookmarks
        | OrbisCommand::ListTrackTags { .. }
        | OrbisCommand::ListUserTags => true,
        _ => false,
    }
}

/// Commands that add to the current queue (as opposed to replacing it), refused for remotes at the cap.
fn grows_queue(cmd: &OrbisCommand) -> bool {
    matches!(
        cmd,
        OrbisCommand::PlayTrack { .. }
            | OrbisCommand::EnqueueTrack { .. }
            | OrbisCommand::StartOrbitRadio { .. }
            | OrbisCommand::QueueEdit { edit: QueueEdit::Append { .. } | QueueEdit::InsertNext { .. } | QueueEdit::CopyOrMoveNext { .. } }
    )
}

/// Runs an allowlisted remote command; queue-growing commands are refused once the queue holds
/// `MAX_REMOTE_QUEUE_IDS` (the same bound `SetQueue` gets), so a remote can't grow it without limit.
pub(crate) async fn forward_remote_command(core: &CoreHandle, cmd: OrbisCommand) -> OrbisResponse {
    if !is_remote_command_allowed(&cmd) {
        return OrbisResponse::Error {
            code: "forbidden_remote_command".into(),
            message: "command is restricted to local desktop control".into(),
        };
    }
    if grows_queue(&cmd)
        && let OrbisResponse::Snapshot(s) = core.send(OrbisCommand::GetSnapshot).await
        && s.queue_len >= MAX_REMOTE_QUEUE_IDS as u64
    {
        return OrbisResponse::Error { code: "queue_full".into(), message: format!("queue is capped at {MAX_REMOTE_QUEUE_IDS} tracks for remotes") };
    }
    core.send(cmd).await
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
    let mut ping_tick = tokio::time::interval(WS_PING_INTERVAL);
    ping_tick.reset();
    let mut last_rx = tokio::time::Instant::now();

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
                last_rx = tokio::time::Instant::now();
                match incoming {
                    Some(Ok(Message::Text(text))) => {
                        if !auth.is_device_active(&device_id) {
                            let _ = send_revoked_close(&mut ws_tx).await;
                            break;
                        }
                        // Optional client `id` is echoed on the reply so `orbis --connect` can correlate it.
                        let mut req_id = None;
                        let parsed = serde_json::from_str::<serde_json::Value>(&text).and_then(|mut v| {
                            req_id = v.as_object_mut().and_then(|o| o.remove("id"));
                            serde_json::from_value::<OrbisCommand>(v)
                        });
                        let resp = match parsed {
                            Ok(cmd) => forward_remote_command(&core, cmd).await,
                            Err(err) => OrbisResponse::Error {
                                code: "invalid_command".into(),
                                message: err.to_string(),
                            },
                        };
                        if let OrbisResponse::Snapshot(ref snap) = resp {
                            playing = snap.playing;
                        }
                        let mut out = orbis_control::response_json(&resp);
                        if let (Some(id), Some(obj)) = (req_id, out.as_object_mut()) {
                            obj.insert("id".into(), id);
                        }
                        if !send_timed(&mut ws_tx, Message::Text(out.to_string().into())).await {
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
            _ = ping_tick.tick() => {
                // Half-open TCP (phone slept / left Wi-Fi) never errors; drop it so it frees a WS slot.
                if last_rx.elapsed() > WS_DEAD_PEER_TIMEOUT || !send_timed(&mut ws_tx, Message::Ping(Vec::new().into())).await {
                    break;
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
    use super::{grows_queue, is_remote_command_allowed};
    use orbis_types::OrbisCommand;

    #[test]
    fn remote_allowlist_blocks_local_preview_and_fs_commands() {
        assert!(!is_remote_command_allowed(&OrbisCommand::PreviewFile { path: "/etc/passwd".into() }));
        assert!(!is_remote_command_allowed(&OrbisCommand::StopPreview));
        assert!(!is_remote_command_allowed(&OrbisCommand::IngestTracks { tracks: vec![], append_to_queue: false }));
        assert!(is_remote_command_allowed(&OrbisCommand::Play));
        assert!(is_remote_command_allowed(&OrbisCommand::TogglePlay));
    }

    #[test]
    fn remote_allowlist_rejects_db_writes_dsp_and_oversized_queues() {
        let denied = [
            OrbisCommand::SaveTrackCredits { credits: vec![] },
            OrbisCommand::DeleteLensBookmark { id: "b".into() },
            OrbisCommand::SetTrackTag { track_id: "t".into(), tag: "x".into(), attached: true },
            OrbisCommand::SwitchEdition { cluster_key: "c".into(), edition_label: "e".into() },
            OrbisCommand::SwitchOutput { name: "Built-in".into() },
            OrbisCommand::ApplyDsp { config: Default::default() },
        ];
        for cmd in &denied {
            assert!(!is_remote_command_allowed(cmd), "{cmd:?} must be local-only");
        }
        let ok_queue = OrbisCommand::SetQueue { queue_ids: vec!["a".into(); 10_000], slot: 0, autoplay: true, start_sec: 0.0 };
        assert!(is_remote_command_allowed(&ok_queue));
        let big_queue = OrbisCommand::SetQueue { queue_ids: vec!["a".into(); 10_001], slot: 0, autoplay: true, start_sec: 0.0 };
        assert!(!is_remote_command_allowed(&big_queue));
        assert!(is_remote_command_allowed(&OrbisCommand::EnqueueTrack { track_id: "a".into() }));
        let ids = |n| orbis_types::QueueFill::Ids { ids: vec!["a".into(); n], pos: 0, shuffle_seed: None };
        assert!(is_remote_command_allowed(&OrbisCommand::ReplaceQueue { fill: ids(10_000), autoplay: true, start_sec: 0.0 }));
        assert!(!is_remote_command_allowed(&OrbisCommand::ReplaceQueue { fill: ids(10_001), autoplay: true, start_sec: 0.0 }));
        let query = orbis_types::QueueFill::Query { query: Default::default(), start_id: None, shuffle_seed: None };
        assert!(is_remote_command_allowed(&OrbisCommand::ReplaceQueue { fill: query, autoplay: true, start_sec: 0.0 }));
        let append = |n| OrbisCommand::QueueEdit { edit: orbis_types::QueueEdit::Append { ids: vec!["a".into(); n] } };
        assert!(is_remote_command_allowed(&append(10_000)));
        assert!(!is_remote_command_allowed(&append(10_001)));
        assert!(is_remote_command_allowed(&OrbisCommand::QueueEdit { edit: orbis_types::QueueEdit::Undo }));
        assert!(is_remote_command_allowed(&OrbisCommand::QueueJump { slot: 3, autoplay: true }));
        assert!(is_remote_command_allowed(&OrbisCommand::QueueWindow { start: 0, limit: 50 }));
        assert!(grows_queue(&append(1)) && grows_queue(&OrbisCommand::QueueEdit { edit: orbis_types::QueueEdit::InsertNext { id: "a".into() } }));
        assert!(!grows_queue(&OrbisCommand::QueueEdit { edit: orbis_types::QueueEdit::Dedupe }));
        // Allowed only because no gear profile can switch the output device.
        assert!(is_remote_command_allowed(&OrbisCommand::ApplyGearProfile { profile_id: "hd650-harman".into() }));
        assert!(orbis_control::gear_profiles::GearProfileStore::new().list().iter().all(|g| g.output_device.is_none()));
    }
}
