use super::DetectedCli;
use orbis_types::AiCliKind;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

fn search_dirs() -> Vec<PathBuf> {
    let (mut out, mut seen) = (Vec::new(), HashSet::new());
    let mut push = |p: PathBuf| {
        if seen.insert(p.clone()) {
            out.push(p);
        }
    };
    if let Some(paths) = std::env::var_os("PATH") {
        for p in std::env::split_paths(&paths) {
            push(p);
        }
    }
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        for rel in [
            ".local/bin",
            ".cargo/bin",
            ".bun/bin",
            ".volta/bin",
            ".npm-global/bin",
            "bin",
        ] {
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

fn is_executable(path: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        (meta.permissions().mode() & 0o111) != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}

pub fn command_with_parent_path(path: &Path) -> Command {
    let mut cmd = Command::new(path);
    if let Some(parent) = path.parent() {
        let mut dirs = vec![parent.to_path_buf()];
        if let Some(existing) = std::env::var_os("PATH") {
            dirs.extend(std::env::split_paths(&existing));
        }
        if let Ok(joined) = std::env::join_paths(dirs) {
            cmd.env("PATH", joined);
        }
    }
    cmd
}

pub fn probe_cli_version(path: &Path) -> Option<String> {
    let mut cmd = command_with_parent_path(path);
    cmd.arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd.spawn().ok()?;
    let deadline = Instant::now() + Duration::from_millis(2_000);
    loop {
        if let Ok(Some(_)) = child.try_wait() {
            break;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    let out = child.wait_with_output().ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(if out.stdout.is_empty() {
        &out.stderr
    } else {
        &out.stdout
    });
    text.lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .map(|s| s.chars().take(48).collect())
}

pub fn detect_local_clis() -> Vec<DetectedCli> {
    let dirs = search_dirs();
    AiCliKind::ALL
        .into_iter()
        .map(|kind| {
            let bin = dirs
                .iter()
                .map(|d| d.join(kind.binary()))
                .find(|p| is_executable(p));
            let version = bin.as_deref().and_then(probe_cli_version);
            DetectedCli {
                kind,
                installed: bin.is_some(),
                binary_path: bin,
                version,
            }
        })
        .collect()
}
