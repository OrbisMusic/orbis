use crate::ai_cli_runner::{is_safe_effort, is_safe_model_id};
use crate::ai_engine::{
    build_probe_url, command_with_parent_path, is_local_endpoint, no_redirect_client, read_response_bounded, resolve_provider_key, run_sync_future,
    scrub_all_secret_envs, validate_api_endpoint, validate_api_endpoint_for_provider,
};
use orbis_types::{AiApiProvider, AiCliKind};
use serde_json::Value;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};

const MAX_MODEL_RESPONSE_BYTES: usize = 512 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AiEffortOption {
    pub effort_id: String,
    pub label: String,
    pub model_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AiModelEntry {
    pub family: String,
    pub default_model_id: String,
    pub badge: Option<String>,
    pub efforts: Vec<AiEffortOption>,
}

pub fn format_effort_label(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "low" => "Low".into(),
        "medium" => "Medium".into(),
        "high" => "High".into(),
        "xhigh" | "extra high" | "extra_high" => "Extra High".into(),
        "max" => "Max".into(),
        "ultra" => "Ultra".into(),
        other => {
            let mut cs = other.chars();
            match cs.next() {
                Some(first) => format!("{}{}", first.to_uppercase(), cs.as_str()),
                None => String::new(),
            }
        }
    }
}

fn effort_rank(effort_id: &str) -> u8 {
    match effort_id {
        "low" => 0,
        "medium" => 1,
        "high" => 2,
        "xhigh" => 3,
        "max" => 4,
        "ultra" => 5,
        _ => 10,
    }
}

pub fn parse_agy_models_output(raw: &str) -> Vec<AiModelEntry> {
    let mut entries: Vec<AiModelEntry> = Vec::new();
    for line in raw.lines() {
        let Some((id_raw, label_raw)) = line.split_once('\t') else { continue };
        let (id, label) = (id_raw.trim(), label_raw.trim());
        if !is_safe_model_id(id) || label.is_empty() {
            continue;
        }
        let (family, effort_opt) = match label.rsplit_once(" (") {
            Some((fam, rest)) if rest.ends_with(')') => {
                let eff_txt = &rest[..rest.len() - 1];
                let norm = eff_txt.to_ascii_lowercase();
                let opt = is_safe_effort(&norm).then(|| (norm, format_effort_label(eff_txt)));
                (fam.trim().to_string(), opt)
            }
            _ => (label.to_string(), None),
        };
        if let Some(existing) = entries.iter_mut().find(|e| e.family == family) {
            if let Some((eid, elbl)) = effort_opt
                && !existing.efforts.iter().any(|x| x.effort_id == eid)
            {
                existing.efforts.push(AiEffortOption { effort_id: eid, label: elbl, model_id: id.to_string() });
            }
        } else {
            let efforts = effort_opt.map(|(eid, elbl)| vec![AiEffortOption { effort_id: eid, label: elbl, model_id: id.to_string() }]).unwrap_or_default();
            entries.push(AiModelEntry { family, default_model_id: id.to_string(), badge: None, efforts });
        }
    }
    for e in &mut entries {
        e.efforts.sort_by_key(|o| effort_rank(&o.effort_id));
        if let Some(fast) = e.efforts.first() {
            e.default_model_id = fast.model_id.clone();
        }
    }
    entries
}

