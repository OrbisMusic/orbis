use super::*;
use crate::{AlbumGraphDetails, FacetBucket, FidelityLedger, LensResult};

#[test]
fn every_response_variant_round_trips_through_json() {
    let ledger = FidelityLedger { stages: Vec::new(), compute_headroom_x: 1.0, clipped_samples: 0 };
    let all = vec![
        OrbisResponse::Ok { message: "ok".into() },
        OrbisResponse::Snapshot(CoreSnapshot {
            playing: true,
            preview_active: false,
            elapsed: 1.5,
            volume: 40,
            volume_mode: VolumeMode::Dsp64Bit,
            muted: false,
            current_track: None,
            slot: 0,
            active_deck: "d".into(),
            dsp: DspConfig::default(),
            ledger: Some(ledger.clone()),
            target: AudioTargetInfo::default(),
            protocol: 2,
            queue_len: 1,
            queue_rev: 3,
            upcoming: Vec::new(),
            remaining_secs: 0.0,
            queue_can_undo: false,
            rejected: 2,
        }),
        OrbisResponse::Ledger(ledger),
        OrbisResponse::Meter(MeterTapSnapshot::default()),
        OrbisResponse::Lens(LensResult::default()),
        OrbisResponse::Search(Vec::new()),
        OrbisResponse::Editions(Vec::new()),
        OrbisResponse::AlbumGraph(AlbumGraphDetails::default()),
        OrbisResponse::Decks(vec!["studio".into()]),
        OrbisResponse::Targets(vec![AudioTargetInfo::default()]),
        OrbisResponse::Bookmarks(Vec::new()),
        OrbisResponse::Tags(vec![FacetBucket { label: "jazz".into(), count: 2 }]),
        OrbisResponse::TrackTags(vec!["x".into()]),
        OrbisResponse::TagPreview { applied: false, diffs: Vec::new() },
        OrbisResponse::AuPlugins(Vec::new()),
        OrbisResponse::AuChain { chain: Default::default(), slots: Vec::new() },
        OrbisResponse::Stored { changed: true },
        OrbisResponse::Scanned { tracks: Vec::new(), done: true, saved: true },
        OrbisResponse::Error { code: "c".into(), message: "m".into() },
    ];
    for resp in all {
        let json = serde_json::to_string(&resp).unwrap_or_else(|e| panic!("serialize {resp:?}: {e}"));
        let back: OrbisResponse = serde_json::from_str(&json).unwrap_or_else(|e| panic!("deserialize {json}: {e}"));
        assert_eq!(back, resp);
    }
}

#[test]
fn store_commands_round_trip_through_json() {
    let all = [
        OrbisCommand::Store(crate::StoreWrite::Session(Box::default())),
        OrbisCommand::Store(crate::StoreWrite::DeleteUserTag("x".into())),
        OrbisCommand::Store(crate::StoreWrite::TrackTag { track: "t".into(), tag: "x".into(), on: true }),
    ];
    for cmd in all {
        let json = serde_json::to_string(&cmd).unwrap_or_else(|e| panic!("serialize {cmd:?}: {e}"));
        let back: OrbisCommand = serde_json::from_str(&json).unwrap_or_else(|e| panic!("deserialize {json}: {e}"));
        assert_eq!(back, cmd);
    }
}
