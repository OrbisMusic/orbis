#![allow(clippy::unwrap_used)]
use axum::Router;
use axum::http::StatusCode;
use axum::routing::post;
use orbis_control::OrbisCore;
use orbis_mcp::ai_api_stream::call_api_stream;
use orbis_mcp::ai_engine::{DetectedCli, test_connection_sync};
use orbis_mcp::ai_models::fetch_api_models_sync;
use orbis_mcp::metadata_gen::generate_album_tracks;
use orbis_mcp::updater::{UpdateInfo, download_and_install_update, swap_app_dir_atomic};
use orbis_mcp::voice_ptt::{PttBackend, VoicePttController};
use orbis_mcp::{Error, OrbisMcpServer, serve_http_mcp_with_token};
use orbis_types::{AiApiProvider, AiCliKind, AiEngineConfig, AiEngineMode, AlbumMetadata, AudioTargetInfo, Track};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

fn serve_http_replies(replies: Vec<&'static [u8]>) -> SocketAddr {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        for reply in replies {
            if let Ok((mut sock, _)) = listener.accept() {
                let mut buf = [0_u8; 4096];
                let mut total = 0;
                while total < buf.len() {
                    match sock.read(&mut buf[total..]) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => {
                            total += n;
                            if buf[..total].windows(4).any(|w| w == b"\r\n\r\n") {
                                break;
                            }
                        }
                    }
                }
                let _ = sock.write_all(reply);
                let _ = sock.flush();
            }
        }
    });
    addr
}

fn custom_api_cfg(endpoint: String) -> AiEngineConfig {
    AiEngineConfig { mode: AiEngineMode::Api, api_provider: AiApiProvider::Custom, api_endpoint: endpoint, ..Default::default() }
}

async fn stream_err(provider: AiApiProvider, endpoint: &str, key: Option<&str>) -> Error {
    call_api_stream(provider, endpoint, "m", key, "s", "u", Duration::from_secs(2), |_| {}).await.unwrap_err()
}

fn sample_track(id: &str) -> Track {
    Track {
        id: id.into(),
        title: "Track 1".into(),
        album: "Album".into(),
        artist: "Artist".into(),
        genre: "Jazz".into(),
        duration: 120.0,
        sample_rate: 44_100,
        bit_depth: 16,
        format: "FLAC".into(),
        is_lossy: false,
        is_dsd: false,
        wave: Vec::new(),
        cover_path: None,
        audio_path: PathBuf::from("t1.flac"),
    }
}

#[test]
fn ai_engine_cli_and_http_probe_error_variants() {
    let cli_cfg = AiEngineConfig { mode: AiEngineMode::Cli, ..Default::default() };
    let missing_bin = vec![DetectedCli { kind: AiCliKind::ClaudeCode, installed: true, binary_path: None, version: None }];
    assert!(matches!(test_connection_sync(&cli_cfg, &missing_bin), Err(Error::CliNotFound("Claude Code"))));

    let silent_bin = vec![DetectedCli { kind: AiCliKind::ClaudeCode, installed: true, binary_path: Some(PathBuf::from("/usr/bin/false")), version: None }];
    assert!(matches!(test_connection_sync(&cli_cfg, &silent_bin), Err(Error::CliSilent("Claude Code"))));

    let addr_401 = serve_http_replies(vec![b"HTTP/1.1 401 Unauthorized\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"]);
    assert!(matches!(test_connection_sync(&custom_api_cfg(format!("http://{addr_401}/v1")), &[]), Err(Error::KeyRejected { status: 401, .. })));

    let addr_500 = serve_http_replies(vec![b"HTTP/1.1 500 Internal Server Error\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"]);
    assert!(matches!(test_connection_sync(&custom_api_cfg(format!("http://{addr_500}/v1")), &[]), Err(Error::ProbeStatus { status: 500, .. })));

    let models_addr = serve_http_replies(vec![
        b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}",
        b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}",
    ]);
    assert!(matches!(fetch_api_models_sync(AiApiProvider::Custom, &format!("http://{models_addr}/v1")), Err(Error::NoModels(_))));
}

