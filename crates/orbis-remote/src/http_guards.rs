use axum::extract::{Request, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use std::sync::Arc;

pub(crate) async fn security_guard_layer(
    State(allowed_hosts): State<Arc<Vec<String>>>,
    req: Request,
    next: Next,
) -> Response {
    let headers = req.headers();
    if headers.get_all(header::HOST).iter().count() > 1 || headers.get_all(header::ORIGIN).iter().count() > 1 {
        return StatusCode::BAD_REQUEST.into_response();
    }
    if let Some(host_val) = headers.get(header::HOST) {
        let Ok(host_str) = host_val.to_str() else { return StatusCode::FORBIDDEN.into_response() };
        if !is_allowed_authority(host_str, &allowed_hosts) {
            return StatusCode::FORBIDDEN.into_response();
        }
    }
    if let Some(orig_val) = headers.get(header::ORIGIN) {
        let Ok(orig_str) = orig_val.to_str() else { return StatusCode::FORBIDDEN.into_response() };
        if !is_allowed_origin(orig_str, &allowed_hosts) {
            return StatusCode::FORBIDDEN.into_response();
        }
    }
    let mut resp = next.run(req).await;
    let h = resp.headers_mut();
    h.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    h.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    h.insert(header::REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    h.insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static(
        "default-src 'self'; img-src 'self' blob:; connect-src 'self' ws: wss:; frame-ancestors 'none'",
    ));
    resp
}

pub(crate) fn is_allowed_authority(raw: &str, allowed: &[String]) -> bool {
    let h = raw.trim().to_ascii_lowercase();
    if h.is_empty() || h.contains('@') || h.contains('/') || h.contains('?') { return false; }
    let host_only = if let Some(rest) = h.strip_prefix('[') {
        let Some((ip, tail)) = rest.split_once(']') else { return false };
        if !tail.is_empty() && !tail.strip_prefix(':').is_some_and(|p| p.parse::<u16>().is_ok()) { return false; }
        ip
    } else if let Some((host, port)) = h.rsplit_once(':') {
        if port.parse::<u16>().is_err() { return false; }
        host
    } else {
        h.as_str()
    };
    allowed.iter().any(|a| a.eq_ignore_ascii_case(host_only))
}

pub(crate) fn is_allowed_origin(origin: &str, allowed: &[String]) -> bool {
    let trimmed = origin.trim();
    let Some(rest) = trimmed.strip_prefix("https://").or_else(|| trimmed.strip_prefix("http://")) else { return false };
    if rest.contains('/') || rest.contains('?') || rest.contains('#') { return false; }
    is_allowed_authority(rest, allowed)
}

pub(crate) fn extract_bearer_header(headers: &HeaderMap) -> Option<String> {
    let auth_val = headers.get(header::AUTHORIZATION)?.to_str().ok()?;
    let tok = auth_val.strip_prefix("Bearer ")?.trim();
    if tok.is_empty() { None } else { Some(tok.to_string()) }
}

pub(crate) fn detect_image_mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) { Some("image/png") }
    else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) { Some("image/jpeg") }
    else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" { Some("image/webp") }
    else { None }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn allowed() -> Vec<String> {
        ["localhost", "127.0.0.1", "::1", "192.168.1.20"].iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn authority_accepts_known_hosts_and_rejects_smuggling() {
        let a = allowed();
        assert!(is_allowed_authority("192.168.1.20:47675", &a));
        assert!(is_allowed_authority("[::1]:47675", &a));
        assert!(is_allowed_authority("[::1]", &a));
        assert!(!is_allowed_authority("[::2]:47675", &a));
        assert!(!is_allowed_authority("[::1]:notaport", &a));
        assert!(!is_allowed_authority("localhost:47675:47675", &a));
        assert!(!is_allowed_authority("evil.com@localhost", &a));
        assert!(!is_allowed_authority("evil.com:47675", &a));
    }

    #[test]
    fn origin_requires_http_scheme_and_bare_authority() {
        let a = allowed();
        assert!(is_allowed_origin("https://192.168.1.20:47675", &a));
        assert!(is_allowed_origin("https://[::1]:47675", &a));
        assert!(!is_allowed_origin("https://evil.com@localhost:47675", &a));
        assert!(!is_allowed_origin("https://localhost:47675:47675", &a));
        assert!(!is_allowed_origin("https://localhost:47675/path", &a));
        assert!(!is_allowed_origin("ftp://localhost", &a));
    }
}
