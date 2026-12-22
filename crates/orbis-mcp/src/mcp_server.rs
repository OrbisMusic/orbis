use crate::prompts::{builtin_prompts, render_prompt_messages};
use crate::resources::{URI_ACTIVE_DECK, URI_FIDELITY_LEDGER, URI_NOW_PLAYING, URI_QUEUE, list_resources, read_resource, updated_uris_for_event};
use crate::tools::{dispatch_tool, tool_schemas};
use orbis_control::CoreHandle;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::sync::Arc;
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::Mutex;

const MAX_STDIO_LINE_BYTES: usize = 1_048_576;

fn is_valid_resource_uri(uri: &str) -> bool {
    matches!(uri, URI_NOW_PLAYING | URI_FIDELITY_LEDGER | URI_QUEUE | URI_ACTIVE_DECK)
}

/// Reads one `\n`-terminated line; `Some(None)` means the line exceeded `max_bytes` and was discarded.
async fn read_bounded_line<R: AsyncBufRead + Unpin>(reader: &mut R, max_bytes: usize) -> std::io::Result<Option<Option<String>>> {
    let mut buf = Vec::new();
    let mut exceeded = false;
    loop {
        let available = reader.fill_buf().await?;
        if available.is_empty() {
            return Ok(if buf.is_empty() && !exceeded {
                None
            } else if exceeded {
                Some(None)
            } else {
                Some(Some(String::from_utf8_lossy(&buf).into_owned()))
            });
        }
        if let Some(pos) = available.iter().position(|&b| b == b'\n') {
            if !exceeded && buf.len().saturating_add(pos) <= max_bytes {
                buf.extend_from_slice(&available[..pos]);
            } else {
                exceeded = true;
            }
            reader.consume(pos + 1);
            return Ok(Some(if exceeded { None } else { Some(String::from_utf8_lossy(&buf).into_owned()) }));
        }
        let len = available.len();
        if !exceeded && buf.len().saturating_add(len) <= max_bytes {
            buf.extend_from_slice(available);
        } else {
            exceeded = true;
            buf.clear();
        }
        reader.consume(len);
    }
}

async fn write_json_line(stdout: &Mutex<tokio::io::Stdout>, val: &Value) -> crate::Result<()> {
    let mut out = serde_json::to_string(val)?;
    out.push('\n');
    let mut w = stdout.lock().await;
    w.write_all(out.as_bytes()).await?;
    w.flush().await?;
    Ok(())
}

/// Model Context Protocol (MCP) server state handling tools, resources, prompts, and live push subscriptions.
#[derive(Clone)]
pub struct OrbisMcpServer {
    core: CoreHandle,
    subscriptions: Arc<Mutex<HashSet<String>>>,
}

impl OrbisMcpServer {
    pub fn new(core: CoreHandle) -> Self {
        Self { core, subscriptions: Arc::new(Mutex::new(HashSet::new())) }
    }

    pub fn core(&self) -> &CoreHandle {
        &self.core
    }

