use orbis_control::{GearProfileStore, OrbisCore, TokioRuntimeHost, UdsClient, UdsDaemon, enforce_safe_headroom, parse_slash_command};
use orbis_types::{DspConfig, OrbisCommand, OrbisResponse, PeqBand, PlaybackPolicy, Track, VolumeMode};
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

    // Positive / NaN preamp_db must be clamped to <= 0.0 dB even with zero EQ bands.
    let mut zero_bands_pos = DspConfig { preamp_db: 12.0, ..Default::default() };
    enforce_safe_headroom(&mut zero_bands_pos);
    assert!(zero_bands_pos.preamp_db <= 0.0);
    let mut zero_bands_nan = DspConfig { preamp_db: f64::NAN, ..Default::default() };
    enforce_safe_headroom(&mut zero_bands_nan);
    assert!(zero_bands_nan.preamp_db.is_finite() && zero_bands_nan.preamp_db <= 0.0);

    // Peak-curve headroom preserves curated headphone catalog preamp instead of over-attenuating disjoint bands.
    for id in ["hd650", "lcd2c"] {
        let preset = orbis_dsp::builtin_headphone_catalog().into_iter().find(|p| p.id == id).expect("preset");
        let mut cfg = preset.to_dsp_config();
        let expected = cfg.preamp_db;
        enforce_safe_headroom(&mut cfg);
        assert!((cfg.preamp_db - expected).abs() < 0.25, "{id}: expected ~{expected}, got {}", cfg.preamp_db);
    }
    // Resetting speaker trim recovers clean 0.0 dB required headroom when EQ is flat.
    let mut spk_only = DspConfig::default();
    spk_only.speaker.trim_l_db = 3.0;
    enforce_safe_headroom(&mut spk_only);
    assert!(spk_only.preamp_db <= -3.5);
    spk_only.speaker = Default::default();
    assert_eq!(orbis_control::required_headroom_db(&spk_only), 0.0);
}

fn write_silent_wav(path: &std::path::Path) {
    let sample_rate: u32 = 48_000;
    let frames: usize = 48_000;
    let data_bytes = (frames * 4) as u32;
    let mut b = Vec::with_capacity(44 + data_bytes as usize);
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + data_bytes).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16_u32.to_le_bytes());
    b.extend_from_slice(&1_u16.to_le_bytes());
    b.extend_from_slice(&2_u16.to_le_bytes());
    b.extend_from_slice(&sample_rate.to_le_bytes());
    b.extend_from_slice(&(sample_rate * 4).to_le_bytes());
    b.extend_from_slice(&4_u16.to_le_bytes());
    b.extend_from_slice(&16_u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&data_bytes.to_le_bytes());
    b.resize(44 + data_bytes as usize, 0);
    fs::write(path, b).expect("write wav");
}

