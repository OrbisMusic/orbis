mod stream;

use crate::ai_engine::{command_with_parent_path, scrub_all_secret_envs};
use orbis_types::{AiCliKind, AiCliModelPref};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};
pub use stream::{CliStreamChunk, call_cli_stream, call_cli_text, parse_cli_stream_line};

pub(super) const MAX_CLI_STDERR_BYTES: u64 = 128 * 1024;
const MAX_CLI_PROMPT_ARG_BYTES: usize = 32 * 1024;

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
