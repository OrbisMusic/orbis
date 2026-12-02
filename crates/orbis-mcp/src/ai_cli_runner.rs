use crate::ai_engine::{command_with_parent_path, scrub_all_secret_envs};
use orbis_types::{AiCliKind, AiCliModelPref};
use serde_json::Value;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::mpsc;
use std::time::{Duration, Instant};

const MAX_CLI_STREAM_BYTES: usize = 512 * 1024;
const MAX_CLI_STDERR_BYTES: u64 = 128 * 1024;
const MAX_CLI_PROMPT_ARG_BYTES: usize = 32 * 1024;
const CLI_STREAM_TIMEOUT_SECS: u64 = 90;

pub(crate) fn is_safe_model_id(raw: &str) -> bool {
    let s = raw.trim();
    !s.is_empty()
        && s.len() <= 128
        && !s.starts_with('-')
        && s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b':' | b'/' | b'@' | b'-'))
}

pub(crate) fn is_safe_effort(raw: &str) -> bool {
    matches!(raw.trim().to_ascii_lowercase().as_str(), "low" | "medium" | "high" | "xhigh" | "max" | "ultra")
}

fn safe_argv_prompt(prompt: &str) -> String {
    let mut end = prompt.len().min(MAX_CLI_PROMPT_ARG_BYTES);
    while end > 0 && !prompt.is_char_boundary(end) {
        end -= 1;
    }
    let slice = &prompt[..end];
    if slice.starts_with('-') { format!(" {slice}") } else { slice.to_string() }
}

pub fn build_cli_invocation(kind: AiCliKind, bin: &Path, prompt: &str, pref: Option<&AiCliModelPref>) -> (PathBuf, Vec<String>, Option<String>) {
    let model = pref.map(|p| p.model_id.trim()).filter(|s| is_safe_model_id(s));
    let effort = pref.and_then(|p| p.effort.as_deref()).map(str::trim).filter(|s| is_safe_effort(s));
    match kind {
        AiCliKind::ClaudeCode => {
            let mut args = vec![
                "-p".into(),
                "--output-format".into(),
                "stream-json".into(),
                "--verbose".into(),
                "--include-partial-messages".into(),
                "--no-session-persistence".into(),
                "--tools".into(),
                String::new(),
                "--strict-mcp-config".into(),
                "--permission-mode".into(),
                "dontAsk".into(),
            ];
            if let Some(m) = model {
                args.extend(["--model".into(), m.into()]);
            }
            args.extend(["--effort".into(), effort.unwrap_or("low").into()]);
            (bin.to_path_buf(), args, Some(prompt.to_string()))
        }
        AiCliKind::Agy => {
            let mut args = vec!["--output-format".into(), "stream-json".into(), "--disable-slash-commands".into()];
            if let Some(m) = model {
                let effective = match effort {
                    Some(_) => m.to_string(),
                    None => m.strip_suffix("-xhigh").or_else(|| m.strip_suffix("-high")).map(|stem| format!("{stem}-low")).unwrap_or_else(|| m.to_string()),
                };
                args.extend(["--model".into(), effective, "--effort".into(), effort.unwrap_or("low").into()]);
            } else {
                args.extend(["--effort".into(), effort.unwrap_or("low").into()]);
            }
            args.extend(["-p".into(), safe_argv_prompt(prompt)]);
            (bin.to_path_buf(), args, None)
        }
        AiCliKind::Codex => {
            let mut args = vec!["exec".into(), "--skip-git-repo-check".into(), "--sandbox".into(), "read-only".into(), "-c".into(), "mcp_servers={}".into()];
            if let Some(m) = model {
                args.extend(["-m".into(), m.into()]);
            }
            if let Some(eff) = effort {
                args.extend(["-c".into(), format!("model_reasoning_effort=\"{}\"", eff.to_ascii_lowercase())]);
            }
            args.push("-".into());
            (bin.to_path_buf(), args, Some(prompt.to_string()))
        }
        AiCliKind::DeepSeek => {
            let mut args = Vec::new();
            if let Some(m) = model {
                args.extend(["--model".into(), m.into()]);
            }
            args.extend(["-p".into(), safe_argv_prompt(prompt)]);
            (bin.to_path_buf(), args, None)
        }
    }
}

