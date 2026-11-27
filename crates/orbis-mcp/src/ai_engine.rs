use crate::keychain;
use orbis_types::{AiApiProvider, AiCliKind, AiEngineConfig, AiEngineMode};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DetectedCli {
    pub kind: AiCliKind,
    pub installed: bool,
    pub binary_path: Option<PathBuf>,
    pub version: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApiKeySource {
    Keychain { masked: String },
    Env { var: &'static str, masked: String },
    Missing,
}

impl ApiKeySource {
    pub fn is_configured(&self) -> bool { !matches!(self, Self::Missing) }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActiveBackend {
    Cli(AiCliKind),
    Api(AiApiProvider),
    Offline,
}

#[derive(Debug, Clone)]
pub struct AiProbeSnapshot {
    pub clis: Vec<DetectedCli>,
    pub api_keys: Vec<(AiApiProvider, ApiKeySource)>,
}

pub fn mask_secret(raw: &str) -> String {
    let chars: Vec<char> = raw.trim().chars().collect();
    if chars.len() <= 8 {
        return "••••••••".into();
    }
    let head: String = chars[..3].iter().collect();
    let tail: String = chars[chars.len() - 4..].iter().collect();
    format!("{head}••••{tail}")
}

fn search_dirs() -> Vec<PathBuf> {
    let (mut out, mut seen) = (Vec::new(), HashSet::new());
    let mut push = |p: PathBuf| { if seen.insert(p.clone()) { out.push(p); } };
    if let Some(paths) = std::env::var_os("PATH") {
        for p in std::env::split_paths(&paths) { push(p); }
    }
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        for rel in [".local/bin", ".cargo/bin", ".bun/bin", ".volta/bin", ".npm-global/bin", "bin"] {
            push(home.join(rel));
        }
        if let Ok(rd) = std::fs::read_dir(home.join(".nvm/versions/node")) {
            let mut vers: Vec<PathBuf> = rd.flatten().map(|e| e.path().join("bin")).collect();
            vers.sort();
            vers.reverse();
            for p in vers { push(p); }
        }
    }
    for sys in ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"] { push(PathBuf::from(sys)); }
    out
}

fn is_executable(path: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(path) else { return false };
    if !meta.is_file() { return false; }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        (meta.permissions().mode() & 0o111) != 0
    }
    #[cfg(not(unix))]
    { true }
}

fn probe_cli_version(path: &Path) -> Option<String> {
    let mut child = Command::new(path).arg("--version").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().ok()?;
    let deadline = Instant::now() + Duration::from_millis(2_000);
    loop {
        if let Ok(Some(_)) = child.try_wait() { break; }
        if Instant::now() >= deadline { let _ = child.kill(); let _ = child.wait(); return None; }
        std::thread::sleep(Duration::from_millis(25));
    }
    let out = child.wait_with_output().ok()?;
    let text = String::from_utf8_lossy(if out.stdout.is_empty() { &out.stderr } else { &out.stdout });
    text.lines().map(str::trim).find(|l| !l.is_empty()).map(|s| s.chars().take(48).collect())
}

pub fn detect_local_clis() -> Vec<DetectedCli> {
    let dirs = search_dirs();
    AiCliKind::ALL.into_iter().map(|kind| {
        let bin = dirs.iter().map(|d| d.join(kind.binary())).find(|p| is_executable(p));
        let version = bin.as_deref().and_then(probe_cli_version);
        DetectedCli { kind, installed: bin.is_some(), binary_path: bin, version }
    }).collect()
}

fn load_keychain_only(provider: AiApiProvider) -> Option<String> {
    #[cfg(target_os = "macos")]
    {
        let out = Command::new("/usr/bin/security")
            .args(["find-generic-password", "-s", "app.orbis.music.byok", "-a", provider.keychain_account(), "-w"])
            .output().ok()?;
        if !out.status.success() { return None; }
        let key = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if key.is_empty() { None } else { Some(key) }
    }
    #[cfg(not(target_os = "macos"))]
    { let _ = provider; None }
}

pub fn resolve_provider_key(provider: AiApiProvider) -> Option<(String, ApiKeySource)> {
    if let Some(key) = load_keychain_only(provider) {
        let masked = mask_secret(&key);
        return Some((key, ApiKeySource::Keychain { masked }));
    }
    let env_name = provider.env_var();
    if let Ok(val) = std::env::var(env_name) && !val.trim().is_empty() {
        let key = val.trim().to_string();
        let masked = mask_secret(&key);
        return Some((key, ApiKeySource::Env { var: env_name, masked }));
    }
    None
}

pub fn save_provider_key(provider: AiApiProvider, api_key: &str) -> anyhow::Result<ApiKeySource> {
    let clean = api_key.trim();
    if clean.is_empty() { anyhow::bail!("API key cannot be empty"); }
    keychain::store_api_key(provider.keychain_account(), clean)?;
    Ok(ApiKeySource::Keychain { masked: mask_secret(clean) })
}

pub fn clear_provider_key(provider: AiApiProvider) -> bool {
    keychain::delete_api_key(provider.keychain_account())
}

pub fn probe_all() -> AiProbeSnapshot {
    let clis = detect_local_clis();
    let api_keys = AiApiProvider::ALL.into_iter()
        .map(|p| (p, resolve_provider_key(p).map(|(_, src)| src).unwrap_or(ApiKeySource::Missing)))
        .collect();
    AiProbeSnapshot { clis, api_keys }
}

pub fn is_local_endpoint(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    lower.starts_with("http://127.0.0.1") || lower.starts_with("http://localhost")
}

pub fn resolve_active_backend(cfg: &AiEngineConfig, clis: &[DetectedCli], has_api_key: bool) -> ActiveBackend {
    let pick_cli = || {
        cfg.preferred_cli
            .filter(|k| clis.iter().any(|c| c.kind == *k && c.installed))
            .or_else(|| clis.iter().find(|c| c.installed).map(|c| c.kind))
    };
    let api_ready = has_api_key || is_local_endpoint(cfg.effective_endpoint());
    match cfg.mode {
        AiEngineMode::Auto => pick_cli().map(ActiveBackend::Cli)
            .unwrap_or_else(|| if api_ready { ActiveBackend::Api(cfg.api_provider) } else { ActiveBackend::Offline }),
        AiEngineMode::Cli => pick_cli().map(ActiveBackend::Cli).unwrap_or(ActiveBackend::Offline),
        AiEngineMode::Api => if api_ready { ActiveBackend::Api(cfg.api_provider) } else { ActiveBackend::Offline },
    }
}

pub fn test_connection_sync(cfg: &AiEngineConfig, clis: &[DetectedCli]) -> Result<String, String> {
    let key_pair = resolve_provider_key(cfg.api_provider);
    let active = resolve_active_backend(cfg, clis, key_pair.is_some());
    let started = Instant::now();
    match active {
        ActiveBackend::Offline => Err("No installed CLI or API key configured".into()),
        ActiveBackend::Cli(kind) => {
            let bin = clis.iter().find(|c| c.kind == kind).and_then(|c| c.binary_path.as_deref())
                .ok_or_else(|| format!("{} binary not found", kind.label()))?;
            let ver = probe_cli_version(bin).ok_or_else(|| format!("{} did not respond", kind.label()))?;
            Ok(format!("{} · {} ({}ms)", kind.label(), ver, started.elapsed().as_millis()))
        }
        ActiveBackend::Api(provider) => {
            let probe_url = cfg.effective_endpoint().replace("/chat/completions", "/models").replace("/messages", "/models");
            let key = key_pair.map(|(k, _)| k);
            let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| e.to_string())?;
            rt.block_on(async move {
                let client = reqwest::Client::builder().timeout(Duration::from_secs(6)).build().map_err(|e| e.to_string())?;
                let mut req = client.get(&probe_url);
                if let Some(ref k) = key {
                    req = if provider == AiApiProvider::Anthropic {
                        req.header("x-api-key", k).header("anthropic-version", "2023-06-01")
                    } else {
                        req.bearer_auth(k)
                    };
                }
                let resp = req.send().await.map_err(|e| format!("Network error: {e}"))?;
                let code = resp.status().as_u16();
                if resp.status().is_success() {
                    Ok(format!("{} API reachable ({}ms)", provider.label(), started.elapsed().as_millis()))
                } else if code == 401 || code == 403 {
                    Err(format!("{} rejected API key (HTTP {code})", provider.label()))
                } else {
                    Err(format!("{} returned HTTP {code}", provider.label()))
                }
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_auto_cli_priority_and_api_fallback() {
        let clis = vec![
            DetectedCli { kind: AiCliKind::ClaudeCode, installed: false, binary_path: None, version: None },
            DetectedCli { kind: AiCliKind::Agy, installed: true, binary_path: Some("/usr/local/bin/agy".into()), version: Some("1.5".into()) },
        ];
        let mut cfg = AiEngineConfig::default();
        assert_eq!(resolve_active_backend(&cfg, &clis, false), ActiveBackend::Cli(AiCliKind::Agy));
        cfg.mode = AiEngineMode::Api;
        assert_eq!(resolve_active_backend(&cfg, &clis, false), ActiveBackend::Offline);
        assert_eq!(resolve_active_backend(&cfg, &clis, true), ActiveBackend::Api(AiApiProvider::Anthropic));
        cfg.api_provider = AiApiProvider::Custom;
        assert_eq!(resolve_active_backend(&cfg, &clis, false), ActiveBackend::Api(AiApiProvider::Custom));
        assert_eq!(mask_secret("sk-1234567890abcd"), "sk-••••abcd");
    }
}
