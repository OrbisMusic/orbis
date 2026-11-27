use crate::keychain;
use orbis_types::{AiApiProvider, AiCliKind, AiEngineConfig, AiEngineMode};
use std::collections::HashSet;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const SENSITIVE_CHILD_ENVS: &[&str] = &[
    "ORBIS_MCP_TOKEN",
    "ORBIS_AI_API_KEY",
    "ANTHROPIC_API_KEY",
    "OPENAI_API_KEY",
    "DEEPSEEK_API_KEY",
    "GEMINI_API_KEY",
];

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
pub enum ActiveBackend { Cli(AiCliKind), Api(AiApiProvider), Offline }

#[derive(Debug, Clone)]
pub struct AiProbeSnapshot {
    pub clis: Vec<DetectedCli>,
    pub api_keys: Vec<(AiApiProvider, ApiKeySource)>,
}

pub fn mask_secret(raw: &str) -> String {
    let chars: Vec<char> = raw.trim().chars().collect();
    if chars.len() <= 8 { return "••••••••".into(); }
    let head: String = chars[..3].iter().collect();
    let tail: String = chars[chars.len() - 4..].iter().collect();
    format!("{head}••••{tail}")
}

fn search_dirs() -> Vec<PathBuf> {
    let (mut out, mut seen) = (Vec::new(), HashSet::new());
    let mut push = |p: PathBuf| {
        if p.is_absolute() && seen.insert(p.clone()) { out.push(p); }
    };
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

pub(crate) fn is_trusted_executable(path: &Path) -> bool {
    if !path.is_absolute() { return false; }
    let Ok(meta) = std::fs::metadata(path) else { return false };
    if !meta.is_file() { return false; }
    #[cfg(unix)]
    {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        let mode = meta.permissions().mode();
        if (mode & 0o111) == 0 || (mode & 0o002) != 0 { return false; }
        unsafe extern "C" { fn geteuid() -> u32; }
        let uid = unsafe { geteuid() };
        if meta.uid() != 0 && meta.uid() != uid { return false; }
        if let Some(parent) = path.parent()
            && let Ok(pm) = std::fs::metadata(parent)
            && (pm.permissions().mode() & 0o002) != 0
        {
            return false;
        }
        true
    }
    #[cfg(not(unix))]
    { true }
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
    let out_h = child.stdout.take().map(|s| std::thread::spawn(move || { let mut b = Vec::new(); let _ = s.take(64 * 1024).read_to_end(&mut b); b }));
    let err_h = child.stderr.take().map(|s| std::thread::spawn(move || { let mut b = Vec::new(); let _ = s.take(64 * 1024).read_to_end(&mut b); b }));
    let deadline = Instant::now() + Duration::from_millis(2_000);
    let status = loop {
        if let Ok(Some(st)) = child.try_wait() { break st; }
        if Instant::now() >= deadline { let _ = child.kill(); let _ = child.wait(); return None; }
        std::thread::sleep(Duration::from_millis(25));
    };
    if !status.success() { return None; }
    let stdout = out_h.and_then(|h| h.join().ok()).unwrap_or_default();
    let stderr = err_h.and_then(|h| h.join().ok()).unwrap_or_default();
    let text = String::from_utf8_lossy(if stdout.is_empty() { &stderr } else { &stdout });
    text.lines().map(str::trim).find(|l| !l.is_empty()).map(|s| s.chars().take(48).collect())
}

pub fn detect_local_clis() -> Vec<DetectedCli> {
    let dirs = search_dirs();
    AiCliKind::ALL.into_iter().map(|kind| {
        let bin = dirs.iter().map(|d| d.join(kind.binary())).find(|p| is_trusted_executable(p));
        let version = bin.as_deref().and_then(probe_cli_version);
        DetectedCli { kind, installed: bin.is_some(), binary_path: bin, version }
    }).collect()
}

pub fn resolve_provider_key(provider: AiApiProvider) -> Option<(String, ApiKeySource)> {
    if let Some(key) = keychain::load_api_key_from_keychain(provider.keychain_account()) {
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
    let Ok(parsed) = reqwest::Url::parse(url.trim()) else { return false };
    matches!(parsed.scheme(), "http" | "https")
        && matches!(parsed.host_str(), Some("127.0.0.1" | "localhost" | "[::1]"))
}

pub fn validate_api_endpoint(endpoint: &str) -> Result<reqwest::Url, String> {
    let url = reqwest::Url::parse(endpoint.trim()).map_err(|_| "Invalid API endpoint URL".to_string())?;
    let is_https = url.scheme() == "https";
    let is_local = url.scheme() == "http" && is_local_endpoint(url.as_str());
    if !is_https && !is_local {
        return Err("Remote API endpoints must use https://".into());
    }
    Ok(url)
}

/// Validates endpoint AND locks built-in cloud providers to their canonical HTTPS hosts (prevents Keychain key exfiltration).
pub fn validate_api_endpoint_for_provider(provider: AiApiProvider, endpoint: &str) -> Result<reqwest::Url, String> {
    let url = validate_api_endpoint(endpoint)?;
    let expected_host = match provider {
        AiApiProvider::Anthropic => Some("api.anthropic.com"),
        AiApiProvider::OpenAi => Some("api.openai.com"),
        AiApiProvider::DeepSeek => Some("api.deepseek.com"),
        AiApiProvider::Gemini => Some("generativelanguage.googleapis.com"),
        AiApiProvider::Custom => None,
    };
    if let Some(canon) = expected_host {
        if url.scheme() != "https" || url.host_str().is_none_or(|h| !h.eq_ignore_ascii_case(canon)) {
            return Err(format!("{} requires https://{canon} (use Custom provider for other endpoints)", provider.label()));
        }
    }
    Ok(url)
}

pub(crate) fn no_redirect_client(timeout: Duration) -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .timeout(timeout)
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|e| e.to_string())
}

