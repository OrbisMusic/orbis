#![allow(clippy::unwrap_used)]
use orbis_control::{OrbisCore, TokioRuntimeHost};
use orbis_mcp::ai_cli_runner::build_cli_invocation;
use orbis_mcp::ai_engine::validate_api_endpoint_for_provider;
use orbis_mcp::http_transport::{is_loopback_host, is_loopback_origin};
use orbis_mcp::{OrbisMcpServer, guard_ai_command_strict};
use orbis_types::{AiApiProvider, AiCliKind, AiCliModelPref, DspConfig, MAX_PEQ_BANDS, OrbisCommand, PeqBand};
use serde_json::json;
use std::path::Path;

#[test]
fn strict_ai_command_guard_blocks_dangerous_commands_and_caps_peq() {
    assert!(guard_ai_command_strict(OrbisCommand::IngestTracks { tracks: Vec::new(), append_to_queue: false }).is_none());
    assert!(guard_ai_command_strict(OrbisCommand::StageTagEdits { patches: Vec::new(), dry_run: false }).is_none());
    assert!(
        guard_ai_command_strict(OrbisCommand::ApplyGeneratedDeck { slug: "x".into(), layout_json: "{}".into(), theme_json: None, widget_js: None }).is_none()
    );
    assert!(guard_ai_command_strict(OrbisCommand::LoadIr { path: Some("/tmp/x.wav".into()) }).is_none());
    assert!(guard_ai_command_strict(OrbisCommand::SwitchOutput { uid: "BuiltInSpeakerDevice".into() }).is_none());
    // AI volume goes through the capped, mute-preserving core path.
    assert_eq!(guard_ai_command_strict(OrbisCommand::SetVolume { volume: 200 }), Some(OrbisCommand::AiSetVolume { volume: 100 }));

    let cfg = DspConfig { bands: (0..60).map(|_| PeqBand::peaking(1000.0, 20.0, 1.0, true)).collect(), ..Default::default() };
    let Some(OrbisCommand::ApplyDsp { config }) = guard_ai_command_strict(OrbisCommand::ApplyDsp { config: cfg }) else {
        panic!("expected sanitized ApplyDsp");
    };
    assert_eq!(config.bands.len(), MAX_PEQ_BANDS);
    assert!(config.bands.iter().all(|b| b.gain_db <= 15.0));
    assert!(config.preamp_db <= -15.5);
}

#[test]
fn endpoint_and_loopback_and_cli_invocation_guards_hold() {
    assert!(validate_api_endpoint_for_provider(AiApiProvider::Anthropic, "https://api.anthropic.com/v1/messages").is_ok());
    assert!(validate_api_endpoint_for_provider(AiApiProvider::Anthropic, "https://evil.example/v1/messages").is_err());
    assert!(validate_api_endpoint_for_provider(AiApiProvider::OpenAi, "http://evil.example/v1/chat/completions").is_err());
    assert!(validate_api_endpoint_for_provider(AiApiProvider::Custom, "http://127.0.0.1:11434/v1/chat/completions").is_ok());
    assert!(validate_api_endpoint_for_provider(AiApiProvider::Custom, "http://remote.example/v1").is_err());

    assert!(is_loopback_host("127.0.0.1:47674"));
    assert!(is_loopback_host("[::1]:47674"));
    assert!(!is_loopback_host("[::1]evil.com"));
    assert!(!is_loopback_host("127.0.0.1@evil.com"));
    assert!(!is_loopback_host("localhost:99999"));
    assert!(is_loopback_origin("http://localhost:47674"));
    assert!(!is_loopback_origin("http://localhost/evil"));
    assert!(!is_loopback_origin("http://[::1]evil.com"));

    let bad_pref = AiCliModelPref { model_id: "--dangerously-skip-permissions".into(), display_name: "Bad".into(), effort: Some("--evil".into()) };
    let (_, claude_args, _) = build_cli_invocation(AiCliKind::ClaudeCode, Path::new("/usr/bin/claude"), "hi", Some(&bad_pref));
    assert!(claude_args.contains(&"--strict-mcp-config".to_string()));
    assert!(claude_args.contains(&"dontAsk".to_string()));
    assert!(!claude_args.contains(&"--dangerously-skip-permissions".to_string()));

    let (_, codex_args, _) = build_cli_invocation(AiCliKind::Codex, Path::new("/usr/bin/codex"), "hi", Some(&bad_pref));
    assert!(codex_args.contains(&"read-only".to_string()));
    assert!(codex_args.contains(&"mcp_servers={}".to_string()));
    assert!(!codex_args.contains(&"--dangerously-skip-permissions".to_string()));
}

#[test]
fn mcp_rejects_unknown_subscription_uri_and_live_tag_writes() {
    let dir = std::env::temp_dir().join(format!("orbis-mcp-sec-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let core = OrbisCore::start(&dir, orbis_db::OrbisDb::open(&dir.join("orbis.sqlite")).unwrap(), Vec::new()).unwrap();
    let srv = OrbisMcpServer::new(core);
    let rt = TokioRuntimeHost::start().unwrap();
    rt.block_on(async {
        let sub_err = srv
            .handle_rpc(json!({
                "jsonrpc": "2.0", "id": 1, "method": "resources/subscribe",
                "params": { "uri": "orbis://fake/arbitrary" }
            }))
            .await
            .unwrap();
        assert_eq!(sub_err["error"]["code"], -32602);

        let write_err = srv
            .handle_rpc(json!({
                "jsonrpc": "2.0", "id": 2, "method": "tools/call",
                "params": { "name": "stage_tag_edit", "arguments": { "patches": [], "dry_run": false } }
            }))
            .await
            .unwrap();
        assert_eq!(write_err["result"]["isError"], true);
    });
    let _ = std::fs::remove_dir_all(&dir);
}
