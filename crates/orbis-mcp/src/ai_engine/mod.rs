use crate::keychain;
use orbis_types::{AiApiProvider, AiCliKind, AiEngineConfig, AiEngineMode};
use std::path::PathBuf;
use std::time::{Duration, Instant};

mod cli_detect;
pub use cli_detect::{command_with_parent_path, detect_local_clis, probe_cli_version};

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
    pub fn is_configured(&self) -> bool {
        !matches!(self, Self::Missing)
    }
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

pub fn resolve_provider_key(provider: AiApiProvider) -> Option<(String, ApiKeySource)> {
    if let Some(key) = keychain::load_api_key_from_keychain(provider.keychain_account()) {
        let masked = mask_secret(&key);
        return Some((key, ApiKeySource::Keychain { masked }));
    }
    let env_name = provider.env_var();
    if let Ok(val) = std::env::var(env_name)
        && !val.trim().is_empty()
    {
        let key = val.trim().to_string();
        let masked = mask_secret(&key);
        return Some((
            key,
            ApiKeySource::Env {
                var: env_name,
                masked,
            },
        ));
    }
    None
}

pub fn save_provider_key(provider: AiApiProvider, api_key: &str) -> anyhow::Result<ApiKeySource> {
    let clean = api_key.trim();
    if clean.is_empty() {
        anyhow::bail!("API key cannot be empty");
    }
    keychain::store_api_key(provider.keychain_account(), clean)?;
    Ok(ApiKeySource::Keychain {
        masked: mask_secret(clean),
    })
}

pub fn clear_provider_key(provider: AiApiProvider) -> bool {
    keychain::delete_api_key(provider.keychain_account())
}

pub fn probe_all() -> AiProbeSnapshot {
    let clis = detect_local_clis();
    let api_keys = AiApiProvider::ALL
        .into_iter()
        .map(|p| {
            (
                p,
                resolve_provider_key(p)
                    .map(|(_, src)| src)
                    .unwrap_or(ApiKeySource::Missing),
            )
        })
        .collect();
    AiProbeSnapshot { clis, api_keys }
}

pub fn is_local_endpoint(url: &str) -> bool {
    let Ok(parsed) = reqwest::Url::parse(url.trim()) else {
        return false;
    };
    matches!(parsed.scheme(), "http" | "https")
        && matches!(parsed.host_str(), Some("127.0.0.1" | "localhost" | "[::1]"))
}

pub fn validate_api_endpoint(endpoint: &str) -> Result<reqwest::Url, String> {
    let url =
        reqwest::Url::parse(endpoint.trim()).map_err(|_| "Invalid API endpoint URL".to_string())?;
    let is_https = url.scheme() == "https";
    let is_local = url.scheme() == "http" && is_local_endpoint(url.as_str());
    if !is_https && !is_local {
        return Err("Remote API endpoints must use https://".into());
    }
    Ok(url)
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

pub fn resolve_active_backend(
    cfg: &AiEngineConfig,
    clis: &[DetectedCli],
    has_api_key: bool,
) -> ActiveBackend {
    let pick_cli = || {
        cfg.preferred_cli
            .filter(|k| clis.iter().any(|c| c.kind == *k && c.installed))
            .or_else(|| clis.iter().find(|c| c.installed).map(|c| c.kind))
    };
    let api_ready = has_api_key || is_local_endpoint(cfg.effective_endpoint());
    match cfg.mode {
        AiEngineMode::Auto => pick_cli().map(ActiveBackend::Cli).unwrap_or_else(|| {
            if api_ready {
                ActiveBackend::Api(cfg.api_provider)
            } else {
                ActiveBackend::Offline
            }
        }),
        AiEngineMode::Cli => pick_cli()
            .map(ActiveBackend::Cli)
            .unwrap_or(ActiveBackend::Offline),
        AiEngineMode::Api => {
            if api_ready {
                ActiveBackend::Api(cfg.api_provider)
            } else {
                ActiveBackend::Offline
            }
        }
    }
}

pub fn test_connection_sync(cfg: &AiEngineConfig, clis: &[DetectedCli]) -> Result<String, String> {
    let key_pair = resolve_provider_key(cfg.api_provider);
    let active = resolve_active_backend(cfg, clis, key_pair.is_some());
    let started = Instant::now();
    match active {
        ActiveBackend::Offline => Err("No installed CLI or API key configured".into()),
        ActiveBackend::Cli(kind) => {
            let bin = clis
                .iter()
                .find(|c| c.kind == kind)
                .and_then(|c| c.binary_path.as_deref())
                .ok_or_else(|| format!("{} binary not found", kind.label()))?;
            let ver = probe_cli_version(bin)
                .ok_or_else(|| format!("{} did not respond", kind.label()))?;
            Ok(format!(
                "{} · {} ({}ms)",
                kind.label(),
                ver,
                started.elapsed().as_millis()
            ))
        }
        ActiveBackend::Api(provider) => {
            let probe_url = build_probe_url(cfg.effective_endpoint())?;
            let key = key_pair.map(|(k, _)| k);
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|e| e.to_string())?;
            rt.block_on(async move {
                let client = reqwest::Client::builder()
                    .timeout(Duration::from_secs(6))
                    .build()
                    .map_err(|e| e.to_string())?;
                let mut req = client.get(&probe_url);
                if let Some(ref k) = key {
                    req = if provider == AiApiProvider::Anthropic {
                        req.header("x-api-key", k)
                            .header("anthropic-version", "2023-06-01")
                    } else {
                        req.bearer_auth(k)
                    };
                }
                let resp = req
                    .send()
                    .await
                    .map_err(|e| format!("Network error: {e}"))?;
                let code = resp.status().as_u16();
                if resp.status().is_success() {
                    Ok(format!(
                        "{} API reachable ({}ms)",
                        provider.label(),
                        started.elapsed().as_millis()
                    ))
                } else if code == 401 || code == 403 {
                    Err(format!(
                        "{} rejected API key (HTTP {code})",
                        provider.label()
                    ))
                } else {
                    Err(format!("{} returned HTTP {code}", provider.label()))
                }
            })
        }
    }
}
