use super::{MAX_CLI_STDERR_BYTES, build_cli_invocation};
use crate::Error;
use crate::ai_engine::command_with_parent_path;
use orbis_types::{AiCliKind, AiCliModelPref};
use serde_json::Value;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::Stdio;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc,
};
use std::time::{Duration, Instant};

const MAX_CLI_STREAM_BYTES: usize = 512 * 1024;
const CLI_STREAM_TIMEOUT_SECS: u64 = 90;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CliStreamChunk {
    Delta(String),
    Final(String),
}

pub fn parse_cli_stream_line(kind: AiCliKind, line: &str) -> Option<CliStreamChunk> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return None;
    }
    match kind {
        AiCliKind::ClaudeCode => {
            let v: Value = serde_json::from_str(trimmed).ok()?;
            match v.get("type").and_then(Value::as_str)? {
                "stream_event" if v.pointer("/event/type").and_then(Value::as_str) == Some("content_block_delta") => {
                    v.pointer("/event/delta/text").and_then(Value::as_str).filter(|s| !s.is_empty()).map(|s| CliStreamChunk::Delta(s.to_string()))
                }
                "result" => v.get("result").and_then(Value::as_str).filter(|s| !s.is_empty()).map(|s| CliStreamChunk::Final(s.to_string())),
                _ => None,
            }
        }
        AiCliKind::Agy => {
            let v: Value = serde_json::from_str(trimmed).ok()?;
            match v.get("event").and_then(Value::as_str)? {
                "step_update" if v.pointer("/step_update/step_type").and_then(Value::as_str) == Some("agent_response") => {
                    v.pointer("/step_update/text_delta").and_then(Value::as_str).filter(|s| !s.is_empty()).map(|s| CliStreamChunk::Delta(s.to_string()))
                }
                "result" => v.pointer("/result/response").and_then(Value::as_str).filter(|s| !s.is_empty()).map(|s| CliStreamChunk::Final(s.to_string())),
                _ => None,
            }
        }
        AiCliKind::Codex | AiCliKind::DeepSeek => Some(CliStreamChunk::Delta(line.to_string())),
    }
}

pub fn call_cli_text(kind: AiCliKind, bin: &Path, prompt: &str, pref: Option<&AiCliModelPref>) -> crate::Result<String> {
    call_cli_stream(kind, bin, prompt, pref, |_| {})
}

fn scrub_unrelated_cli_keys(kind: AiCliKind, cmd: &mut std::process::Command) {
    let keep = match kind {
        AiCliKind::ClaudeCode => Some("ANTHROPIC_API_KEY"),
        AiCliKind::Codex => Some("OPENAI_API_KEY"),
        AiCliKind::DeepSeek => Some("DEEPSEEK_API_KEY"),
        AiCliKind::Agy => Some("GEMINI_API_KEY"),
    };
    for var in ["ANTHROPIC_API_KEY", "OPENAI_API_KEY", "DEEPSEEK_API_KEY", "GEMINI_API_KEY"] {
        if keep != Some(var) {
            cmd.env_remove(var);
        }
    }
}

pub fn call_cli_stream(kind: AiCliKind, bin: &Path, prompt: &str, pref: Option<&AiCliModelPref>, on_delta: impl FnMut(&str)) -> crate::Result<String> {
    call_cli_stream_cancellable(kind, bin, prompt, pref, None, on_delta)
}