pub fn build_mcp_register_command(kind: AiCliKind, cli_bin: &Path, orbis_bin: &Path) -> Option<(PathBuf, Vec<String>)> {
    let orbis = orbis_bin.to_string_lossy().into_owned();
    let args = match kind {
        AiCliKind::ClaudeCode => vec!["mcp".into(), "add".into(), "--scope".into(), "user".into(), "orbis-music".into(), "--".into(), orbis, "mcp".into()],
        AiCliKind::Agy | AiCliKind::Codex => vec!["mcp".into(), "add".into(), "orbis-music".into(), "--".into(), orbis, "mcp".into()],
        AiCliKind::DeepSeek => return None,
    };
    Some((cli_bin.to_path_buf(), args))
}

pub fn register_mcp_in_cli(kind: AiCliKind, cli_bin: &Path, orbis_bin: &Path) -> Result<String, String> {
    let Some((bin, args)) = build_mcp_register_command(kind, cli_bin, orbis_bin) else {
        return Err(format!("{} does not expose an automated MCP registration CLI", kind.label()));
    };
    let (ok, out, err) = run_simple_subprocess(&bin, &args, Duration::from_secs(10))?;
    if ok {
        Ok(format!("Connected Orbis MCP in {}", kind.label()))
    } else {
        let msg = if !err.trim().is_empty() { err } else { out };
        let short: String = msg.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("registration failed").chars().take(90).collect();
        Err(format!("{} MCP register failed: {short}", kind.label()))
    }
}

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

pub fn call_cli_text(kind: AiCliKind, bin: &Path, prompt: &str, pref: Option<&AiCliModelPref>) -> Result<String, String> {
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

pub fn call_cli_stream(kind: AiCliKind, bin: &Path, prompt: &str, pref: Option<&AiCliModelPref>, mut on_delta: impl FnMut(&str)) -> Result<String, String> {
    let (exe, args, stdin_data) = build_cli_invocation(kind, bin, prompt, pref);
    let mut cmd = command_with_parent_path(&exe);
    scrub_unrelated_cli_keys(kind, &mut cmd);
    cmd.args(&args)
        .current_dir(std::env::temp_dir())
        .stdin(if stdin_data.is_some() { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| format!("Failed to start {}: {e}", exe.display()))?;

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
        while let Ok(line) = line_rx.try_recv() {
            consume(line, &mut acc, &mut fallback_final, &mut raw_lines);
        }
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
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
                return Err(format!("{} error: {msg}", kind.label()));
            }
            let final_text = if !acc.trim().is_empty() {
                acc.trim().to_string()
            } else if let Some(f) = fallback_final {
                on_delta(&f);
                f.trim().to_string()
            } else {
                String::new()
            };
            return if final_text.is_empty() { Err(format!("{} returned empty response", kind.label())) } else { Ok(final_text) };
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!("{} timed out after {CLI_STREAM_TIMEOUT_SECS}s", kind.label()));
        }
        if let Ok(line) = line_rx.recv_timeout(Duration::from_millis(30)) {
            consume(line, &mut acc, &mut fallback_final, &mut raw_lines);
        }
    }
}

fn run_simple_subprocess(bin: &Path, args: &[String], timeout: Duration) -> Result<(bool, String, String), String> {
    let mut cmd = command_with_parent_path(bin);
    scrub_all_secret_envs(&mut cmd);
    cmd.args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| format!("Failed to start {}: {e}", bin.display()))?;
    let out_h = child.stdout.take().map(|s| {
        std::thread::spawn(move || {
            let mut b = Vec::new();
            let _ = s.take(MAX_CLI_STDERR_BYTES).read_to_end(&mut b);
            b
        })
    });
    let err_h = child.stderr.take().map(|s| {
        std::thread::spawn(move || {
            let mut b = Vec::new();
            let _ = s.take(MAX_CLI_STDERR_BYTES).read_to_end(&mut b);
            b
        })
    });
    let deadline = Instant::now() + timeout;
    let status = loop {
        if let Some(st) = child.try_wait().map_err(|e| e.to_string())? {
            break st;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err("Command timed out".into());
        }
        std::thread::sleep(Duration::from_millis(25));
    };
    let stdout = out_h.and_then(|h| h.join().ok()).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
    let stderr = err_h.and_then(|h| h.join().ok()).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
    Ok((status.success(), stdout, stderr))
}