#[test]
fn uds_socket_enforces_0600_and_enqueue_next_protects_active_playback() {
    let dir = std::env::temp_dir().join(format!("orbis-ctrl-test-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();

    let wav1 = dir.join("t1.wav");
    write_silent_wav(&wav1);
    let mut t1 = mk_track("t1");
    t1.audio_path = wav1;
    let core = OrbisCore::start(&dir, vec![t1, mk_track("t2")]).expect("start core");
    let rt = TokioRuntimeHost::start().expect("start tokio");
    let sock = dir.join("orbis.sock");
    let _daemon = UdsDaemon::start(&rt, core.clone(), &sock).expect("start uds");

    let mode = fs::metadata(&sock).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600, "orbis.sock MUST be owner-only 0600");

    let client = UdsClient::new(&sock);
    let play_resp = client.send(&OrbisCommand::Play).expect("play");
    assert!(matches!(play_resp, OrbisResponse::Snapshot(ref s) if s.playing && s.current_track.as_ref().map(|t| t.id.as_str()) == Some("t1")));

    // Calling PlayTrack with default EnqueueNext while Playing must NOT interrupt t1.
    let resp = client.send(&OrbisCommand::PlayTrack { track_id: "t2".into(), policy: PlaybackPolicy::EnqueueNext }).expect("enqueue next");
    match resp {
        OrbisResponse::Snapshot(s) => {
            assert_eq!(s.slot, 0, "active playing track must not be interrupted");
            assert_eq!(s.upcoming[0], "t2");
        }
        other => panic!("unexpected: {other:?}"),
    }

    // Extreme PEQ boost gets clamped + negative preamp applied automatically.
    let dsp_resp = client
        .send(&OrbisCommand::ApplyDsp {
            config: DspConfig {
                preamp_db: 0.0,
                bands: vec![PeqBand::peaking(100.0, 99.0, 1.0, true)],
                crossfeed_enabled: false,
                dither_24bit: true,
                preset_name: "Unsafe".into(),
                ..Default::default()
            },
        })
        .expect("apply dsp");
    if let OrbisResponse::Snapshot(s) = dsp_resp {
        assert_eq!(s.dsp.bands[0].gain_db, 15.0);
        assert!(s.dsp.preamp_db <= -15.5);
    } else {
        panic!("expected snapshot");
    }

    // DoP interlock blocks non-identity DSP, software mute, and PCM preview on DSD + Fixed mode.
    let mut dsd_tr = mk_track("dsd-lock");
    dsd_tr.is_dsd = true;
    dsd_tr.format = "DSF".into();
    let _ = client.send(&OrbisCommand::IngestTracks { tracks: vec![dsd_tr], append_to_queue: true }).unwrap();
    let _ = client.send(&OrbisCommand::PlayTrack { track_id: "dsd-lock".into(), policy: PlaybackPolicy::InterruptCurrent }).unwrap();
    let _ = client.send(&OrbisCommand::SetVolumeMode { mode: VolumeMode::Fixed }).unwrap();
    let mute_blocked = client.send(&OrbisCommand::SetMute { muted: true }).unwrap();
    assert!(matches!(mute_blocked, OrbisResponse::Error { ref code, .. } if code == "dop_volume_locked"));
    let dsp_blocked = client.send(&OrbisCommand::ApplyDsp { config: DspConfig::warm_late_night() }).unwrap();
    assert!(matches!(dsp_blocked, OrbisResponse::Error { ref code, .. } if code == "dop_dsp_locked"));
    let preview_dir = dir.join("preview-cache");
    fs::create_dir_all(&preview_dir).unwrap();
    let preview_wav = preview_dir.join("preview.wav");
    write_silent_wav(&preview_wav);
    let prev_blocked = client.send(&OrbisCommand::PreviewFile { path: preview_wav.display().to_string() }).unwrap();
    assert!(matches!(prev_blocked, OrbisResponse::Error { ref code, .. } if code == "dop_preview_locked"));

    // Switch back to Dsp64Bit: PreviewFile rejects paths outside preview-cache, isolates queue/elapsed, and IngestTracks keeps queue untouched.
    let _ = client.send(&OrbisCommand::SetVolumeMode { mode: VolumeMode::Dsp64Bit }).unwrap();
    let outside_err = client.send(&OrbisCommand::PreviewFile { path: dir.join("t1.wav").display().to_string() }).unwrap();
    assert!(matches!(outside_err, OrbisResponse::Error { ref code, .. } if code == "invalid_preview_path"));
    let before = match client.send(&OrbisCommand::GetSnapshot).unwrap() {
        OrbisResponse::Snapshot(s) => s,
        other => panic!("unexpected: {other:?}"),
    };
    let prev_ok = client.send(&OrbisCommand::PreviewFile { path: preview_wav.display().to_string() }).unwrap();
    assert!(
        matches!(prev_ok, OrbisResponse::Snapshot(ref s) if s.preview_active && !s.playing && (s.queue_rev, s.queue_len) == (before.queue_rev, before.queue_len))
    );
    let stop_ok = client.send(&OrbisCommand::StopPreview).unwrap();
    assert!(
        matches!(stop_ok, OrbisResponse::Snapshot(ref s) if !s.preview_active && !s.playing && (s.queue_rev, s.queue_len) == (before.queue_rev, before.queue_len))
    );
    let _ = client.send(&OrbisCommand::IngestTracks { tracks: vec![mk_track("dl-only")], append_to_queue: false }).unwrap();
    let after = match client.send(&OrbisCommand::GetSnapshot).unwrap() {
        OrbisResponse::Snapshot(s) => s,
        other => panic!("unexpected: {other:?}"),
    };
    assert_eq!((after.queue_rev, after.queue_len), (before.queue_rev, before.queue_len), "append_to_queue=false must not mutate active queue");

    // GetTracks returns known tracks in the asked order and skips unknown ids (phone "Up next" list).
    match client.send(&OrbisCommand::GetTracks { track_ids: vec!["dl-only".into(), "missing".into(), "dsd-lock".into()] }).unwrap() {
        OrbisResponse::Tracks(ts) => assert_eq!(ts.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["dl-only", "dsd-lock"]),
        other => panic!("unexpected: {other:?}"),
    }

    // WatchFolders tolerates missing folders (unplugged drives) and an empty list.
    let watch = client.send(&OrbisCommand::WatchFolders { paths: vec![dir.display().to_string(), "/no/such/orbis-dir".into()] }).unwrap();
    assert!(matches!(watch, OrbisResponse::Ok { .. }), "unexpected: {watch:?}");
    let none = client.send(&OrbisCommand::WatchFolders { paths: Vec::new() }).unwrap();
    assert!(matches!(none, OrbisResponse::Ok { .. }), "unexpected: {none:?}");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn uds_refuses_live_socket_takeover_and_pushes_events_to_attached_handle() {
    let dir = std::env::temp_dir().join(format!("orbis-ctrl-uds2-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let core = OrbisCore::start(&dir, vec![mk_track("t1")]).expect("start core");
    let rt = TokioRuntimeHost::start().expect("start tokio");
    let sock = dir.join("orbis.sock");
    let daemon = UdsDaemon::start(&rt, core.clone(), &sock).expect("start uds");

    // A second instance must not unlink the live socket.
    assert!(UdsDaemon::start(&rt, core.clone(), &sock).is_err());
    assert!(UdsClient::new(&sock).send(&OrbisCommand::GetSnapshot).is_ok(), "first daemon must stay reachable");

    // Attached handle (orbis mcp) receives daemon-pushed events.
    let handle = orbis_control::connect_uds_handle(&rt, &sock).expect("attach");
    let events = handle.subscribe_events();
    std::thread::sleep(std::time::Duration::from_millis(100));
    let _ = handle.send_blocking(OrbisCommand::SetMute { muted: true });
    let got = rt.block_on(async { tokio::time::timeout(std::time::Duration::from_secs(3), events.recv()).await });
    assert!(matches!(got, Ok(Ok(_))), "attached handle must receive pushed CoreEvents, got {got:?}");

    drop(daemon);
    assert!(!sock.exists(), "dropping the owner removes its own socket");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn ai_volume_steps_up_at_most_ten_keeps_mute_and_uds_replies_to_list_commands() {
    let dir = std::env::temp_dir().join(format!("orbis-ctrl-aivol-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let core = OrbisCore::start(&dir, vec![mk_track("t1")]).expect("start core");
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
    let no_genre = Track { genre: String::new(), ..mk_track("t2") };
    let core = OrbisCore::start(&dir, vec![mk_track("t1"), no_genre, mk_track("t3")]).expect("start core");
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
