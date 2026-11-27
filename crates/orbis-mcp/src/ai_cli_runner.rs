use crate::ai_engine::command_with_parent_path;
use orbis_types::{AiCliKind, AiCliModelPref};
use serde_json::Value;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::mpsc;
use std::time::{Duration, Instant};

pub fn build_cli_invocation(
    kind: AiCliKind,
    bin: &Path,
    prompt: &str,
    pref: Option<&AiCliModelPref>,
) -> (PathBuf, Vec<String>, Option<String>) {
    let model = pref.map(|p| p.model_id.trim()).filter(|s| !s.is_empty());
    let effort = pref.and_then(|p| p.effort.as_deref()).map(str::trim).filter(|s| !s.is_empty());
    match kind {
        AiCliKind::ClaudeCode => {
            let mut args = vec![
                "-p".into(), "--output-format".into(), "stream-json".into(), "--verbose".into(),
                "--include-partial-messages".into(), "--no-session-persistence".into(), "--tools".into(), String::new(),
            ];
            if let Some(m) = model { args.push("--model".into()); args.push(m.into()); }
            args.push("--effort".into());
            args.push(effort.unwrap_or("low").into());
            (bin.to_path_buf(), args, Some(prompt.to_string()))
        }
        AiCliKind::Agy => {
            let mut args = vec!["--output-format".into(), "stream-json".into(), "--disable-slash-commands".into()];
            if let Some(m) = model {
                args.push("--model".into());
                args.push(m.into());
            } else {
                args.push("--effort".into());
                args.push(effort.unwrap_or("low").into());
            }
            if let Some(eff) = effort && model.is_some() {
                args.push("--effort".into());
                args.push(eff.into());
            }
            args.push("-p".into());
            args.push(prompt.to_string());
            (bin.to_path_buf(), args, None)
        }
        AiCliKind::Codex => {
            let mut args = vec!["exec".into(), "--skip-git-repo-check".into()];
            if let Some(m) = model { args.push("-m".into()); args.push(m.into()); }
            if let Some(eff) = effort {
                args.push("-c".into());
                args.push(format!("model_reasoning_effort=\"{eff}\""));
            }
            args.push("-".into());
            (bin.to_path_buf(), args, Some(prompt.to_string()))
        }
        AiCliKind::DeepSeek => {
            let mut args = Vec::new();
            if let Some(m) = model { args.push("--model".into()); args.push(m.into()); }
            args.push("-p".into());
            args.push(prompt.to_string());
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
    if trimmed.is_empty() { return None; }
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
        AiCliKind::Codex | AiCliKind::DeepSeek => Some(CliStreamChunk::Delta(format!("{line}"))),
    }
}

pub fn call_cli_text(kind: AiCliKind, bin: &Path, prompt: &str, pref: Option<&AiCliModelPref>) -> Result<String, String> {
    call_cli_stream(kind, bin, prompt, pref, |_| {})
}

pub fn call_cli_stream(
    kind: AiCliKind,
    bin: &Path,
    prompt: &str,
    pref: Option<&AiCliModelPref>,
    mut on_delta: impl FnMut(&str),
) -> Result<String, String> {
    let (exe, args, stdin_data) = build_cli_invocation(kind, bin, prompt, pref);
    let mut cmd = command_with_parent_path(&exe);
    cmd.args(&args)
        .current_dir(std::env::temp_dir())
        .stdin(if stdin_data.is_some() { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| format!("Failed to start {}: {e}", exe.display()))?;
    if let Some(payload) = stdin_data
        && let Some(mut sin) = child.stdin.take()
    {
        let _ = sin.write_all(payload.as_bytes());
    }
    let (line_tx, line_rx) = mpsc::channel::<String>();
    let out_h = child.stdout.take().map(|s| {
        std::thread::spawn(move || {
            let mut reader = BufReader::new(s);
            let mut buf = String::new();
            while reader.read_line(&mut buf).ok().filter(|&n| n > 0).is_some() {
                if line_tx.send(std::mem::take(&mut buf)).is_err() { break; }
            }
        })
    });
    let err_h = child.stderr.take().map(|mut s| std::thread::spawn(move || { let mut b = Vec::new(); let _ = s.read_to_end(&mut b); b }));

    let deadline = Instant::now() + Duration::from_secs(45);
    let (mut acc, mut fallback_final, mut raw_lines) = (String::new(), None::<String>, String::new());
    loop {
        while let Ok(line) = line_rx.try_recv() {
            raw_lines.push_str(&line);
            match parse_cli_stream_line(kind, &line) {
                Some(CliStreamChunk::Delta(d)) => { acc.push_str(&d); on_delta(&d); }
                Some(CliStreamChunk::Final(f)) => { fallback_final = Some(f); }
                None => {}
            }
        }
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            if let Some(h) = out_h { let _ = h.join(); }
            while let Ok(line) = line_rx.try_recv() {
                raw_lines.push_str(&line);
                match parse_cli_stream_line(kind, &line) {
                    Some(CliStreamChunk::Delta(d)) => { acc.push_str(&d); on_delta(&d); }
                    Some(CliStreamChunk::Final(f)) => { fallback_final = Some(f); }
                    None => {}
                }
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
            return Err(format!("{} timed out after 45s", kind.label()));
        }
        let _ = line_rx.recv_timeout(Duration::from_millis(30)).map(|line| {
            raw_lines.push_str(&line);
            match parse_cli_stream_line(kind, &line) {
                Some(CliStreamChunk::Delta(d)) => { acc.push_str(&d); on_delta(&d); }
                Some(CliStreamChunk::Final(f)) => { fallback_final = Some(f); }
                None => {}
            }
        });
    }
}

fn run_simple_subprocess(bin: &Path, args: &[String], timeout: Duration) -> Result<(bool, String, String), String> {
    let mut cmd = command_with_parent_path(bin);
    cmd.args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| format!("Failed to start {}: {e}", bin.display()))?;
    let out_h = child.stdout.take().map(|mut s| std::thread::spawn(move || { let mut b = Vec::new(); let _ = s.read_to_end(&mut b); b }));
    let err_h = child.stderr.take().map(|mut s| std::thread::spawn(move || { let mut b = Vec::new(); let _ = s.read_to_end(&mut b); b }));
    let deadline = Instant::now() + timeout;
    let status = loop {
        if let Some(st) = child.try_wait().map_err(|e| e.to_string())? { break st; }
        if Instant::now() >= deadline { let _ = child.kill(); let _ = child.wait(); return Err("Command timed out".into()); }
        std::thread::sleep(Duration::from_millis(25));
    };
    let stdout = out_h.and_then(|h| h.join().ok()).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
    let stderr = err_h.and_then(|h| h.join().ok()).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
    Ok((status.success(), stdout, stderr))
}
