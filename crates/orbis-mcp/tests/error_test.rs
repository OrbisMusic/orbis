#![allow(clippy::unwrap_used)]
use orbis_control::{OrbisCore, TokioRuntimeHost};
use orbis_mcp::Error;
use orbis_mcp::ai_cli_runner::{call_cli_text, register_mcp_in_cli};
use orbis_mcp::ai_engine::{save_provider_key, test_connection_sync, validate_api_endpoint, validate_api_endpoint_for_provider};
use orbis_mcp::metadata_gen::{AlbumIdentity, generate_album_bundle};
use orbis_mcp::updater::{parse_release_update, swap_app_dir_atomic};
use orbis_mcp::{OrbisMcpServer, read_resource, serve_http_mcp_with_token};
use orbis_types::{AiApiProvider, AiCliKind, AiEngineConfig, AiEngineMode};
use std::collections::HashMap;
use std::path::Path;

#[test]
fn endpoint_checks_keep_their_texts() {
    let err = validate_api_endpoint("not a url").unwrap_err();
    assert!(matches!(err, Error::InvalidEndpoint));
    assert_eq!(err.to_string(), "Invalid API endpoint URL");
    let err = validate_api_endpoint("http://remote.example/v1").unwrap_err();
    assert!(matches!(err, Error::InsecureEndpoint));
    assert_eq!(err.to_string(), "Remote API endpoints must use https://");
    let err = validate_api_endpoint_for_provider(AiApiProvider::Anthropic, "https://evil.example/v1/messages").unwrap_err();
    assert!(matches!(err, Error::ProviderHost { .. }));
    assert_eq!(err.to_string(), "Claude API requires https://api.anthropic.com (use Custom provider for other endpoints)");
}

#[test]
fn ai_engine_setup_errors_keep_their_texts() {
    let err = save_provider_key(AiApiProvider::OpenAi, "   ").unwrap_err();
    assert!(matches!(err, Error::EmptyApiKey));
    assert_eq!(err.to_string(), "API key cannot be empty");
    let cfg = AiEngineConfig { mode: AiEngineMode::Cli, ..Default::default() };
    let err = test_connection_sync(&cfg, &[]).unwrap_err();
    assert!(matches!(err, Error::NoBackend));
    assert_eq!(err.to_string(), "No installed CLI or API key configured");
}

#[test]
fn cli_failures_keep_their_texts() {
    let err = register_mcp_in_cli(AiCliKind::DeepSeek, Path::new("/usr/bin/false"), Path::new("/x/orbis")).unwrap_err();
    assert!(matches!(err, Error::NoMcpRegistration(_)));
    assert_eq!(err.to_string(), "DeepSeek CLI does not expose an automated MCP registration CLI");
    let err = register_mcp_in_cli(AiCliKind::Codex, Path::new("/usr/bin/false"), Path::new("/x/orbis")).unwrap_err();
    assert!(matches!(err, Error::McpRegister { .. }));
    assert_eq!(err.to_string(), "OpenAI Codex MCP register failed: registration failed");
    let missing = Path::new("/nonexistent/orbis-cli-bin");
    let err = register_mcp_in_cli(AiCliKind::Codex, missing, Path::new("/x/orbis")).unwrap_err();
    assert!(matches!(err, Error::Spawn { .. }));
    assert!(err.to_string().starts_with("Failed to start /nonexistent/orbis-cli-bin: "));

    let err = call_cli_text(AiCliKind::ClaudeCode, Path::new("/usr/bin/false"), "hi", None).unwrap_err();
    assert!(matches!(err, Error::CliFailed { .. }));
    assert_eq!(err.to_string(), "Claude Code error: non-zero exit");
    let err = call_cli_text(AiCliKind::ClaudeCode, Path::new("/usr/bin/true"), "hi", None).unwrap_err();
    assert!(matches!(err, Error::CliEmpty(_)));
    assert_eq!(err.to_string(), "Claude Code returned empty response");
}

#[test]
fn updater_errors_keep_their_texts() {
    let err = parse_release_update("0.1.0", "nope").unwrap_err();
    assert!(matches!(err, Error::InvalidReleaseJson(_)));
    assert!(err.to_string().starts_with("Invalid release JSON: "));
    let err = swap_app_dir_atomic(Path::new("/nonexistent/New.app"), Path::new("/")).unwrap_err();
    assert!(matches!(err, Error::InvalidInstallTarget));
    assert_eq!(err.to_string(), "invalid install target");
    let dst = std::env::temp_dir().join(format!("orbis-mcp-err-{}", std::process::id())).join("Orbis Music.app");
    let err = swap_app_dir_atomic(Path::new("/nonexistent/New.app"), &dst).unwrap_err();
    assert!(matches!(err, Error::StageFailed));
    assert_eq!(err.to_string(), "failed to stage new app bundle");
}

#[tokio::test]
async fn an_album_without_tracks_is_refused() {
    let ident = AlbumIdentity::default();
    let res = generate_album_bundle(&AiEngineConfig::default(), &[], "k", &[], &[], &HashMap::new(), Path::new("/tmp"), &ident).await;
    let err = res.err().unwrap();
    assert!(matches!(err, Error::NoAlbumTracks));
    assert_eq!(err.to_string(), "Album has no tracks");
}

#[test]
fn mcp_transport_errors_keep_their_texts() {
    let dir = std::env::temp_dir().join(format!("orbis-mcp-err-core-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let core = OrbisCore::start(&dir, orbis_db::OrbisDb::open(&dir.join("orbis.sqlite")).unwrap(), Vec::new()).unwrap();
    let rt = TokioRuntimeHost::start().unwrap();

    let err = rt.block_on(read_resource(&core, "orbis://nope")).unwrap_err();
    assert!(matches!(err, Error::UnknownResource(_)));
    assert_eq!(err.to_string(), "unknown resource uri: orbis://nope");

    let addr = "0.0.0.0:0".parse().unwrap();
    let err = rt.block_on(serve_http_mcp_with_token(OrbisMcpServer::new(core), addr, "x".repeat(32))).unwrap_err();
    assert!(matches!(err, Error::NotLoopback(_)));
    assert_eq!(err.to_string(), "MCP HTTP transport only binds to loopback, got 0.0.0.0:0");
}
