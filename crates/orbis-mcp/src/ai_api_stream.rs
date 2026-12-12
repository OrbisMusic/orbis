use crate::Error;
use crate::ai_engine::{no_redirect_client, read_response_bounded, validate_api_endpoint_for_provider};
use crate::ai_guard::extract_json_object;
use orbis_types::{AiApiProvider, OrbisCommand};
use serde::Deserialize;
use serde_json::{Value, json};
use std::time::Duration;

const ACTION_FENCE: &str = "```orbis-actions";
const MAX_STREAM_BYTES: usize = 512 * 1024;
const MAX_ERROR_BODY_BYTES: usize = 64 * 1024;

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
        val.get("content")?.as_array()?.iter().filter_map(|b| b.get("text").and_then(Value::as_str)).collect::<Vec<_>>().join("\n")
    } else {
        val.pointer("/choices/0/message/content")?.as_str()?.to_string()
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
    if delta.is_empty() { None } else { Some(delta.to_string()) }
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
        return ParsedAiResponse { reply, actions: parse_actions_payload(body) };
    }
    let stripped = raw.trim().trim_start_matches("```json").trim_start_matches("```").trim_end_matches("```").trim();
    let slice = extract_json_object(stripped);
    if let Ok(env) = serde_json::from_str::<Envelope>(slice)
        && (!env.reply.trim().is_empty() || !env.actions.is_empty())
    {
        let actions = env.actions.into_iter().filter_map(|v| serde_json::from_value::<OrbisCommand>(v).ok()).take(4).collect();
        return ParsedAiResponse { reply: env.reply.trim().to_string(), actions };
    }
    if let Ok(cmd) = serde_json::from_str::<OrbisCommand>(slice) {
        return ParsedAiResponse { reply: String::new(), actions: vec![cmd] };
    }
    ParsedAiResponse { reply: raw.trim().to_string(), actions: Vec::new() }
}

fn parse_actions_payload(body: &str) -> Vec<OrbisCommand> {
    if let Ok(arr) = serde_json::from_str::<Vec<Value>>(body) {
        return arr.into_iter().filter_map(|v| serde_json::from_value::<OrbisCommand>(v).ok()).take(4).collect();
    }
    if let Ok(cmd) = serde_json::from_str::<OrbisCommand>(extract_json_object(body)) {
        return vec![cmd];
    }
    Vec::new()
}

#[allow(clippy::too_many_arguments)] // flat request params mirrored by every provider call site
pub async fn call_api_stream(
    provider: AiApiProvider,
    endpoint: &str,
    model: &str,
    api_key: Option<&str>,
    system: &str,
    user_prompt: &str,
    timeout: Duration,
    mut on_delta: impl FnMut(&str),
) -> crate::Result<String> {
    let url = validate_api_endpoint_for_provider(provider, endpoint)?;
    let is_anthropic = provider == AiApiProvider::Anthropic || url.path().trim_end_matches('/').ends_with("/messages");
    let client = no_redirect_client(timeout)?;
    let mut req = client.post(url);
    if is_anthropic {
        let key = api_key.ok_or(Error::MissingAnthropicKey)?;
        req = req
            .header("x-api-key", key)
            .header("anthropic-version", "2023-06-01")
            .json(&json!({ "model": model, "max_tokens": 1024, "stream": true, "system": system, "messages": [{ "role": "user", "content": user_prompt }] }));
    } else {
        if let Some(key) = api_key {
            req = req.bearer_auth(key);
        }
        req = req.json(&json!({ "model": model, "temperature": 0.2, "stream": true, "messages": [{ "role": "system", "content": system }, { "role": "user", "content": user_prompt }] }));
    }
    let mut resp = req.send().await.map_err(Error::Network)?;
    let status = resp.status();
    if !status.is_success() {
        let raw = read_response_bounded(resp, MAX_ERROR_BODY_BYTES).await.unwrap_or_default();
        let detail = serde_json::from_str::<Value>(&raw)
            .ok()
            .and_then(|v| v.pointer("/error/message").and_then(Value::as_str).map(str::to_string))
            .unwrap_or_else(|| "request rejected".into());
        return Err(Error::ApiStatus { provider: provider.label(), status: status.as_u16(), detail });
    }
    let (mut buf, mut acc, mut raw_all) = (Vec::new(), String::new(), Vec::new());
    while let Some(chunk) = resp.chunk().await.map_err(Error::Stream)? {
        // The cap is on what is kept (the text, one pending line, a non-streamed body), not the SSE framing: framing
        // costs ~200 bytes a token, so a total cap cut long answers, and their `orbis-actions` block, without a word.
        if acc.len() > MAX_STREAM_BYTES || buf.len() > MAX_STREAM_BYTES || raw_all.len() > MAX_STREAM_BYTES {
            return Err(Error::AnswerTooLong(provider.label()));
        }
        if acc.is_empty() {
            raw_all.extend_from_slice(&chunk);
        }
        buf.extend_from_slice(&chunk);
        while let Some(line) = take_line(&mut buf) {
            if let Some(data) = line.trim().strip_prefix("data:")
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
    let val: Value = serde_json::from_slice(&raw_all).map_err(Error::InvalidApiResponse)?;
    let text = extract_provider_text(&val, is_anthropic).ok_or(Error::EmptyText(provider.label()))?;
    on_delta(&text);
    Ok(text)
}

/// Pops one complete `\n`-terminated line, decoding only whole lines so multibyte chars split across chunks survive.
fn take_line(buf: &mut Vec<u8>) -> Option<String> {
    let pos = buf.iter().position(|&b| b == b'\n')?;
    let line: Vec<u8> = buf.drain(..=pos).collect();
    Some(String::from_utf8_lossy(&line[..pos]).into_owned())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::take_line;

    #[test]
    fn multibyte_split_across_chunks_survives() {
        let bytes = "data: Việt\n".as_bytes();
        let split = bytes.iter().position(|&b| b == 0xE1).unwrap() + 1; // inside 'ệ'
        let mut buf = bytes[..split].to_vec();
        assert_eq!(take_line(&mut buf), None);
        buf.extend_from_slice(&bytes[split..]);
        assert_eq!(take_line(&mut buf).as_deref(), Some("data: Việt"));
        assert!(buf.is_empty());
    }
}
