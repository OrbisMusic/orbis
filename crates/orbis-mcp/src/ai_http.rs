use orbis_types::AiApiProvider;
use std::time::Duration;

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
    if let Some(canon) = expected_host
        && (url.scheme() != "https" || url.host_str().is_none_or(|h| !h.eq_ignore_ascii_case(canon)))
    {
        return Err(format!("{} requires https://{canon} (use Custom provider for other endpoints)", provider.label()));
    }
    Ok(url)
}

pub(crate) fn ensure_tls_provider() {
    let _ = rustls::crypto::ring::default_provider().install_default();
}

pub(crate) fn no_redirect_client(timeout: Duration) -> Result<reqwest::Client, String> {
    ensure_tls_provider();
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

pub(crate) fn run_sync_future<T: Send + 'static>(
    fut: impl std::future::Future<Output = Result<T, String>> + Send + 'static,
) -> Result<T, String> {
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
