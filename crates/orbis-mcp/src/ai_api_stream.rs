use crate::ai_engine::validate_api_endpoint;
use crate::sonic_assistant::extract_json_object;
use orbis_types::{AiApiProvider, OrbisCommand};
use serde::Deserialize;
use serde_json::{Value, json};
use std::time::Duration;

const ACTION_FENCE: &str = "```orbis-actions";

#[derive(Debug, Clone, PartialEq)]
pub struct ParsedAiResponse {
    pub reply: String,
    pub actions: Vec<OrbisCommand>,
}

#[derive(Deserialize)]
struct Envelope {
    #[serde(default)]
    reply: String,
    #[serde(default)]
    actions: Vec<Value>,
}

pub fn extract_provider_text(val: &Value, is_anthropic: bool) -> Option<String> {
    let text = if is_anthropic {
        val.get("content")?
            .as_array()?
            .iter()
            .filter_map(|b| b.get("text").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join("\n")
    } else {
        val.pointer("/choices/0/message/content")?
            .as_str()?
            .to_string()
    };
    let clean = text.trim().to_string();
    if clean.is_empty() { None } else { Some(clean) }
}

pub fn extract_sse_delta(data: &str, is_anthropic: bool) -> Option<String> {
    let t = data.trim();
    if t.is_empty() || t == "[DONE]" {
        return None;
    }
    let v: Value = serde_json::from_str(t).ok()?;
    let delta = if is_anthropic {
        if v.get("type").and_then(Value::as_str) != Some("content_block_delta") {
            return None;
        }
        v.pointer("/delta/text")?.as_str()?
    } else {
        v.pointer("/choices/0/delta/content")?.as_str()?
    };
    if delta.is_empty() {
        None
    } else {
        Some(delta.to_string())
    }
}

pub fn visible_stream_markdown(raw: &str) -> (&str, bool) {
    if let Some(idx) = raw.find(ACTION_FENCE) {
        return (raw[..idx].trim_end(), true);
    }
    for n in (3..ACTION_FENCE.len()).rev() {
        if raw.ends_with(&ACTION_FENCE[..n]) {
            return (raw[..raw.len() - n].trim_end(), false);
        }
    }
    (raw, false)
}

pub fn parse_ai_response_json(raw: &str) -> ParsedAiResponse {
    if let Some(start) = raw.find(ACTION_FENCE) {
        let reply = raw[..start].trim().to_string();
        let rest = &raw[start + ACTION_FENCE.len()..];
        let body = rest.split("```").next().unwrap_or(rest).trim();
        return ParsedAiResponse {
            reply,
            actions: parse_actions_payload(body),
        };
    }
    let stripped = raw
        .trim()
        .trim_start_matches("```json")
        .trim_start_matches("```")
        .trim_end_matches("```")
        .trim();
    let slice = extract_json_object(stripped);
    if let Ok(env) = serde_json::from_str::<Envelope>(slice)
        && (!env.reply.trim().is_empty() || !env.actions.is_empty())
    {
        let actions = env
            .actions
            .into_iter()
            .filter_map(|v| serde_json::from_value::<OrbisCommand>(v).ok())
            .take(4)
            .collect();
        return ParsedAiResponse {
            reply: env.reply.trim().to_string(),
            actions,
        };
    }
    if let Ok(cmd) = serde_json::from_str::<OrbisCommand>(slice) {
        return ParsedAiResponse {
            reply: String::new(),
            actions: vec![cmd],
        };
    }
    ParsedAiResponse {
        reply: raw.trim().to_string(),
        actions: Vec::new(),
    }
}

fn parse_actions_payload(body: &str) -> Vec<OrbisCommand> {
    if let Ok(arr) = serde_json::from_str::<Vec<Value>>(body) {
        return arr
            .into_iter()
            .filter_map(|v| serde_json::from_value::<OrbisCommand>(v).ok())
            .take(4)
            .collect();
    }
    if let Ok(cmd) = serde_json::from_str::<OrbisCommand>(extract_json_object(body)) {
        return vec![cmd];
    }
    Vec::new()
}

pub async fn call_api_stream(
    provider: AiApiProvider,
    endpoint: &str,
    model: &str,
    api_key: Option<&str>,
    system: &str,
    user_prompt: &str,
    timeout: Duration,
    mut on_delta: impl FnMut(&str),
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
        req = req.header("x-api-key", key).header("anthropic-version", "2023-06-01")
            .json(&json!({ "model": model, "max_tokens": 1024, "stream": true, "system": system, "messages": [{ "role": "user", "content": user_prompt }] }));
    } else {
        if let Some(key) = api_key {
            req = req.bearer_auth(key);
        }
        req = req.json(&json!({ "model": model, "temperature": 0.2, "stream": true, "messages": [{ "role": "system", "content": system }, { "role": "user", "content": user_prompt }] }));
    }
    let mut resp = req
        .send()
        .await
        .map_err(|e| format!("Network error: {e}"))?;
    let status = resp.status();
    if !status.is_success() {
        let raw = resp.text().await.unwrap_or_default();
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
    let (mut buf, mut acc, mut raw_all) = (String::new(), String::new(), String::new());
    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| format!("Stream error: {e}"))?
    {
        let s = String::from_utf8_lossy(&chunk);
        raw_all.push_str(&s);
        buf.push_str(&s);
        while let Some(pos) = buf.find('\n') {
            let line = buf[..pos].trim().to_string();
            buf.drain(..=pos);
            if let Some(data) = line.strip_prefix("data:")
                && let Some(delta) = extract_sse_delta(data, is_anthropic)
            {
                acc.push_str(&delta);
                on_delta(&delta);
            }
        }
    }
    if !acc.trim().is_empty() {
        return Ok(acc.trim().to_string());
    }
    let val: Value =
        serde_json::from_str(&raw_all).map_err(|e| format!("Invalid API response: {e}"))?;
    let text = extract_provider_text(&val, is_anthropic)
        .ok_or_else(|| format!("{} returned empty text", provider.label()))?;
    on_delta(&text);
    Ok(text)
}
