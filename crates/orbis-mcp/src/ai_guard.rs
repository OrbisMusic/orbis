use orbis_control::enforce_safe_headroom;
use orbis_types::{OrbisCommand, PlaybackPolicy};

pub fn extract_json_object(raw: &str) -> &str {
    raw.find('{')
        .and_then(|s| raw.rfind('}').filter(|&e| e >= s).map(|e| &raw[s..=e]))
        .unwrap_or(raw)
}

/// Strict allowlist for autonomous LLM-emitted commands — blocks destructive/host-mutating variants
/// (`ApplyGeneratedDeck`, `LoadIr`, `IngestTracks`, `StageTagEdits`, `ReplaceQueue`, `SelectTarget`, `SwitchOutput`, `SetVolumeMode`, `SetCuration`, `SwitchEdition`).
pub fn guard_ai_command_strict(cmd: OrbisCommand) -> Option<OrbisCommand> {
    match cmd {
        OrbisCommand::Play
        | OrbisCommand::Pause
        | OrbisCommand::TogglePlay
        | OrbisCommand::Next
        | OrbisCommand::Prev
        | OrbisCommand::Seek { .. }
        | OrbisCommand::SetMute { .. }
        | OrbisCommand::ApplyGearProfile { .. }
        | OrbisCommand::QueryLens { .. }
        | OrbisCommand::SwitchDeck { .. }
        | OrbisCommand::ResetDeckSafe
        | OrbisCommand::GetSnapshot
        | OrbisCommand::GetLedger
        | OrbisCommand::GetMeter => Some(cmd),
        OrbisCommand::SetVolume { .. }
        | OrbisCommand::AiSetVolume { .. }
        | OrbisCommand::PlayTrack { .. }
        | OrbisCommand::StartOrbitRadio { .. }
        | OrbisCommand::Search { .. }
        | OrbisCommand::ApplyDsp { .. } => Some(guard_ai_command(cmd)),
        _ => None,
    }
}

/// Clamps/hardens individual commands (used by `guard_ai_command_strict` and MCP tools).
pub fn guard_ai_command(cmd: OrbisCommand) -> OrbisCommand {
    match cmd {
        OrbisCommand::PlayTrack { track_id, .. } => {
            OrbisCommand::PlayTrack { track_id, policy: PlaybackPolicy::EnqueueNext }
        }
        OrbisCommand::StartOrbitRadio { seed_track_id, limit, .. } => OrbisCommand::StartOrbitRadio {
            seed_track_id,
            limit: limit.clamp(1, 25),
            policy: PlaybackPolicy::EnqueueNext,
        },
        OrbisCommand::Search { query, limit } => {
            OrbisCommand::Search { query, limit: if limit == 0 { 25 } else { limit.min(25) } }
        }
        OrbisCommand::StageTagEdits { mut patches, .. } => {
            patches.truncate(64);
            OrbisCommand::StageTagEdits { patches, dry_run: true }
        }
        // Raise capped at +10 per command and never unmutes (enforced in the core).
        OrbisCommand::SetVolume { volume } | OrbisCommand::AiSetVolume { volume } => {
            OrbisCommand::AiSetVolume { volume: volume.min(100) }
        }
        OrbisCommand::ApplyDsp { mut config } => {
            // Same rule the core applies; one place so the two can't drift.
            enforce_safe_headroom(&mut config);
            OrbisCommand::ApplyDsp { config }
        }
        other => other,
    }
}