pub fn parse_codex_models_cache(json_str: &str, configured_model: Option<&str>) -> Vec<AiModelEntry> {
    let mut out = Vec::new();
    let Ok(val) = serde_json::from_str::<Value>(json_str) else { return out };
    let Some(arr) = val.get("models").and_then(Value::as_array) else { return out };
    for m in arr {
        let slug = m.get("slug").and_then(Value::as_str).unwrap_or("").trim();
        if !is_safe_model_id(slug) {
            continue;
        }
        let vis = m.get("visibility").and_then(Value::as_str).unwrap_or("list");
        let is_cfg = configured_model.is_some_and(|c| c == slug);
        if vis != "list" && !is_cfg {
            continue;
        }
        let family = m.get("display_name").and_then(Value::as_str).unwrap_or(slug).to_string();
        let efforts = m
            .get("supported_reasoning_levels")
            .and_then(Value::as_array)
            .map(|lvls| {
                lvls.iter()
                    .filter_map(|l| {
                        let eff = l.get("effort").and_then(Value::as_str)?.trim();
                        if !is_safe_effort(eff) {
                            return None;
                        }
                        Some(AiEffortOption { effort_id: eff.to_ascii_lowercase(), label: format_effort_label(eff), model_id: slug.to_string() })
                    })
                    .collect()
            })
            .unwrap_or_default();
        out.push(AiModelEntry { family, default_model_id: slug.to_string(), badge: is_cfg.then(|| "Default".into()), efforts });
    }
    if let Some(cfg_m) = configured_model
        && is_safe_model_id(cfg_m)
        && !out.iter().any(|e| e.default_model_id == cfg_m)
    {
        let efforts = ["low", "medium", "high", "xhigh"]
            .into_iter()
            .map(|e| AiEffortOption { effort_id: e.into(), label: format_effort_label(e), model_id: cfg_m.to_string() })
            .collect();
        out.insert(0, AiModelEntry { family: cfg_m.to_string(), default_model_id: cfg_m.to_string(), badge: Some("Default".into()), efforts });
    }
    out
}

pub fn discover_cli_models(kind: AiCliKind, bin: &Path) -> Vec<AiModelEntry> {
    match kind {
        AiCliKind::Agy => {
            let mut cmd = command_with_parent_path(bin);
            scrub_all_secret_envs(&mut cmd);
            cmd.arg("models").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
            let Ok(mut child) = cmd.spawn() else { return Vec::new() };
            let out_h = child.stdout.take().map(|s| {
                std::thread::spawn(move || {
                    let mut b = Vec::new();
                    let _ = s.take(MAX_MODEL_RESPONSE_BYTES as u64).read_to_end(&mut b);
                    b
                })
            });
            let deadline = Instant::now() + Duration::from_secs(8);
            let status = loop {
                if let Ok(Some(st)) = child.try_wait() {
                    break st;
                }
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Vec::new();
                }
                std::thread::sleep(Duration::from_millis(25));
            };
            if !status.success() {
                return Vec::new();
            }
            let stdout = out_h.and_then(|h| h.join().ok()).unwrap_or_default();
            parse_agy_models_output(&String::from_utf8_lossy(&stdout))
        }
        AiCliKind::Codex => {
            let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else { return Vec::new() };
            let codex_dir = home.join(".codex");
            let cfg_model = std::fs::read_to_string(codex_dir.join("config.toml")).ok().and_then(|s| {
                s.lines().find_map(|l| {
                    let (k, v) = l.split_once('=')?;
                    (k.trim() == "model").then(|| v.trim().trim_matches('"').trim_matches('\'').to_string())
                })
            });
            let cache = std::fs::read_to_string(codex_dir.join("models_cache.json")).unwrap_or_default();
            parse_codex_models_cache(&cache, cfg_model.as_deref())
        }
        AiCliKind::ClaudeCode => discover_claude_models(),
        AiCliKind::DeepSeek => fetch_api_models_sync(AiApiProvider::DeepSeek, AiApiProvider::DeepSeek.default_endpoint()).unwrap_or_default(),
    }
}

