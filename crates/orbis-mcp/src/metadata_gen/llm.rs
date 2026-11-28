use crate::ai_cli_runner::call_cli_text;
use crate::ai_engine::{
    ActiveBackend, DetectedCli, resolve_active_backend, resolve_provider_key, validate_api_endpoint,
};
use crate::ai_runtime::extract_provider_text;
use orbis_types::{AiApiProvider, AiEngineConfig, AiEngineMode};
use serde_json::{Value, json};
use std::time::Duration;

async fn call_metadata_api(
    provider: AiApiProvider,
    endpoint: &str,
    model: &str,
    api_key: Option<&str>,
    system: &str,
    user_prompt: &str,
    timeout: Duration,
) -> Result<String, String> {
    let url = validate_api_endpoint(endpoint)?;
    let is_anthropic = provider == AiApiProvider::Anthropic
        || url.path().trim_end_matches('/').ends_with("/messages");
    let client = reqwest::Client::builder()
        .timeout(timeout)
        .build()
        .map_err(|e| e.to_string())?;
    let mut req = client.post(url);
    if is_anthropic {
        let key = api_key.ok_or_else(|| "Missing Anthropic API key".to_string())?;
        req = req
            .header("x-api-key", key)
            .header("anthropic-version", "2023-06-01")
            .json(&json!({
                "model": model, "max_tokens": 3072, "system": system,
                "messages": [{ "role": "user", "content": user_prompt }]
            }));
    } else {
        if let Some(key) = api_key {
            req = req.bearer_auth(key);
        }
        req = req.json(&json!({
            "model": model, "temperature": 0.25, "max_tokens": 3072,
            "messages": [{ "role": "system", "content": system }, { "role": "user", "content": user_prompt }]
        }));
    }
    let resp = req
        .send()
        .await
        .map_err(|e| format!("Network error: {e}"))?;
    let status = resp.status();
    let raw = resp.text().await.unwrap_or_default();
    if !status.is_success() {
        let detail = serde_json::from_str::<Value>(&raw)
            .ok()
            .and_then(|v| {
                v.pointer("/error/message")
                    .and_then(Value::as_str)
                    .map(str::to_string)
            })
            .unwrap_or_else(|| "request rejected".into());
        return Err(format!(
            "{} HTTP {}: {detail}",
            provider.label(),
            status.as_u16()
        ));
    }
    let val: Value = serde_json::from_str(&raw).map_err(|e| format!("Invalid API JSON: {e}"))?;
    extract_provider_text(&val, is_anthropic)
        .ok_or_else(|| format!("{} returned empty text", provider.label()))
}

pub(super) async fn run_json_llm(
    cfg: &AiEngineConfig,
    clis: &[DetectedCli],
    system: &str,
    prompt: &str,
) -> Option<(String, Result<String, String>)> {
    let key_pair = resolve_provider_key(cfg.api_provider);
    let active = resolve_active_backend(cfg, clis, key_pair.is_some());
    let mut primary_err = None;

    if let ActiveBackend::Cli(kind) = active
        && let Some(bin) = clis
            .iter()
            .find(|c| c.kind == kind)
            .and_then(|c| c.binary_path.clone())
    {
        let full = format!("{system}\n\n{prompt}");
        let pref = cfg.cli_model(kind).cloned();
        let res =
            tokio::task::spawn_blocking(move || call_cli_text(kind, &bin, &full, pref.as_ref()))
                .await
                .unwrap_or_else(|e| Err(e.to_string()));
        match res {
            Ok(out) => return Some((kind.label().into(), Ok(out))),
            Err(err) if cfg.mode == AiEngineMode::Cli => {
                return Some((kind.label().into(), Err(err)));
            }
            Err(err) => primary_err = Some((kind.label().into(), err)),
        }
    }
    if matches!(active, ActiveBackend::Api(_))
        || (cfg.mode == AiEngineMode::Auto && key_pair.is_some())
    {
        let key = key_pair.as_ref().map(|(k, _)| k.as_str());
        let res = call_metadata_api(
            cfg.api_provider,
            cfg.effective_endpoint(),
            cfg.effective_model(),
            key,
            system,
            prompt,
            Duration::from_secs(45),
        )
        .await;
        return Some((cfg.api_provider.label().into(), res));
    }
    if cfg.mode == AiEngineMode::Auto {
        let res = call_metadata_api(
            AiApiProvider::Custom,
            AiApiProvider::Custom.default_endpoint(),
            AiApiProvider::Custom.default_model(),
            None,
            system,
            prompt,
            Duration::from_secs(6),
        )
        .await;
        if res.is_ok() {
            return Some(("Local LLM".into(), res));
        }
    }
    primary_err.map(|(l, e)| (l, Err(e)))
}
