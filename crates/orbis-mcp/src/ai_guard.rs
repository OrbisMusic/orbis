use orbis_types::{MAX_PEQ_BANDS, OrbisCommand, PlaybackPolicy};

pub fn extract_json_object(raw: &str) -> &str {
    raw.find('{')
        .and_then(|s| raw.rfind('}').filter(|&e| e >= s).map(|e| &raw[s..=e]))
        .unwrap_or(raw)
}

/// Strict allowlist for autonomous LLM-emitted commands — blocks destructive/host-mutating variants
/// (`ApplyGeneratedDeck`, `LoadIr`, `IngestTracks`, `StageTagEdits`, `SetQueue`, `SelectTarget`, `SwitchOutput`, `SetVolumeMode`, `SetCuration`, `SwitchEdition`).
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
        OrbisCommand::SetVolume { volume } => Some(OrbisCommand::SetVolume { volume: volume.min(100) }),
        OrbisCommand::PlayTrack { .. }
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
        OrbisCommand::ApplyDsp { mut config } => {
            config.bands.truncate(MAX_PEQ_BANDS);
            let mut sum_boost = 0.0_f64;
            for b in &mut config.bands {
                *b = b.clamped();
                if b.enabled && b.gain_db > 0.0 {
                    sum_boost += b.gain_db;
                }
            }
            let min_headroom = if sum_boost > 0.0 { -(sum_boost + 0.5).min(24.0) } else { 0.0 };
            let pre = if config.preamp_db.is_finite() { config.preamp_db } else { 0.0 };
            config.preamp_db = pre.clamp(-24.0, 0.0).min(min_headroom);
            OrbisCommand::ApplyDsp { config }
        }
        other => other,
    }
}
