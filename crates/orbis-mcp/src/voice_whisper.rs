use crate::ai_engine::{is_trusted_executable, scrub_all_secret_envs};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub(crate) const MAX_WHISPER_RESPONSE_BYTES: usize = 64 * 1024;

struct TempWavGuard(PathBuf);
impl Drop for TempWavGuard {
    fn drop(&mut self) { let _ = std::fs::remove_file(&self.0); }
}

fn create_private_temp_wav(wav_bytes: &[u8]) -> Option<TempWavGuard> {
    let mut nonce = [0u8; 16];
    getrandom::fill(&mut nonce).ok()?;
    let hex: String = nonce.iter().map(|b| format!("{b:02x}")).collect();
    let path = std::env::temp_dir().join(format!("orbis-ptt-{}-{hex}.wav", std::process::id()));
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut file = opts.open(&path).ok()?;
    let guard = TempWavGuard(path);
    file.write_all(wav_bytes).ok()?;
    file.flush().ok()?;
    Some(guard)
}

fn resolve_whisper_cli() -> Option<PathBuf> {
    let mut candidates = vec![
        PathBuf::from("/opt/homebrew/bin/whisper-cli"),
        PathBuf::from("/usr/local/bin/whisper-cli"),
    ];
    if let Some(paths) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&paths) {
            if dir.is_absolute() {
                candidates.push(dir.join("whisper-cli"));
            }
        }
    }
    candidates.into_iter().find(|p| is_trusted_executable(p))
}

pub(crate) fn transcribe_via_local_whisper_cli(wav_bytes: &[u8]) -> Option<String> {
    let model = std::env::var("ORBIS_WHISPER_MODEL").ok()?;
    if !std::fs::symlink_metadata(&model).ok().is_some_and(|m| m.file_type().is_file()) {
        return None;
    }
    let bin = resolve_whisper_cli()?;
    let tmp = create_private_temp_wav(wav_bytes)?;
    let mut cmd = Command::new(&bin);
    scrub_all_secret_envs(&mut cmd);
    cmd.args(["-m", &model, "-f"])
        .arg(&tmp.0)
        .arg("--no-timestamps")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut child = cmd.spawn().ok()?;
    let out_h = child.stdout.take().map(|s| {
        std::thread::spawn(move || {
            let mut b = Vec::new();
            let _ = s.take(MAX_WHISPER_RESPONSE_BYTES as u64).read_to_end(&mut b);
            b
        })
    });
    let deadline = Instant::now() + Duration::from_secs(15);
    let status = loop {
        if let Ok(Some(st)) = child.try_wait() { break st; }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
        std::thread::sleep(Duration::from_millis(25));
    };
    if !status.success() { return None; }
    let bytes = out_h.and_then(|h| h.join().ok()).unwrap_or_default();
    let txt = String::from_utf8_lossy(&bytes).trim().to_string();
    (!txt.is_empty()).then_some(txt)
}
