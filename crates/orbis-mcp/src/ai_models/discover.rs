use super::{
    AiEffortOption, AiModelEntry, format_effort_label, parse_agy_models_output,
    parse_codex_models_cache,
};
use crate::ai_engine::{
    build_probe_url, command_with_parent_path, is_local_endpoint, resolve_provider_key,
    validate_api_endpoint,
};
use orbis_types::{AiApiProvider, AiCliKind};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};

pub fn discover_cli_models(kind: AiCliKind, bin: &Path) -> Vec<AiModelEntry> {
    match kind {
        AiCliKind::Agy => {
            let mut cmd = command_with_parent_path(bin);
            cmd.arg("models")
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null());
            let Ok(mut child) = cmd.spawn() else {
                return Vec::new();
            };
            let deadline = Instant::now() + Duration::from_secs(8);
            loop {
                if let Ok(Some(_)) = child.try_wait() {
                    break;
                }
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Vec::new();
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            let Ok(out) = child.wait_with_output() else {
                return Vec::new();
            };
            if !out.status.success() {
                return Vec::new();
            }
            parse_agy_models_output(&String::from_utf8_lossy(&out.stdout))
        }
        AiCliKind::Codex => {
            let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
                return Vec::new();
            };
            let codex_dir = home.join(".codex");
            let cfg_model = std::fs::read_to_string(codex_dir.join("config.toml"))
                .ok()
                .and_then(|s| {
                    s.lines().find_map(|l| {
                        let (k, v) = l.split_once('=')?;
                        (k.trim() == "model")
                            .then(|| v.trim().trim_matches('"').trim_matches('\'').to_string())
                    })
                });
            let cache =
                std::fs::read_to_string(codex_dir.join("models_cache.json")).unwrap_or_default();
            parse_codex_models_cache(&cache, cfg_model.as_deref())
        }
        AiCliKind::ClaudeCode => discover_claude_models(),
        AiCliKind::DeepSeek => fetch_api_models_sync(
            AiApiProvider::DeepSeek,
            AiApiProvider::DeepSeek.default_endpoint(),
        )
        .unwrap_or_default(),
    }
}

fn discover_claude_models() -> Vec<AiModelEntry> {
    let default_alias = std::env::var_os("HOME")
        .map(PathBuf::from)
        .and_then(|h| std::fs::read_to_string(h.join(".claude/settings.json")).ok())
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|v| v.get("model").and_then(Value::as_str).map(str::to_string));

    let claude_efforts = |id: &str| -> Vec<AiEffortOption> {
        ["low", "medium", "high", "max"]
            .into_iter()
            .map(|e| AiEffortOption {
                effort_id: e.into(),
                label: format_effort_label(e),
                model_id: id.to_string(),
            })
            .collect()
    };

    if let Ok(live) = fetch_api_models_sync(
        AiApiProvider::Anthropic,
        AiApiProvider::Anthropic.default_endpoint(),
    ) && !live.is_empty()
    {
        return live
            .into_iter()
            .map(|mut m| {
                m.efforts = claude_efforts(&m.default_model_id);
                m
            })
            .collect();
    }
    let mut entries = vec![
        ("opus", "Claude Opus (Latest)"),
        ("sonnet", "Claude Sonnet (Latest)"),
        ("haiku", "Claude Haiku (Fast)"),
    ]
    .into_iter()
    .map(|(id, name)| AiModelEntry {
        family: name.into(),
        default_model_id: id.into(),
        badge: (default_alias.as_deref() == Some(id)).then(|| "Default".into()),
        efforts: claude_efforts(id),
    })
    .collect::<Vec<_>>();
    if let Some(custom) = default_alias
        && !custom.is_empty()
        && !entries.iter().any(|e| e.default_model_id == custom)
    {
        entries.insert(
            0,
            AiModelEntry {
                family: custom.clone(),
                efforts: claude_efforts(&custom),
                default_model_id: custom,
                badge: Some("Default".into()),
            },
        );
    }
    entries
}

pub fn fetch_api_models_sync(
    provider: AiApiProvider,
    endpoint: &str,
) -> Result<Vec<AiModelEntry>, String> {
    let key = resolve_provider_key(provider).map(|(k, _)| k);
    if key.is_none() && !is_local_endpoint(endpoint) {
        return Err(format!("Configure {} API key first", provider.label()));
    }
    let probe_url = build_probe_url(endpoint)?;
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    rt.block_on(async move {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(6))
            .build()
            .map_err(|e| e.to_string())?;
        let mut req = client.get(&probe_url);
        if let Some(ref k) = key {
            req = if provider == AiApiProvider::Anthropic {
                req.header("x-api-key", k)
                    .header("anthropic-version", "2023-06-01")
            } else {
                req.bearer_auth(k)
            };
        }
        if let Ok(resp) = req.send().await
            && resp.status().is_success()
            && let Ok(val) = resp.json::<Value>().await
        {
            let list = parse_api_models_json(&val);
            if !list.is_empty() {
                return Ok(list);
            }
        }
        if is_local_endpoint(endpoint)
            && let Ok(mut u) = validate_api_endpoint(endpoint)
        {
            u.set_path("/api/tags");
            if let Ok(resp) = client.get(u).send().await
                && resp.status().is_success()
                && let Ok(val) = resp.json::<Value>().await
            {
                let list = parse_api_models_json(&val);
                if !list.is_empty() {
                    return Ok(list);
                }
            }
        }
        Err(format!("No models returned by {}", provider.label()))
    })
}

pub fn parse_api_models_json(val: &Value) -> Vec<AiModelEntry> {
    if let Some(arr) = val.get("data").and_then(Value::as_array) {
        return arr
            .iter()
            .filter_map(|m| {
                let id = m.get("id").and_then(Value::as_str)?.trim();
                if id.is_empty() {
                    return None;
                }
                let name = m.get("display_name").and_then(Value::as_str).unwrap_or(id);
                Some(AiModelEntry {
                    family: name.to_string(),
                    default_model_id: id.to_string(),
                    badge: None,
                    efforts: Vec::new(),
                })
            })
            .take(30)
            .collect();
    }
    if let Some(arr) = val.get("models").and_then(Value::as_array) {
        return arr
            .iter()
            .filter_map(|m| {
                let name = m.get("name").and_then(Value::as_str)?.trim();
                if name.is_empty() {
                    return None;
                }
                Some(AiModelEntry {
                    family: name.to_string(),
                    default_model_id: name.to_string(),
                    badge: Some("Local".into()),
                    efforts: Vec::new(),
                })
            })
            .take(30)
            .collect();
    }
    Vec::new()
}
