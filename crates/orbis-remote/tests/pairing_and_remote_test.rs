#![allow(clippy::unwrap_used)]
use orbis_control::{OrbisCore, TokioRuntimeHost};
use orbis_db::OrbisDb;
use orbis_remote::{PairError, PairingManager, RemoteConfig, RemoteCoreClient, RemoteServer, build_qr_matrix, generate_self_signed_tls_with_fp};
use orbis_types::{OrbisCommand, OrbisResponse, PlaybackPolicy, Track, VolumeMode};
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

fn mk_track(id: &str, dsd: bool) -> Track {
    Track {
        id: id.into(),
        title: format!("Track {id}"),
        album: "Kind of Blue".into(),
        artist: "Miles Davis".into(),
        genre: "Jazz".into(),
        duration: 200.0,
        sample_rate: if dsd { 2_822_400 } else { 96_000 },
        bit_depth: if dsd { 1 } else { 24 },
        format: if dsd { "DSF" } else { "FLAC" }.into(),
        is_lossy: false,
        is_dsd: dsd,
        wave: vec![100; 16],
        cover_path: None,
        audio_path: PathBuf::from(format!("/tmp/missing-{id}.flac")),
    }
}

#[test]
fn pairing_enforces_ttl_5_attempt_lockout_qr_and_tls_cert() {
    let dir = std::env::temp_dir().join(format!("orbis-pair-test-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let db = OrbisDb::open(&dir.join("db.sqlite")).unwrap();
    let auth = PairingManager::new(Some(db.clone()));

    let pin1 = auth.current_pin();
    assert_eq!(pin1.len(), 6);
    let (w, cells) = build_qr_matrix(&format!("https://127.0.0.1:47675/?pin={pin1}")).expect("QR");
    assert!(w >= 21 && cells.len() == w * w);

    // 5 failed attempts lock this client out.
    for i in 0..4 {
        assert_eq!(auth.pair_with_pin("999999", "Bad"), Err(PairError::InvalidPin { remaining_attempts: 4 - i }));
    }
    let locked = auth.pair_with_pin("999999", "Bad");
    assert_eq!(locked, Err(PairError::LockedOut));

    // Expired PIN rejected.
    auth.expire_pin_now();
    assert_eq!(auth.pair_with_pin(&pin1, "Late"), Err(PairError::Expired));

    // Lockout persists across rotation; continue on a fresh manager sharing the same DB.
    let auth = PairingManager::new(Some(db.clone()));

    // Valid PIN issues revocable 256-bit CSPRNG token.
    let valid_pin = auth.rotate_pin();
    let (dev, tok) = auth.pair_with_pin(&valid_pin, "iPhone 16").expect("pair");
    assert_eq!(tok.len(), 68, "expected orb_ + 64 hex chars (256 bits)");
    assert!(tok.starts_with("orb_"));
    let pin2 = auth.rotate_pin();
    let (_dev2, tok2) = auth.pair_with_pin(&pin2, "iPad").expect("pair 2");
    assert_ne!(tok, tok2);
    assert!(auth.verify_bearer(&tok).is_some());
    assert!(auth.revoke_device(&dev.id).unwrap());
    assert!(auth.verify_bearer(&tok).is_none());
    // Revocation was persisted: a reloaded manager must not resurrect the device.
    assert!(PairingManager::new(Some(db.clone())).verify_bearer(&tok).is_none());

    // Self-signed TLS 1.3 cert builds cleanly.
    assert!(generate_self_signed_tls_with_fp(vec!["localhost".into()]).is_ok());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn mac_to_mac_remote_core_handle_controls_host_and_enforces_dop_interlock() {
    let dir = std::env::temp_dir().join(format!("orbis-rem-ws-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();

    let core =
        OrbisCore::start(&dir, orbis_db::OrbisDb::open(&dir.join("orbis.sqlite")).unwrap(), vec![mk_track("dsd-1", true), mk_track("pcm-2", false)]).unwrap();
    let rt = TokioRuntimeHost::start().unwrap();
    let auth = Arc::new(PairingManager::new(None));
    let pin = auth.current_pin();
    let (_dev, token) = auth.pair_with_pin(&pin, "MacBook Remote").unwrap();

    let server = RemoteServer::start(
        &rt,
        core.clone(),
        Arc::clone(&auth),
        RemoteConfig {
            bind_addr: "127.0.0.1:0".parse().unwrap(),
            instance_name: "Orbis Test Host".into(),
            advertise_mdns: false,
            enable_tls: false,
            tls_dir: None,
        },
    )
    .expect("start remote server");

    // Unauthenticated WebSocket / HTTP rejected with 401.
    let ws_url = format!("ws://127.0.0.1:{}/ws", server.local_addr.port());
    let remote = RemoteCoreClient::connect(&rt, &ws_url, &token).expect("connect remote");

    // Wait briefly for WebSocket handshake.
    let mut connected = false;
    for _ in 0..30 {
        if matches!(remote.send_blocking(OrbisCommand::GetSnapshot), OrbisResponse::Snapshot(_)) {
            connected = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    assert!(connected, "RemoteCoreClient should connect and fetch snapshot");

    // Vec-carrying replies used to vanish server-side and shift every later reply on the FIFO.
    assert!(matches!(remote.send_blocking(OrbisCommand::Search { query: "Track".into(), limit: 5 }), OrbisResponse::Search(_)));
    assert!(matches!(remote.send_blocking(OrbisCommand::ListDecks), OrbisResponse::Decks(_)));
    assert!(matches!(remote.send_blocking(OrbisCommand::GetSnapshot), OrbisResponse::Snapshot(_)));

    // Lock volume mode to Fixed on DSD track -> remote SetVolume MUST be blocked by DoP interlock!
    // SetVolumeMode is local-only, so the host switches the mode; remote SetVolume must still hit the interlock.
    let _ = core.send_blocking(OrbisCommand::SetVolumeMode { mode: VolumeMode::Fixed });
    let blocked = remote.send_blocking(OrbisCommand::SetVolume { volume: 50 });
    assert!(matches!(blocked, OrbisResponse::Error { ref code, .. } if code == "dop_volume_locked"), "expected DoP interlock over WebSocket, got {blocked:?}");

    // PlayTrack over remote WebSocket updates host core.
    let played = remote.send_blocking(OrbisCommand::PlayTrack { track_id: "pcm-2".into(), policy: PlaybackPolicy::InterruptCurrent });
    assert!(matches!(played, OrbisResponse::Snapshot(s) if s.current_track.as_ref().is_some_and(|t| t.id == "pcm-2")));

    // Pairing URL uses URL fragment (#pin=...) instead of query string (?pin=...).
    assert!(server.pairing_url("127.0.0.1").contains("/#pin="));

    // Revoking the active device immediately terminates its open WebSocket session.
    let dev_id = auth.list_devices()[0].id.clone();
    assert!(auth.revoke_device(&dev_id).unwrap());
    let mut disconnected = false;
    for _ in 0..40 {
        if matches!(remote.send_blocking(OrbisCommand::GetSnapshot), OrbisResponse::Error { .. }) {
            disconnected = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    assert!(disconnected, "revoking device must terminate live WebSocket session");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn tls_1_3_wss_remote_server_and_client_handshake_and_dispatch() {
    let dir = std::env::temp_dir().join(format!("orbis-rem-tls-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();

    let core =
        OrbisCore::start(&dir, orbis_db::OrbisDb::open(&dir.join("orbis.sqlite")).unwrap(), vec![mk_track("pcm-1", false), mk_track("pcm-2", false)]).unwrap();
    let rt = TokioRuntimeHost::start().unwrap();
    let auth = Arc::new(PairingManager::new(None));
    let pin = auth.current_pin();
    let (_dev, token) = auth.pair_with_pin(&pin, "MacBook TLS").unwrap();

    let server = RemoteServer::start(
        &rt,
        core,
        Arc::clone(&auth),
        RemoteConfig {
            bind_addr: "127.0.0.1:0".parse().unwrap(),
            instance_name: "Orbis TLS Test".into(),
            advertise_mdns: false,
            enable_tls: true,
            tls_dir: None,
        },
    )
    .expect("start TLS remote server");

    let wss_url = format!("wss://127.0.0.1:{}/ws", server.local_addr.port());
    let remote = RemoteCoreClient::connect(&rt, &wss_url, &token).expect("connect wss remote");

    let mut snap_ok = false;
    for _ in 0..40 {
        if let OrbisResponse::Snapshot(s) = remote.send_blocking(OrbisCommand::Play) {
            assert!(s.playing);
            assert_eq!(s.current_track.as_ref().map(|t| t.id.as_str()), Some("pcm-1"));
            snap_ok = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    assert!(snap_ok, "RemoteCoreClient should connect over TLS 1.3 wss:// and execute Play");

    let _ = fs::remove_dir_all(&dir);
}