fn discover_claude_models() -> Vec<AiModelEntry> {
    let default_alias = std::env::var_os("HOME")
        .map(PathBuf::from)
        .and_then(|h| std::fs::read_to_string(h.join(".claude/settings.json")).ok())
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|v| v.get("model").and_then(Value::as_str).map(str::to_string))
        .filter(|s| is_safe_model_id(s));

    let claude_efforts = |id: &str| -> Vec<AiEffortOption> {
        ["low", "medium", "high", "max"]
            .into_iter()
            .map(|e| AiEffortOption { effort_id: e.into(), label: format_effort_label(e), model_id: id.to_string() })
            .collect()
    };

    if let Ok(live) = fetch_api_models_sync(AiApiProvider::Anthropic, AiApiProvider::Anthropic.default_endpoint())
        && !live.is_empty()
    {
        return live
            .into_iter()
            .map(|mut m| {
                m.efforts = claude_efforts(&m.default_model_id);
                m
            })
            .collect();
    }
    let mut entries = vec![("opus", "Claude Opus (Latest)"), ("sonnet", "Claude Sonnet (Latest)"), ("haiku", "Claude Haiku (Fast)")]
        .into_iter()
        .map(|(id, name)| AiModelEntry {
            family: name.into(),
            default_model_id: id.into(),
            badge: (default_alias.as_deref() == Some(id)).then(|| "Default".into()),
            efforts: claude_efforts(id),
        })
        .collect::<Vec<_>>();
    if let Some(custom) = default_alias
        && !entries.iter().any(|e| e.default_model_id == custom)
    {
        entries.insert(0, AiModelEntry { family: custom.clone(), efforts: claude_efforts(&custom), default_model_id: custom, badge: Some("Default".into()) });
    }
    entries
}

pub fn fetch_api_models_sync(provider: AiApiProvider, endpoint: &str) -> Result<Vec<AiModelEntry>, String> {
    let key = resolve_provider_key(provider).map(|(k, _)| k);
    if key.is_none() && !is_local_endpoint(endpoint) {
        return Err(format!("Configure {} API key first", provider.label()));
    }
    let _ = validate_api_endpoint_for_provider(provider, endpoint)?;
    let probe_url = build_probe_url(endpoint)?;
    let endpoint_owned = endpoint.to_string();
    run_sync_future(async move {
        let client = no_redirect_client(Duration::from_secs(6))?;
        let mut req = client.get(&probe_url);
        if let Some(ref k) = key {
            req = if provider == AiApiProvider::Anthropic { req.header("x-api-key", k).header("anthropic-version", "2023-06-01") } else { req.bearer_auth(k) };
        }
        if let Ok(resp) = req.send().await
            && resp.status().is_success()
            && let Ok(raw) = read_response_bounded(resp, MAX_MODEL_RESPONSE_BYTES).await
            && let Ok(val) = serde_json::from_str::<Value>(&raw)
        {
            let list = parse_api_models_json(&val);
            if !list.is_empty() {
                return Ok(list);
            }
        }
        if is_local_endpoint(&endpoint_owned)
            && let Ok(mut u) = validate_api_endpoint(&endpoint_owned)
        {
            u.set_path("/api/tags");
            if let Ok(resp) = client.get(u).send().await
                && resp.status().is_success()
                && let Ok(raw) = read_response_bounded(resp, MAX_MODEL_RESPONSE_BYTES).await
                && let Ok(val) = serde_json::from_str::<Value>(&raw)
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
                if !is_safe_model_id(id) {
                    return None;
                }
                let name = m.get("display_name").and_then(Value::as_str).unwrap_or(id);
                Some(AiModelEntry { family: name.to_string(), default_model_id: id.to_string(), badge: None, efforts: Vec::new() })
            })
            .take(30)
            .collect();
    }
    if let Some(arr) = val.get("models").and_then(Value::as_array) {
        return arr
            .iter()
            .filter_map(|m| {
                let name = m.get("name").and_then(Value::as_str)?.trim();
                if !is_safe_model_id(name) {
                    return None;
                }
                Some(AiModelEntry { family: name.to_string(), default_model_id: name.to_string(), badge: Some("Local".into()), efforts: Vec::new() })
            })
            .take(30)
            .collect();
    }
    Vec::new()
}
