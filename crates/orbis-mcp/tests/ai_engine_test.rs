use orbis_mcp::ai_engine::{
    ActiveBackend, DetectedCli, build_probe_url, is_local_endpoint, mask_secret, probe_cli_version,
    resolve_active_backend,
};
use orbis_mcp::ai_models::{
    parse_agy_models_output, parse_api_models_json, parse_codex_models_cache,
};
use orbis_mcp::ai_runtime::{
    CliStreamChunk, build_cli_invocation, build_mcp_register_command, extract_provider_text,
    extract_sse_delta, parse_ai_response_json, parse_cli_stream_line, visible_stream_markdown,
};
use orbis_mcp::guard_ai_command;
use orbis_types::{
    AiApiProvider, AiCliKind, AiCliModelPref, AiEngineConfig, AiEngineMode, DspConfig,
    OrbisCommand, PeqBand,
};
use serde_json::json;
use std::path::Path;

#[test]
fn resolves_auto_cli_priority_and_api_fallback() {
    let clis = vec![
        DetectedCli {
            kind: AiCliKind::ClaudeCode,
            installed: false,
            binary_path: None,
            version: None,
        },
        DetectedCli {
            kind: AiCliKind::Agy,
            installed: true,
            binary_path: Some("/usr/local/bin/agy".into()),
            version: Some("1.5".into()),
        },
    ];
    let mut cfg = AiEngineConfig::default();
    assert_eq!(
        resolve_active_backend(&cfg, &clis, false),
        ActiveBackend::Cli(AiCliKind::Agy)
    );
    cfg.mode = AiEngineMode::Api;
    assert_eq!(
        resolve_active_backend(&cfg, &clis, false),
        ActiveBackend::Offline
    );
    assert_eq!(
        resolve_active_backend(&cfg, &clis, true),
        ActiveBackend::Api(AiApiProvider::Anthropic)
    );
    cfg.api_provider = AiApiProvider::Custom;
    assert_eq!(
        resolve_active_backend(&cfg, &clis, false),
        ActiveBackend::Api(AiApiProvider::Custom)
    );
    assert_eq!(mask_secret("sk-1234567890abcd"), "sk-••••abcd");
}