    /// Processes a single JSON-RPC 2.0 MCP request and returns an optional JSON-RPC response.
    pub async fn handle_rpc(&self, req: Value) -> Option<Value> {
        let id = req.get("id").cloned();
        let method = req.get("method").and_then(Value::as_str).unwrap_or("");
        let params = req.get("params").cloned().unwrap_or_else(|| json!({}));

        let result: Result<Value, (i64, String)> = match method {
            "initialize" => Ok(json!({
                "protocolVersion": "2025-03-26",
                "capabilities": {
                    "tools": { "listChanged": false },
                    "resources": { "subscribe": true, "listChanged": false },
                    "prompts": { "listChanged": false }
                },
                "serverInfo": { "name": "orbis-music", "version": orbis_types::APP_VERSION }
            })),
            "notifications/initialized" => return None,
            "ping" => Ok(json!({})),
            "tools/list" => Ok(json!({ "tools": tool_schemas() })),
            "tools/call" => {
                let name = params.get("name").and_then(Value::as_str).unwrap_or("");
                let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
                let resp = dispatch_tool(&self.core, name, args).await;
                let text = serde_json::to_string_pretty(&orbis_control::response_json(&resp)).unwrap_or_default();
                let is_error = matches!(resp, orbis_types::OrbisResponse::Error { .. });
                Ok(json!({
                    "content": [{ "type": "text", "text": text }],
                    "isError": is_error
                }))
            }
            "resources/list" => Ok(json!({ "resources": list_resources() })),
            "resources/read" => {
                let uri = params.get("uri").and_then(Value::as_str).unwrap_or("");
                match read_resource(&self.core, uri).await {
                    Ok(val) => Ok(json!({
                        "contents": [{
                            "uri": uri,
                            "mimeType": "application/json",
                            "text": serde_json::to_string_pretty(&val).unwrap_or_default()
                        }]
                    })),
                    Err(e) => Err((-32602, e.to_string())),
                }
            }
            "resources/subscribe" => {
                let uri = params.get("uri").and_then(Value::as_str).unwrap_or("");
                if !is_valid_resource_uri(uri) {
                    Err((-32602, format!("unknown resource uri: {uri}")))
                } else {
                    self.subscriptions.lock().await.insert(uri.to_string());
                    Ok(json!({}))
                }
            }
            "resources/unsubscribe" => {
                if let Some(uri) = params.get("uri").and_then(Value::as_str) {
                    self.subscriptions.lock().await.remove(uri);
                }
                Ok(json!({}))
            }
            "prompts/list" => Ok(json!({ "prompts": builtin_prompts() })),
            "prompts/get" => {
                let name = params.get("name").and_then(Value::as_str).unwrap_or("");
                let arg = params.get("arguments").and_then(Value::as_object).and_then(|m| m.values().next()).and_then(Value::as_str);
                match render_prompt_messages(name, arg) {
                    Some(msg) => Ok(json!({
                        "messages": [{ "role": "user", "content": { "type": "text", "text": msg } }]
                    })),
                    None => Err((-32602, format!("unknown prompt: {name}"))),
                }
            }
            _ => Err((-32601, format!("method not found: {method}"))),
        };

        let id = id?;
        Some(match result {
            Ok(res) => json!({ "jsonrpc": "2.0", "id": id, "result": res }),
            Err((code, message)) => json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } }),
        })
    }

    /// Runs the MCP server over `Stdio` with live `notifications/resources/updated` push.
    pub async fn serve_stdio(&self) -> crate::Result<()> {
        let stdout = Arc::new(Mutex::new(tokio::io::stdout()));
        let events_rx = self.core.subscribe_events();
        let subs = Arc::clone(&self.subscriptions);
        // Dedicated reader task: a partially read line is never lost when select! picks an event instead.
        let (line_tx, mut line_rx) = tokio::sync::mpsc::channel::<Option<String>>(16);
        tokio::spawn(async move {
            let mut stdin = BufReader::new(tokio::io::stdin());
            while let Ok(Some(line)) = read_bounded_line(&mut stdin, MAX_STDIO_LINE_BYTES).await {
                if line_tx.send(line).await.is_err() {
                    break;
                }
            }
        });

        loop {
            tokio::select! {
                line = line_rx.recv() => {
                    let Some(line) = line else { break };
                    let Some(raw) = line else {
                        let err = json!({ "jsonrpc": "2.0", "id": null, "error": { "code": -32600, "message": format!("request exceeds {MAX_STDIO_LINE_BYTES} byte limit") } });
                        write_json_line(&stdout, &err).await?;
                        continue;
                    };
                    if raw.trim().is_empty() { continue; }
                    let resp = match serde_json::from_str::<Value>(&raw) {
                        Ok(req) => self.handle_rpc(req).await,
                        Err(e) => Some(json!({ "jsonrpc": "2.0", "id": null, "error": { "code": -32700, "message": format!("parse error: {e}") } })),
                    };
                    if let Some(resp) = resp {
                        write_json_line(&stdout, &resp).await?;
                    }
                }
                ev = events_rx.recv() => {
                    let Ok(event) = ev else { break };
                    let notes = {
                        let guard = subs.lock().await;
                        updated_uris_for_event(&event, &guard)
                    };
                    for n in notes {
                        write_json_line(&stdout, &n).await?;
                    }
                }
            }
        }
        Ok(())
    }

    /// Evaluates pending subscription notifications for one `CoreEvent` (used by HTTP SSE & tests).
    pub async fn notifications_for_event(&self, ev: &orbis_types::CoreEvent) -> Vec<Value> {
        let guard = self.subscriptions.lock().await;
        updated_uris_for_event(ev, &guard)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::read_bounded_line;

    #[tokio::test]
    async fn oversized_line_is_flagged_and_next_line_survives() {
        let mut input: &[u8] = b"0123456789abcdef\n{\"ok\":1}\n";
        assert_eq!(read_bounded_line(&mut input, 10).await.unwrap(), Some(None));
        assert_eq!(read_bounded_line(&mut input, 10).await.unwrap(), Some(Some("{\"ok\":1}".into())));
        assert_eq!(read_bounded_line(&mut input, 10).await.unwrap(), None);
    }
}
