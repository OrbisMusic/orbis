use super::mk_track;
use orbis_control::{OrbisCore, TokioRuntimeHost, UdsClient, UdsDaemon};
use orbis_types::{OrbisCommand, OrbisResponse, PlaybackPolicy, Track};
use std::fs;

#[test]
fn ai_volume_steps_up_at_most_ten_keeps_mute_and_uds_replies_to_list_commands() {
    let dir = std::env::temp_dir().join(format!("orbis-ctrl-aivol-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let core = OrbisCore::start(&dir, orbis_db::OrbisDb::open(&dir.join("orbis.sqlite")).unwrap(), vec![mk_track("t1")]).expect("start core");
    let vol = |r: OrbisResponse| match r {
        OrbisResponse::Snapshot(s) => (s.volume, s.muted),
        other => panic!("unexpected: {other:?}"),
    };

    assert_eq!(vol(core.send_blocking(OrbisCommand::SetVolume { volume: 50 })), (50, false));
    let _ = core.send_blocking(OrbisCommand::SetMute { muted: true });
    assert_eq!(vol(core.send_blocking(OrbisCommand::AiSetVolume { volume: 100 })), (60, true), "AI raise capped at +10, stays muted");
    assert_eq!(vol(core.send_blocking(OrbisCommand::AiSetVolume { volume: 20 })), (20, true), "AI may lower freely");
    assert_eq!(vol(core.send_blocking(OrbisCommand::SetVolume { volume: 90 })), (90, false), "user volume unchanged: no cap, unmutes");

    // Vec-carrying replies used to fail serialization and the UDS client hung until timeout.
    let rt = TokioRuntimeHost::start().expect("start tokio");
    let sock = dir.join("orbis.sock");
    let _daemon = UdsDaemon::start(&rt, core.clone(), &sock).expect("start uds");
    let client = UdsClient::new(&sock);
    assert!(matches!(client.send(&OrbisCommand::Search { query: "Track".into(), limit: 5 }), Ok(OrbisResponse::Search(_))));
    assert!(matches!(client.send(&OrbisCommand::ListDecks), Ok(OrbisResponse::Decks(_))));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn orbit_fallback_without_seed_genre_errors_and_keeps_queue() {
    let dir = std::env::temp_dir().join(format!("orbis-ctrl-orbit-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let mk_existing = |id: &str, genre: &str| {
        let p = dir.join(format!("{id}.flac"));
        fs::write(&p, b"").unwrap();
        Track { genre: genre.into(), audio_path: p, ..mk_track(id) }
    };
    let core = OrbisCore::start(
        &dir,
        orbis_db::OrbisDb::open(&dir.join("orbis.sqlite")).unwrap(),
        vec![mk_existing("t1", "Jazz"), mk_existing("t2", ""), mk_existing("t3", "Jazz")],
    )
    .expect("start core");
    let orbit =
        |seed: &str| core.send_blocking(OrbisCommand::StartOrbitRadio { seed_track_id: seed.into(), limit: 0, policy: PlaybackPolicy::InterruptCurrent });

    assert!(matches!(orbit("t2"), OrbisResponse::Error { ref code, .. } if code == "orbit_no_seed"));
    let OrbisResponse::Snapshot(s) = core.send_blocking(OrbisCommand::GetSnapshot) else { panic!("snapshot") };
    assert_eq!((s.queue_len, s.slot, s.upcoming.clone()), (3, 0, vec!["t2".to_string(), "t3".into()]), "queue untouched");
    // Unanalysed seed with a genre still falls back to same-genre tracks.
    let OrbisResponse::Snapshot(s) = orbit("t1") else { panic!("snapshot") };
    assert_eq!((s.queue_len, s.current_track.as_ref().map(|t| t.id.as_str())), (1, Some("t3")));
    let _ = fs::remove_dir_all(&dir);
}