#[test]
fn validates_endpoint_host_and_probe_url() {
    assert!(is_local_endpoint(
        "http://127.0.0.1:11434/v1/chat/completions"
    ));
    assert!(is_local_endpoint("http://localhost:8080/v1"));
    assert!(is_local_endpoint("http://[::1]:11434/v1"));
    assert!(!is_local_endpoint(
        "http://localhost.evil.com/v1/chat/completions"
    ));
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
fn builds_cli_invocations_with_model_and_effort_and_mcp_register() {
    let claude = Path::new("/Users/me/.local/bin/claude");
    let orbis = Path::new("/Applications/Orbis/orbis");
    let pref = AiCliModelPref {
        model_id: "sonnet".into(),
        display_name: "Claude Sonnet".into(),
        effort: Some("medium".into()),
    };
    let (_, args, stdin) =
        build_cli_invocation(AiCliKind::ClaudeCode, claude, "hello", Some(&pref));
    assert!(args.windows(2).any(|w| w == ["--model", "sonnet"]));
    assert!(args.windows(2).any(|w| w == ["--effort", "medium"]));
    assert_eq!(stdin.as_deref(), Some("hello"));

    let codex_pref = AiCliModelPref {
        model_id: "gpt-6-luna".into(),
        display_name: "GPT-6-Luna".into(),
        effort: Some("high".into()),
    };
    let (_, codex_args, codex_in) = build_cli_invocation(
        AiCliKind::Codex,
        Path::new("/bin/codex"),
        "eq",
        Some(&codex_pref),
    );
    assert!(codex_args.windows(2).any(|w| w == ["-m", "gpt-6-luna"]));
    assert_eq!(codex_in.as_deref(), Some("eq"));

    let agy_pref = AiCliModelPref {
        model_id: "gemini-4-carbon-medium".into(),
        display_name: "Gemini 4 Carbon".into(),
        effort: Some("medium".into()),
    };
    let (_, agy_args, agy_in) = build_cli_invocation(
        AiCliKind::Agy,
        Path::new("/bin/agy"),
        "explain",
        Some(&agy_pref),
    );
    assert_eq!(agy_in, None);
    assert_eq!(&agy_args[agy_args.len() - 2..], &["-p", "explain"]);
    assert!(
        agy_args
            .windows(2)
            .any(|w| w == ["--model", "gemini-4-carbon-medium"])
    );

    let (_, mcp_args) = build_mcp_register_command(AiCliKind::ClaudeCode, claude, orbis).unwrap();
    assert_eq!(
        mcp_args,
        vec![
            "mcp",
            "add",
            "--scope",
            "user",
            "orbis-music",
            "--",
            "/Applications/Orbis/orbis",
            "mcp"
        ]
    );
    assert!(
        build_mcp_register_command(AiCliKind::DeepSeek, Path::new("/bin/deepseek"), orbis)
            .is_none()
    );
}

#[test]
fn parses_streaming_deltas_markdown_actions_and_guards_peq() {
    let agy_line = r#"{"event":"step_update","step_update":{"step_type":"agent_response","text_delta":"Hello Boss"}}"#;
    assert_eq!(
        parse_cli_stream_line(AiCliKind::Agy, agy_line),
        Some(CliStreamChunk::Delta("Hello Boss".into()))
    );
    let claude_line =
        r#"{"type":"stream_event","event":{"type":"content_block_delta","delta":{"text":"Hi"}}}"#;
    assert_eq!(
        parse_cli_stream_line(AiCliKind::ClaudeCode, claude_line),
        Some(CliStreamChunk::Delta("Hi".into()))
    );
    assert_eq!(
        extract_sse_delta(
            r#"{"type":"content_block_delta","delta":{"text":"A"}}"#,
            true
        )
        .as_deref(),
        Some("A")
    );
    assert_eq!(
        extract_sse_delta(r#"{"choices":[{"delta":{"content":"B"}}]}"#, false).as_deref(),
        Some("B")
    );

    let md_stream = "## Signal Path\nAll good.\n\n```orbis-actions\n[{\"cmd\":\"set_volume\",\"volume\":65}]\n```";
    assert_eq!(
        visible_stream_markdown(md_stream),
        ("## Signal Path\nAll good.", true)
    );
    let parsed = parse_ai_response_json(md_stream);
    assert_eq!(parsed.reply, "## Signal Path\nAll good.");
    assert_eq!(parsed.actions.len(), 1);

    let anth = json!({ "content": [{ "type": "text", "text": "Anthropic ok" }] });
    assert_eq!(
        extract_provider_text(&anth, true).as_deref(),
        Some("Anthropic ok")
    );

    let mut unsafe_dsp = DspConfig::default();
    unsafe_dsp.preamp_db = 4.0;
    unsafe_dsp.bands = vec![PeqBand {
        freq_hz: 60.0,
        gain_db: 22.0,
        q: 0.9,
        enabled: true,
    }];
    let OrbisCommand::ApplyDsp { config } =
        guard_ai_command(OrbisCommand::ApplyDsp { config: unsafe_dsp })
    else {
        panic!()
    };
    assert_eq!(config.bands[0].gain_db, 15.0);
    assert!(config.preamp_db <= -15.5);
}

#[test]
fn parses_real_cli_and_api_model_catalogs() {
    let agy = "Fetching available models...\ngemini-4-neon-xhigh\tGemini 4 Neon (XHigh)\ngemini-4-neon-low\tGemini 4 Neon (Low)\ngpt-oss-120b-medium\tGPT-OSS 120B (Medium)\n";
    let list = parse_agy_models_output(agy);
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].family, "Gemini 4 Neon");
    assert_eq!(list[0].efforts[0].effort_id, "low");
    assert_eq!(list[0].efforts[1].label, "Extra High");

    let codex = r#"{"models":[{"slug":"hidden-m","display_name":"Hidden","visibility":"hide"},{"slug":"gpt-6-luna","display_name":"GPT-6-Luna","visibility":"list","supported_reasoning_levels":[{"effort":"low"},{"effort":"high"}]}]}"#;
    let c_list = parse_codex_models_cache(codex, None);
    assert_eq!(c_list.len(), 1);
    assert_eq!(c_list[0].efforts.len(), 2);

    let api_v = json!({ "data": [{ "id": "deepseek-chat", "display_name": "DeepSeek Chat" }] });
    assert_eq!(
        parse_api_models_json(&api_v)[0].default_model_id,
        "deepseek-chat"
    );
}