pub fn call_cli_stream_cancellable(
    kind: AiCliKind,
    bin: &Path,
    prompt: &str,
    pref: Option<&AiCliModelPref>,
    cancel: Option<Arc<AtomicBool>>,
    mut on_delta: impl FnMut(&str),
) -> crate::Result<String> {
    if cancel.as_ref().is_some_and(|c| c.load(Ordering::Relaxed)) {
        return Err(Error::Cancelled);
    }
    let (exe, args, stdin_data) = build_cli_invocation(kind, bin, prompt, pref);
    let mut cmd = command_with_parent_path(&exe);
    scrub_unrelated_cli_keys(kind, &mut cmd);
    cmd.args(&args)
        .current_dir(std::env::temp_dir())
        .stdin(if stdin_data.is_some() { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|source| Error::Spawn { bin: exe.clone(), source })?;

    // Spawn bounded stdout/stderr readers AND stdin writer concurrently to avoid pipe deadlocks.
    let (line_tx, line_rx) = mpsc::channel::<String>();
    let out_h = child.stdout.take().map(|s| {
        std::thread::spawn(move || {
            // Cap each line, not the whole stream: stream-json wraps every few tokens in ~300 bytes, so a total
            // cap cut long answers short and left the child blocked on a full pipe until the timeout.
            let mut reader = BufReader::new(s);
            let mut buf = Vec::new();
            while (&mut reader).take(MAX_CLI_STREAM_BYTES as u64).read_until(b'\n', &mut buf).ok().filter(|&n| n > 0).is_some() {
                let line = String::from_utf8_lossy(&buf).into_owned();
                buf.clear();
                if line_tx.send(line).is_err() {
                    break;
                }
            }
        })
    });
    let err_h = child.stderr.take().map(|s| {
        std::thread::spawn(move || {
            let mut b = Vec::new();
            let _ = s.take(MAX_CLI_STDERR_BYTES).read_to_end(&mut b);
            b
        })
    });
    if let Some(payload) = stdin_data
        && let Some(mut sin) = child.stdin.take()
    {
        std::thread::spawn(move || {
            let _ = sin.write_all(payload.as_bytes());
        });
    }

    let deadline = Instant::now() + Duration::from_secs(CLI_STREAM_TIMEOUT_SECS);
    let (mut acc, mut fallback_final, mut raw_lines) = (String::new(), None::<String>, String::new());
    let mut consume = |line: String, acc: &mut String, fb: &mut Option<String>, raw: &mut String| {
        if raw.len() + line.len() <= MAX_CLI_STREAM_BYTES {
            raw.push_str(&line);
        }
        match parse_cli_stream_line(kind, &line) {
            Some(CliStreamChunk::Delta(d)) if acc.len() + d.len() <= MAX_CLI_STREAM_BYTES => {
                acc.push_str(&d);
                on_delta(&d);
            }
            Some(CliStreamChunk::Final(f)) if f.len() <= MAX_CLI_STREAM_BYTES => {
                *fb = Some(f);
            }
            _ => {}
        }
    };

    loop {
        if cancel.as_ref().is_some_and(|c| c.load(Ordering::Relaxed)) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(Error::Cancelled);
        }
        while let Ok(line) = line_rx.try_recv() {
            consume(line, &mut acc, &mut fallback_final, &mut raw_lines);
        }
        if let Some(status) = child.try_wait()? {
            if let Some(h) = out_h {
                let _ = h.join();
            }
            while let Ok(line) = line_rx.try_recv() {
                consume(line, &mut acc, &mut fallback_final, &mut raw_lines);
            }
            let stderr = err_h.and_then(|h| h.join().ok()).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
            if !status.success() {
                let src = if stderr.trim().is_empty() { &raw_lines } else { &stderr };
                let msg: String = src.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("non-zero exit").chars().take(120).collect();
                return Err(Error::CliFailed { cli: kind.label(), detail: msg });
            }
            let final_text = if !acc.trim().is_empty() {
                acc.trim().to_string()
            } else if let Some(f) = fallback_final {
                on_delta(&f);
                f.trim().to_string()
            } else {
                String::new()
            };
            return if final_text.is_empty() { Err(Error::CliEmpty(kind.label())) } else { Ok(final_text) };
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err(Error::CliTimeout { cli: kind.label(), secs: CLI_STREAM_TIMEOUT_SECS });
        }
        if let Ok(line) = line_rx.recv_timeout(Duration::from_millis(30)) {
            consume(line, &mut acc, &mut fallback_final, &mut raw_lines);
        }
    }
}
