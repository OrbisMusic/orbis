// Calls libc `geteuid` (an OS API) to trust only CLIs owned by root or this user.
#![allow(unsafe_code)]

use super::DetectedCli;
use orbis_types::AiCliKind;
use std::collections::HashSet;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const SENSITIVE_CHILD_ENVS: &[&str] = &["ORBIS_MCP_TOKEN", "ORBIS_AI_API_KEY", "ANTHROPIC_API_KEY", "OPENAI_API_KEY", "DEEPSEEK_API_KEY", "GEMINI_API_KEY"];

fn search_dirs() -> Vec<PathBuf> {
    let (mut out, mut seen) = (Vec::new(), HashSet::new());
    let mut push = |p: PathBuf| {
        if p.is_absolute() && seen.insert(p.clone()) {
            out.push(p);
        }
    };
    if let Some(paths) = std::env::var_os("PATH") {
        for p in std::env::split_paths(&paths) {
            push(p);
        }
    }
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        for rel in [".local/bin", ".cargo/bin", ".bun/bin", ".volta/bin", ".npm-global/bin", "bin"] {
            push(home.join(rel));
        }
        if let Ok(rd) = std::fs::read_dir(home.join(".nvm/versions/node")) {
            let mut vers: Vec<PathBuf> = rd.flatten().map(|e| e.path().join("bin")).collect();
            vers.sort();
            vers.reverse();
            for p in vers {
                push(p);
            }
        }
    }
    for sys in ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"] {
        push(PathBuf::from(sys));
    }
    out
}

pub(crate) fn is_trusted_executable(path: &Path) -> bool {
    if !path.is_absolute() {
        return false;
    }
    let Ok(meta) = std::fs::metadata(path) else { return false };
    if !meta.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        let mode = meta.permissions().mode();
        if (mode & 0o111) == 0 || (mode & 0o002) != 0 {
            return false;
        }
        // SAFETY: `geteuid` has this exact libc signature.
        unsafe extern "C" {
            fn geteuid() -> u32;
        }
        // SAFETY: `geteuid` takes no arguments, cannot fail and touches no memory of ours.
        let uid = unsafe { geteuid() };
        if meta.uid() != 0 && meta.uid() != uid {
            return false;
        }
        if let Some(parent) = path.parent()
            && let Ok(pm) = std::fs::metadata(parent)
            && (pm.permissions().mode() & 0o002) != 0
        {
            return false;
        }
        true
    }
    #[cfg(not(unix))]
    {
        true
    }
}

pub fn command_with_parent_path(path: &Path) -> Command {
    let mut cmd = Command::new(path);
    cmd.env_remove("ORBIS_MCP_TOKEN");
    cmd.env_remove("ORBIS_AI_API_KEY");
    if let Some(parent) = path.parent() {
        let mut dirs = vec![parent.to_path_buf()];
        if let Some(existing) = std::env::var_os("PATH") {
            dirs.extend(std::env::split_paths(&existing).filter(|p| p.is_absolute()));
        }
        if let Ok(joined) = std::env::join_paths(dirs) {
            cmd.env("PATH", joined);
        }
    }
    cmd
}

pub(crate) fn scrub_all_secret_envs(cmd: &mut Command) {
    for var in SENSITIVE_CHILD_ENVS {
        cmd.env_remove(var);
    }
}

pub fn probe_cli_version(path: &Path) -> Option<String> {
    let mut cmd = command_with_parent_path(path);
    scrub_all_secret_envs(&mut cmd);
    cmd.arg("--version").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().ok()?;
    let out_h = child.stdout.take().map(|s| {
        std::thread::spawn(move || {
            let mut b = Vec::new();
            let _ = s.take(64 * 1024).read_to_end(&mut b);
            b
        })
    });
    let err_h = child.stderr.take().map(|s| {
        std::thread::spawn(move || {
            let mut b = Vec::new();
            let _ = s.take(64 * 1024).read_to_end(&mut b);
            b
        })
    });
    let deadline = Instant::now() + Duration::from_millis(2_000);
    let status = loop {
        if let Ok(Some(st)) = child.try_wait() {
            break st;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
        std::thread::sleep(Duration::from_millis(25));
    };
    if !status.success() {
        return None;
    }
    let stdout = out_h.and_then(|h| h.join().ok()).unwrap_or_default();
    let stderr = err_h.and_then(|h| h.join().ok()).unwrap_or_default();
    let text = String::from_utf8_lossy(if stdout.is_empty() { &stderr } else { &stdout });
    text.lines().map(str::trim).find(|l| !l.is_empty()).map(|s| s.chars().take(48).collect())
}

pub fn detect_local_clis() -> Vec<DetectedCli> {
    let dirs = search_dirs();
    AiCliKind::ALL
        .into_iter()
        .map(|kind| {
            let bin = dirs.iter().map(|d| d.join(kind.binary())).find(|p| is_trusted_executable(p));
            let version = bin.as_deref().and_then(probe_cli_version);
            DetectedCli { kind, installed: bin.is_some(), binary_path: bin, version }
        })
        .collect()
}
