use orbis_mcp::ai_engine::{
    ActiveBackend, DetectedCli, build_probe_url, is_local_endpoint, mask_secret, probe_cli_version,
    resolve_active_backend,
};
use orbis_mcp::ai_runtime::{
    build_cli_invocation, build_mcp_register_command, extract_provider_text, parse_ai_response_json,
};
use orbis_mcp::guard_ai_command;
use orbis_types::{
    AiApiProvider, AiCliKind, AiEngineConfig, AiEngineMode, DspConfig, OrbisCommand, PeqBand,
};
use serde_json::json;
use std::path::Path;

#[test]
fn resolves_auto_cli_priority_and_api_fallback() {
    let clis = vec![
        DetectedCli { kind: AiCliKind::ClaudeCode, installed: false, binary_path: None, version: None },
        DetectedCli { kind: AiCliKind::Agy, installed: true, binary_path: Some("/usr/local/bin/agy".into()), version: Some("1.5".into()) },
    ];
    let mut cfg = AiEngineConfig::default();
    assert_eq!(resolve_active_backend(&cfg, &clis, false), ActiveBackend::Cli(AiCliKind::Agy));
    cfg.mode = AiEngineMode::Api;
    assert_eq!(resolve_active_backend(&cfg, &clis, false), ActiveBackend::Offline);
    assert_eq!(resolve_active_backend(&cfg, &clis, true), ActiveBackend::Api(AiApiProvider::Anthropic));
    cfg.api_provider = AiApiProvider::Custom;
    assert_eq!(resolve_active_backend(&cfg, &clis, false), ActiveBackend::Api(AiApiProvider::Custom));
    assert_eq!(mask_secret("sk-1234567890abcd"), "sk-••••abcd");
}

#[test]
fn validates_endpoint_host_and_probe_url() {
    assert!(is_local_endpoint("http://127.0.0.1:11434/v1/chat/completions"));
    assert!(is_local_endpoint("http://localhost:8080/v1"));
    assert!(is_local_endpoint("http://[::1]:11434/v1"));
    assert!(!is_local_endpoint("http://localhost.evil.com/v1/chat/completions"));
    assert!(!is_local_endpoint("http://127.0.0.1.nip.io/v1"));
    assert!(!is_local_endpoint("file:///etc/passwd"));
    assert!(build_probe_url("http://api.openai.com/v1/chat/completions").is_err());
    assert_eq!(
        build_probe_url("http://127.0.0.1:11434/v1/chat/completions").unwrap(),
        "http://127.0.0.1:11434/v1/models"
    );
    assert_eq!(
        build_probe_url("https://api.openai.com/v1/").unwrap(),
        "https://api.openai.com/v1/models"
    );
    assert_eq!(
        build_probe_url("https://api.anthropic.com/v1/messages").unwrap(),
        "https://api.anthropic.com/v1/models"
    );
}

#[cfg(unix)]
#[test]
fn rejects_nonzero_cli_exit() {
    let fail_bin = if Path::new("/usr/bin/false").exists() {
        Path::new("/usr/bin/false")
    } else {
        Path::new("/bin/false")
    };
    assert_eq!(probe_cli_version(fail_bin), None);
}

#[test]
fn builds_cli_invocations_and_mcp_register_commands() {
    let claude = Path::new("/Users/me/.local/bin/claude");
    let orbis = Path::new("/Applications/Orbis/orbis");
    let (_, args, stdin) = build_cli_invocation(AiCliKind::ClaudeCode, claude, "hello");
    assert!(args.contains(&"-p".to_string()));
    assert!(args.contains(&"--no-session-persistence".to_string()));
    assert_eq!(stdin.as_deref(), Some("hello"));

    let (_, codex_args, codex_in) = build_cli_invocation(AiCliKind::Codex, Path::new("/bin/codex"), "eq");
    assert_eq!(codex_args[0], "exec");
    assert_eq!(codex_in.as_deref(), Some("eq"));

    let (_, agy_args, agy_in) = build_cli_invocation(AiCliKind::Agy, Path::new("/bin/agy"), "explain");
    assert_eq!(agy_in, None);
    assert_eq!(&agy_args[agy_args.len() - 2..], &["-p", "explain"]);

    let (_, mcp_args) = build_mcp_register_command(AiCliKind::ClaudeCode, claude, orbis).unwrap();
    assert_eq!(mcp_args, vec!["mcp", "add", "--scope", "user", "orbis-music", "--", "/Applications/Orbis/orbis", "mcp"]);
    assert!(build_mcp_register_command(AiCliKind::Agy, Path::new("/bin/agy"), orbis).is_some());
    assert!(build_mcp_register_command(AiCliKind::Codex, Path::new("/bin/codex"), orbis).is_some());
    assert!(build_mcp_register_command(AiCliKind::DeepSeek, Path::new("/bin/deepseek"), orbis).is_none());
}

#[test]
fn parses_multi_action_and_provider_responses_and_guards_peq() {
    let raw = "```json\n{\"reply\":\"Applied warm EQ and queued radio.\",\"actions\":[{\"cmd\":\"set_volume\",\"volume\":65},{\"cmd\":\"pause\"}]}\n```";
    let parsed = parse_ai_response_json(raw);
    assert_eq!(parsed.reply, "Applied warm EQ and queued radio.");
    assert_eq!(parsed.actions.len(), 2);

    let single = parse_ai_response_json("{\"cmd\":\"search\",\"query\":\"jazz\",\"limit\":10}");
    assert_eq!(single.actions.len(), 1);

    let anth = json!({ "content": [{ "type": "text", "text": "Anthropic ok" }] });
    assert_eq!(extract_provider_text(&anth, true).as_deref(), Some("Anthropic ok"));
    let oai = json!({ "choices": [{ "message": { "content": "OpenAI ok" } }] });
    assert_eq!(extract_provider_text(&oai, false).as_deref(), Some("OpenAI ok"));

    let mut unsafe_dsp = DspConfig::default();
    unsafe_dsp.preamp_db = 4.0;
    unsafe_dsp.bands = vec![PeqBand { freq_hz: 60.0, gain_db: 22.0, q: 0.9, enabled: true }];
    let OrbisCommand::ApplyDsp { config } = guard_ai_command(OrbisCommand::ApplyDsp { config: unsafe_dsp }) else {
        panic!("expected ApplyDsp");
    };
    assert_eq!(config.bands[0].gain_db, 15.0);
    assert!(config.preamp_db <= -15.5);
}
