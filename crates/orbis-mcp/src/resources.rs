use crate::Error;
use orbis_control::CoreHandle;
use orbis_types::{CoreEvent, OrbisCommand, OrbisResponse};
use serde_json::{Value, json};
use std::collections::HashSet;

pub const URI_NOW_PLAYING: &str = "orbis://now-playing";
pub const URI_FIDELITY_LEDGER: &str = "orbis://fidelity-ledger";
pub const URI_QUEUE: &str = "orbis://queue";
pub const URI_ACTIVE_DECK: &str = "orbis://active-deck";

pub fn list_resources() -> Vec<Value> {
    vec![
        json!({ "uri": URI_NOW_PLAYING, "name": "Now Playing", "mimeType": "application/json", "description": "Active playback state, track metadata, volume, and DSP status." }),
        json!({ "uri": URI_FIDELITY_LEDGER, "name": "Fidelity Ledger", "mimeType": "application/json", "description": "Auditable stage-by-stage signal path, integrity tier, compute headroom, and clip telemetry." }),
        json!({ "uri": URI_QUEUE, "name": "Active Queue", "mimeType": "application/json", "description": "Current playback queue track IDs and active slot index." }),
        json!({ "uri": URI_ACTIVE_DECK, "name": "Active Chameleon Deck", "mimeType": "application/json", "description": "Currently active Orbis Deck identifier." }),
    ]
}

pub async fn read_resource(core: &CoreHandle, uri: &str) -> crate::Result<Value> {
    match uri {
        URI_NOW_PLAYING => match core.send(OrbisCommand::GetSnapshot).await {
            OrbisResponse::Snapshot(s) => Ok(serde_json::to_value(s).unwrap_or(Value::Null)),
            other => Err(Error::UnexpectedResponse(Box::new(other))),
        },
        URI_FIDELITY_LEDGER => match core.send(OrbisCommand::GetLedger).await {
            OrbisResponse::Ledger(l) => Ok(serde_json::to_value(l).unwrap_or(Value::Null)),
            other => Err(Error::UnexpectedResponse(Box::new(other))),
        },
        URI_QUEUE => match core.send(OrbisCommand::GetSnapshot).await {
            OrbisResponse::Snapshot(s) => Ok(json!({ "slot": s.slot, "len": s.queue_len, "upcoming": s.upcoming })),
            other => Err(Error::UnexpectedResponse(Box::new(other))),
        },
        URI_ACTIVE_DECK => match core.send(OrbisCommand::GetSnapshot).await {
            OrbisResponse::Snapshot(s) => Ok(json!({ "active_deck": s.active_deck })),
            other => Err(Error::UnexpectedResponse(Box::new(other))),
        },
        _ => Err(Error::UnknownResource(uri.to_string())),
    }
}

/// Maps live `CoreEvent` updates into MCP `notifications/resources/updated` notifications
/// for currently subscribed URIs.
pub fn updated_uris_for_event(ev: &CoreEvent, subs: &HashSet<String>) -> Vec<Value> {
    let candidates: &[&str] = match ev {
        CoreEvent::StateChanged(_) => &[URI_NOW_PLAYING, URI_QUEUE],
        CoreEvent::LedgerUpdated(_) => &[URI_FIDELITY_LEDGER],
        CoreEvent::DeckChanged { .. } => &[URI_ACTIVE_DECK],
        _ => &[],
    };
    candidates
        .iter()
        .filter(|&&u| subs.contains(u))
        .map(|&u| {
            json!({
                "jsonrpc": "2.0",
                "method": "notifications/resources/updated",
                "params": { "uri": u }
            })
        })
        .collect()
}