#[tokio::test]
async fn api_stream_and_metadata_error_variants() {
    let err = stream_err(AiApiProvider::Anthropic, "https://api.anthropic.com/v1/messages", None).await;
    assert!(matches!(err, Error::MissingAnthropicKey));

    let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let closed_addr = closed.local_addr().unwrap();
    drop(closed);
    let err = stream_err(AiApiProvider::Custom, &format!("http://{closed_addr}/v1/chat/completions"), None).await;
    assert!(matches!(err, Error::Network(_)));

    let drop_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let drop_addr = drop_listener.local_addr().unwrap();
    tokio::spawn(async move {
        if let Ok((mut sock, _)) = drop_listener.accept().await {
            let mut buf = [0_u8; 4096];
            let _ = sock.read(&mut buf).await;
            let _ = sock.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\nConnection: close\r\n\r\ndata: ").await;
            let _ = sock.flush().await;
        }
    });
    let err = stream_err(AiApiProvider::Custom, &format!("http://{drop_addr}/v1/chat/completions"), None).await;
    assert!(matches!(err, Error::Stream(_)));

    let app = Router::new()
        .route("/status-502", post(|| async { (StatusCode::BAD_GATEWAY, r#"{"error":{"message":"down"}}"#) }))
        .route("/bad-json", post(|| async { (StatusCode::OK, "not json") }))
        .route("/empty-text", post(|| async { (StatusCode::OK, "{}") }))
        .route("/bad-track-json", post(|| async { (StatusCode::OK, r#"{"choices":[{"message":{"content":"not json"}}]}"#) }));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    let err = stream_err(AiApiProvider::Custom, &format!("http://{addr}/status-502"), None).await;
    assert!(matches!(err, Error::ApiStatus { status: 502, .. }));

    let err = stream_err(AiApiProvider::Custom, &format!("http://{addr}/bad-json"), None).await;
    assert!(matches!(err, Error::InvalidApiResponse(_)));

    let err = stream_err(AiApiProvider::Custom, &format!("http://{addr}/empty-text"), None).await;
    assert!(matches!(err, Error::EmptyText(_)));

    let track = sample_track("t1");
    let lyrics = HashMap::from([("t1".to_string(), ("[00:01.00] hi".to_string(), "Local .lrc".to_string()))]);
    let album = AlbumMetadata::default();

    let err = generate_album_tracks(&custom_api_cfg(format!("http://{addr}/bad-json")), &[], &album, std::slice::from_ref(&track), &lyrics).await.unwrap_err();
    assert!(matches!(&err, Error::Backend { source, .. } if matches!(source.as_ref(), Error::InvalidApiJson(_))));

    let err = generate_album_tracks(&custom_api_cfg(format!("http://{addr}/bad-track-json")), &[], &album, &[track], &lyrics).await.unwrap_err();
    assert!(matches!(err, Error::ParseMetadata { what: "track metadata", .. }));
}

#[tokio::test]
async fn updater_voice_and_http_bind_error_variants() {
    let info = UpdateInfo {
        version: "99.0.0".into(),
        notes: String::new(),
        html_url: String::new(),
        asset_name: Some("Orbis.zip".into()),
        asset_url: Some("https://evil.example/Orbis.zip".into()),
    };
    assert!(matches!(download_and_install_update(&info).await, Err(Error::UntrustedHost)));

    let ctrl = VoicePttController { backend: PttBackend::LocalWhisperHttp("https://evil.example/inference".into()) };
    assert!(matches!(ctrl.transcribe_wav_local(Vec::new(), &AudioTargetInfo::default()).await, Err(Error::WhisperNotLocal)));

    let dir = std::env::temp_dir().join(format!("orbis-mcp-err-gaps-io-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let core = OrbisCore::start(&dir, orbis_db::OrbisDb::open(&dir.join("orbis.sqlite")).unwrap(), Vec::new()).unwrap();
    let held = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = held.local_addr().unwrap();
    let err = serve_http_mcp_with_token(OrbisMcpServer::new(core), addr, "x".repeat(32)).await.unwrap_err();
    assert!(matches!(err, Error::Io(_)));
    drop(held);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn updater_swap_covers_invalid_bundle_name_and_cannot_replace() {
    assert!(matches!(swap_app_dir_atomic(Path::new("/nonexistent/New.app"), Path::new("/tmp/..")), Err(Error::InvalidBundleName)));

    let dir = std::env::temp_dir().join(format!("orbis-mcp-err-gaps-swap-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let src = dir.join("New.app");
    let dst = dir.join("Old.app");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::create_dir_all(&dst).unwrap();
    let chflags = |flag: &str| assert!(std::process::Command::new("chflags").arg(flag).arg(&dst).status().unwrap().success());
    chflags("uchg");
    let refused = swap_app_dir_atomic(&src, &dst);
    chflags("nouchg");
    assert!(matches!(refused, Err(Error::CannotReplace)));
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2, "the old app stays and no staging folder is left");
    let _ = std::fs::remove_dir_all(&dir);
}
