use crate::ai_engine::command_with_parent_path;
use orbis_types::AiCliKind;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};

pub fn build_cli_invocation(kind: AiCliKind, bin: &Path, prompt: &str) -> (PathBuf, Vec<String>, Option<String>) {
    match kind {
        AiCliKind::ClaudeCode => (
            bin.to_path_buf(),
            vec!["-p".into(), "--output-format".into(), "text".into(), "--no-session-persistence".into(), "--tools".into(), String::new()],
            Some(prompt.to_string()),
        ),
        AiCliKind::Agy => (
            bin.to_path_buf(),
            vec!["--output-format".into(), "text".into(), "--disable-slash-commands".into(), "-p".into(), prompt.to_string()],
            None,
        ),
        AiCliKind::Codex => (
            bin.to_path_buf(),
            vec!["exec".into(), "--skip-git-repo-check".into(), "-".into()],
            Some(prompt.to_string()),
        ),
        AiCliKind::DeepSeek => (bin.to_path_buf(), vec!["-p".into(), prompt.to_string()], None),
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
    let (ok, out, err) = run_subprocess_with_timeout(&bin, &args, None, Duration::from_secs(10))?;
    if ok {
        Ok(format!("Connected Orbis MCP in {}", kind.label()))
    } else {
        let msg = if !err.trim().is_empty() { err } else { out };
        let short: String = msg.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("registration failed").chars().take(90).collect();
        Err(format!("{} MCP register failed: {short}", kind.label()))
    }
}

pub fn call_cli_text(kind: AiCliKind, bin: &Path, prompt: &str) -> Result<String, String> {
    let (exe, args, stdin_data) = build_cli_invocation(kind, bin, prompt);
    let (ok, stdout, stderr) = run_subprocess_with_timeout(&exe, &args, stdin_data.as_deref(), Duration::from_secs(45))?;
    if !ok {
        let src = if stderr.trim().is_empty() { &stdout } else { &stderr };
        let msg: String = src.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("non-zero exit").chars().take(120).collect();
        return Err(format!("{} error: {msg}", kind.label()));
    }
    let clean = stdout.trim().to_string();
    if clean.is_empty() { Err(format!("{} returned empty response", kind.label())) } else { Ok(clean) }
}

fn run_subprocess_with_timeout(bin: &Path, args: &[String], stdin_data: Option<&str>, timeout: Duration) -> Result<(bool, String, String), String> {
    let mut cmd = command_with_parent_path(bin);
    cmd.args(args)
        .stdin(if stdin_data.is_some() { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| format!("Failed to start {}: {e}", bin.display()))?;
    if let Some(payload) = stdin_data
        && let Some(mut sin) = child.stdin.take()
    {
        let _ = sin.write_all(payload.as_bytes());
    }
    let out_h = child.stdout.take().map(|mut s| std::thread::spawn(move || { let mut b = Vec::new(); let _ = s.read_to_end(&mut b); b }));
    let err_h = child.stderr.take().map(|mut s| std::thread::spawn(move || { let mut b = Vec::new(); let _ = s.read_to_end(&mut b); b }));
    let deadline = Instant::now() + timeout;
    let status = loop {
        if let Some(st) = child.try_wait().map_err(|e| e.to_string())? { break st; }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err("AI CLI timed out".into());
        }
        std::thread::sleep(Duration::from_millis(30));
    };
    let stdout = out_h.and_then(|h| h.join().ok()).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
    let stderr = err_h.and_then(|h| h.join().ok()).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
    Ok((status.success(), stdout, stderr))
}