pub(crate) async fn read_response_bounded(mut resp: reqwest::Response, max_bytes: usize) -> Result<String, String> {
    let mut out = Vec::new();
    while let Some(chunk) = resp.chunk().await.map_err(|e| format!("Network read error: {e}"))? {
        if out.len().saturating_add(chunk.len()) > max_bytes {
            return Err(format!("Response exceeded {max_bytes} byte safety limit"));
        }
        out.extend_from_slice(&chunk);
    }
    Ok(String::from_utf8_lossy(&out).into_owned())
}

pub fn build_probe_url(endpoint: &str) -> Result<String, String> {
    let mut url = validate_api_endpoint(endpoint)?;
    let trimmed = url.path().trim_end_matches('/');
    let next_path = if let Some(base) = trimmed.strip_suffix("/chat/completions") {
        format!("{base}/models")
    } else if let Some(base) = trimmed.strip_suffix("/messages") {
        format!("{base}/models")
    } else if trimmed.ends_with("/v1") || trimmed.ends_with("/openai") {
        format!("{trimmed}/models")
    } else {
        trimmed.to_string()
    };
    url.set_path(&next_path);
    Ok(url.to_string())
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

pub(crate) fn run_sync_future<T: Send + 'static>(fut: impl std::future::Future<Output = Result<T, String>> + Send + 'static) -> Result<T, String> {
    let runner = move || {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| e.to_string())?;
        rt.block_on(fut)
    };
    if tokio::runtime::Handle::try_current().is_ok() {
        std::thread::spawn(runner).join().map_err(|_| "async worker panicked".to_string())?
    } else {
        runner()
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
            let _ = validate_api_endpoint_for_provider(provider, cfg.effective_endpoint())?;
            let probe_url = build_probe_url(cfg.effective_endpoint())?;
            let key = key_pair.map(|(k, _)| k);
            run_sync_future(async move {
                let client = no_redirect_client(Duration::from_secs(6))?;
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
