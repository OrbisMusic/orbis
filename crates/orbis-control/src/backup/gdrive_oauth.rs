use super::{get_secret, set_secret};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::time::{Duration, Instant};

pub(super) const GDRIVE_TOKEN_KEY: &str = "gdrive-oauth-token";
const SCOPE: &str = "https://www.googleapis.com/auth/drive.file https://www.googleapis.com/auth/userinfo.email";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct TokenBlob {
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub expires_unix: u64,
}

/// Opens the browser for Google OAuth PKCE and waits up to 120s on `127.0.0.1:<port>` for the callback.
pub fn connect_oauth(client_id: &str) -> Result<Option<String>, String> {
    let cid = client_id.trim();
    if cid.is_empty() {
        return Err("Google Drive OAuth Client ID is required".into());
    }
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| format!("loopback bind: {e}"))?;
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let redirect = format!("http://127.0.0.1:{port}/callback");
    let (mut rnd, mut st_rnd) = ([0_u8; 32], [0_u8; 16]);
    getrandom::fill(&mut rnd).map_err(|e| e.to_string())?;
    getrandom::fill(&mut st_rnd).map_err(|e| e.to_string())?;
    let verifier = URL_SAFE_NO_PAD.encode(rnd);
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    let state = URL_SAFE_NO_PAD.encode(st_rnd);

    let mut auth_url = url::Url::parse("https://accounts.google.com/o/oauth2/v2/auth").map_err(|e| e.to_string())?;
    auth_url
        .query_pairs_mut()
        .append_pair("client_id", cid)
        .append_pair("redirect_uri", &redirect)
        .append_pair("response_type", "code")
        .append_pair("scope", SCOPE)
        .append_pair("state", &state)
        .append_pair("code_challenge", &challenge)
        .append_pair("code_challenge_method", "S256")
        .append_pair("access_type", "offline")
        .append_pair("prompt", "consent");

    std::process::Command::new("open").arg(auth_url.as_str()).spawn().map_err(|e| format!("open the browser: {e}"))?;
    let (mut stream, parsed) = wait_for_callback(&listener, Duration::from_secs(120))?;
    let got_state = parsed.query_pairs().find(|(k, _)| k == "state").map(|(_, v)| v.into_owned());
    let code = parsed.query_pairs().find(|(k, _)| k == "code").map(|(_, v)| v.into_owned()).filter(|_| got_state.as_deref() == Some(state.as_str()));
    let html = if code.is_some() {
        "<html><body><h3>Orbis Music connected to Google Drive. You can close this tab.</h3></body></html>"
    } else {
        "<html><body><h3>Google Drive authorization failed or was cancelled.</h3></body></html>"
    };
    let _ = stream.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\n\r\n{html}", html.len()).as_bytes());
    let code = code.ok_or_else(|| "Google authorization cancelled or state mismatch".to_string())?;

    let token = post_token(
        &[("client_id", cid), ("code", &code), ("code_verifier", &verifier), ("redirect_uri", &redirect), ("grant_type", "authorization_code")],
        None,
    )?;
    let email = super::gdrive::fetch_email(&token.access_token);
    set_secret(GDRIVE_TOKEN_KEY, &serde_json::to_string(&token).map_err(|e| e.to_string())?)?;
    Ok(email)
}

pub(super) fn valid_access_token(client_id: &str) -> Result<String, String> {
    let raw = get_secret(GDRIVE_TOKEN_KEY).ok_or_else(|| "Google Drive not connected".to_string())?;
    let mut blob: TokenBlob = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    if now + 60 < blob.expires_unix {
        return Ok(blob.access_token);
    }
    let refresh = blob.refresh_token.clone().ok_or_else(|| "Google Drive token expired".to_string())?;
    let updated = post_token(&[("client_id", client_id.trim()), ("refresh_token", &refresh), ("grant_type", "refresh_token")], Some(refresh.clone()))?;
    blob.access_token = updated.access_token.clone();
    blob.expires_unix = updated.expires_unix;
    set_secret(GDRIVE_TOKEN_KEY, &serde_json::to_string(&blob).map_err(|e| e.to_string())?)?;
    Ok(blob.access_token)
}

/// Waits for the browser to ask for `/callback`. Browsers also open connections they send nothing on, or ask for an icon:
/// those are dropped, each after at most two seconds.
fn wait_for_callback(listener: &TcpListener, timeout: Duration) -> Result<(TcpStream, url::Url), String> {
    let start = Instant::now();
    while start.elapsed() < timeout {
        match listener.accept() {
            Ok((stream, _)) => {
                if let Some(url) = read_callback(&stream) {
                    return Ok((stream, url));
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => std::thread::sleep(Duration::from_millis(50)),
            Err(e) => return Err(format!("oauth callback: {e}")),
        }
    }
    Err("Google OAuth timed out after 120s".into())
}

/// The address asked for, when it is the callback.
fn read_callback(stream: &TcpStream) -> Option<url::Url> {
    stream.set_nonblocking(false).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
    let mut line = String::new();
    BufReader::new(stream.take(8192)).read_line(&mut line).ok()?;
    let url = url::Url::parse(&format!("http://127.0.0.1{}", line.split_whitespace().nth(1)?)).ok()?;
    (url.path() == "/callback").then_some(url)
}

fn post_token(params: &[(&str, &str)], fallback_refresh: Option<String>) -> Result<TokenBlob, String> {
    let mut ser = url::form_urlencoded::Serializer::new(String::new());
    for (k, v) in params {
        ser.append_pair(k, v);
    }
    let body = ser.finish();
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| e.to_string())?;
    let val: serde_json::Value = rt.block_on(async move {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let client = reqwest::Client::builder().timeout(Duration::from_secs(60)).build().map_err(|e| e.to_string())?;
        let resp = client
            .post("https://oauth2.googleapis.com/token")
            .header("Content-Type", "application/x-www-form-urlencoded")
            .body(body)
            .send()
            .await
            .map_err(|e| e.to_string())?;
        resp.json().await.map_err(|e| e.to_string())
    })?;
    let access = val.get("access_token").and_then(|v| v.as_str()).ok_or_else(|| format!("OAuth error: {val}"))?.to_string();
    let expires_in = val.get("expires_in").and_then(|v| v.as_u64()).unwrap_or(3600);
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let refresh = val.get("refresh_token").and_then(|v| v.as_str()).map(str::to_owned).or(fallback_refresh);
    Ok(TokenBlob { access_token: access, refresh_token: refresh, expires_unix: now + expires_in })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn sign_in_waits_past_silent_and_unrelated_connections() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let addr = listener.local_addr().unwrap();
        let _silent = TcpStream::connect(addr).unwrap();
        let mut icon = TcpStream::connect(addr).unwrap();
        icon.write_all(b"GET /favicon.ico HTTP/1.1\r\n\r\n").unwrap();
        let mut real = TcpStream::connect(addr).unwrap();
        real.write_all(b"GET /callback?state=s&code=c HTTP/1.1\r\n\r\n").unwrap();
        let (_, url) = wait_for_callback(&listener, Duration::from_secs(30)).unwrap();
        assert_eq!(url.query(), Some("state=s&code=c"));
    }
}
