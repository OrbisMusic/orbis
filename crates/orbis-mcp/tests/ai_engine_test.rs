use orbis_mcp::ai_engine::{
    ActiveBackend, DetectedCli, build_probe_url, is_local_endpoint, mask_secret, probe_cli_version,
    resolve_active_backend,
};
use orbis_types::{AiApiProvider, AiCliKind, AiEngineConfig, AiEngineMode};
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
