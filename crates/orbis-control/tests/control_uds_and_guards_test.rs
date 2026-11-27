use orbis_control::{
    GearProfileStore, OrbisCore, TokioRuntimeHost, UdsClient, UdsDaemon, parse_slash_command,
};
use orbis_types::{DspConfig, OrbisCommand, OrbisResponse, PeqBand, PlaybackPolicy, Track};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;

fn mk_track(id: &str) -> Track {
    Track {
        id: id.into(),
        title: format!("Track {id}"),
        album: "Album".into(),
        artist: "Artist".into(),
        genre: "Jazz".into(),
        duration: 180.0,
        sample_rate: 48_000,
        bit_depth: 24,
        format: "FLAC".into(),
        is_lossy: false,
        is_dsd: false,
        wave: vec![],
        cover_path: None,
        audio_path: PathBuf::from(format!("/tmp/nonexistent-{id}.flac")),
    }
}

#[test]
fn slash_parser_and_gear_anti_clip_work_deterministically() {
    let lens = parse_slash_command("/lens +Jazz -MP3 +LRA>=12").expect("parse lens");
    match lens {
        OrbisCommand::QueryLens { criteria } => {
            assert_eq!(criteria.include_genres, vec!["Jazz"]);
            assert_eq!(criteria.exclude_formats, vec!["MP3"]);
            assert_eq!(criteria.min_lra, Some(12.0));
        }
        other => panic!("unexpected: {other:?}"),
    }
    let peq = parse_slash_command("/peq 1000 18 1.5").expect("parse peq");
    match peq {
        OrbisCommand::ApplyDsp { config } => {
            assert_eq!(config.bands[0].gain_db, 15.0, "must clamp AI/user boost to +15dB");
            assert!(config.preamp_db <= -15.5, "preamp must offset boost");
        }
        other => panic!("unexpected: {other:?}"),
    }
    let store = GearProfileStore::new();
    let hd650 = store.get("hd650-harman").expect("hd650 preset");
    assert!(hd650.dsp.preamp_db <= -5.0);
}

#[test]
fn uds_socket_enforces_0600_and_enqueue_next_protects_active_playback() {
    let dir = std::env::temp_dir().join(format!("orbis-ctrl-test-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();

    let core = OrbisCore::start(&dir, vec![mk_track("t1"), mk_track("t2")]).expect("start core");
    let rt = TokioRuntimeHost::start().expect("start tokio");
    let sock = dir.join("orbis.sock");
    let _daemon = UdsDaemon::start(&rt, core.clone(), &sock).expect("start uds");

    let mode = fs::metadata(&sock).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600, "orbis.sock MUST be owner-only 0600");

    let client = UdsClient::new(&sock);
    let play_resp = client.send(&OrbisCommand::Play).expect("play");
    assert!(matches!(play_resp, OrbisResponse::Snapshot(ref s) if s.playing && s.current_track.as_ref().map(|t| t.id.as_str()) == Some("t1")));

    // Calling PlayTrack with default EnqueueNext while Playing must NOT interrupt t1.
    let resp = client.send(&OrbisCommand::PlayTrack {
        track_id: "t2".into(),
        policy: PlaybackPolicy::EnqueueNext,
    }).expect("enqueue next");
    match resp {
        OrbisResponse::Snapshot(s) => {
            assert_eq!(s.slot, 0, "active playing track must not be interrupted");
            assert_eq!(s.queue_ids[1], "t2");
        }
        other => panic!("unexpected: {other:?}"),
    }

    // Extreme PEQ boost gets clamped + negative preamp applied automatically.
    let dsp_resp = client.send(&OrbisCommand::ApplyDsp {
        config: DspConfig {
            preamp_db: 0.0,
            bands: vec![PeqBand { freq_hz: 100.0, gain_db: 99.0, q: 1.0, enabled: true }],
            crossfeed_enabled: false,
            dither_24bit: true,
            preset_name: "Unsafe".into(),
        },
    }).expect("apply dsp");
    if let OrbisResponse::Snapshot(s) = dsp_resp {
        assert_eq!(s.dsp.bands[0].gain_db, 15.0);
        assert!(s.dsp.preamp_db <= -15.5);
    } else {
        panic!("expected snapshot");
    }

    let _ = fs::remove_dir_all(&dir);
}
