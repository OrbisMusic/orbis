//! Google Drive OAuth2 Desktop PKCE (`127.0.0.1` loopback with CSRF state & timeout) and streaming Drive API v3 sync.

use super::{keychain, s3::stream_file_body};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use orbis_types::{BackupConfig, BackupLocation, BackupScope, BackupVersionEntry};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::time::{Duration, Instant};
use tokio::io::AsyncWriteExt;

const GDRIVE_TOKEN_KEY: &str = "gdrive-oauth-token";
const SCOPE: &str = "https://www.googleapis.com/auth/drive.file https://www.googleapis.com/auth/userinfo.email";

#[derive(Debug, Clone, Serialize, Deserialize)]
struct TokenBlob {
    access_token: String,
    refresh_token: Option<String>,
    expires_unix: u64,
}

pub fn is_connected() -> bool {
    keychain::get_secret(GDRIVE_TOKEN_KEY).is_some()
}

pub fn disconnect() -> Result<(), String> {
    keychain::delete_secret(GDRIVE_TOKEN_KEY)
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

    let _ = std::process::Command::new("open").arg(auth_url.as_str()).spawn();
    let mut stream = wait_for_loopback(&listener, Duration::from_secs(120))?;
    let mut buf = [0_u8; 4096];
    let n = stream.read(&mut buf).map_err(|e| e.to_string())?;
    let req = String::from_utf8_lossy(&buf[..n]);
    let path = req.lines().next().and_then(|l| l.split_whitespace().nth(1)).unwrap_or("/");
    let parsed = url::Url::parse(&format!("http://127.0.0.1{path}")).map_err(|e| e.to_string())?;
    let got_state = parsed.query_pairs().find(|(k, _)| k == "state").map(|(_, v)| v.into_owned());
    let code = parsed.query_pairs().find(|(k, _)| k == "code").map(|(_, v)| v.into_owned()).filter(|_| got_state.as_deref() == Some(state.as_str()));
    let html = if code.is_some() {
        "<html><body><h3>Orbis Music connected to Google Drive. You can close this tab.</h3></body></html>"
    } else {
        "<html><body><h3>Google Drive authorization failed or was cancelled.</h3></body></html>"
    };
    let _ = stream.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\n\r\n{html}", html.len()).as_bytes());
    let code = code.ok_or_else(|| "Google authorization cancelled or state mismatch".to_string())?;

    let token = exchange_code(cid, &code, &verifier, &redirect)?;
    let email = fetch_email(&token.access_token);
    keychain::set_secret(GDRIVE_TOKEN_KEY, &serde_json::to_string(&token).map_err(|e| e.to_string())?)?;
    Ok(email)
}

fn wait_for_loopback(listener: &TcpListener, timeout: Duration) -> Result<std::net::TcpStream, String> {
    let start = Instant::now();
    loop {
        match listener.accept() {
            Ok((stream, _)) => {
                let _ = stream.set_nonblocking(false);
                return Ok(stream);
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                if start.elapsed() >= timeout {
                    return Err("Google OAuth timed out after 120s".into());
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(e) => return Err(format!("oauth callback: {e}")),
        }
    }
}

pub(super) fn list_backups(cfg: &BackupConfig) -> Result<Vec<BackupVersionEntry>, String> {
    let token = valid_access_token(&cfg.gdrive_client_id)?;
    let q = "name contains '.orbisbackup' and trashed = false";
    let mut url = url::Url::parse("https://www.googleapis.com/drive/v3/files").map_err(|e| e.to_string())?;
    url.query_pairs_mut().append_pair("q", q).append_pair("fields", "files(id,name,size,createdTime)");
    let body = http_json("GET", url.as_str(), &token, None)?;
    let files = body.get("files").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    let mut out = Vec::new();
    for f in files {
        let Some(id) = f.get("id").and_then(|v| v.as_str()).map(str::to_owned) else { continue };
        let Some(name) = f.get("name").and_then(|v| v.as_str()).map(str::to_owned) else { continue };
        let size = f.get("size").and_then(|v| v.as_str()).and_then(|s| s.parse().ok()).unwrap_or(0);
        let created_unix = name.strip_prefix("orbis-").and_then(|s| s.split('-').next()).and_then(|n| n.parse().ok()).unwrap_or(0);
        out.push(BackupVersionEntry {
            id: format!("gdrive:{id}"),
            file_name: name,
            created_unix,
            size_bytes: size,
            scope: BackupScope::default(),
            location: BackupLocation::GoogleDrive,
            note: "Google Drive".into(),
            local_path: None,
            remote_id: Some(id),
        });
    }
    Ok(out)
}

pub(super) fn upload(cfg: &BackupConfig, file_path: &Path, file_name: &str) -> Result<String, String> {
    let token = valid_access_token(&cfg.gdrive_client_id)?;
    let size = std::fs::metadata(file_path).map_err(|e| format!("read archive: {e}"))?.len();
    let meta = serde_json::json!({ "name": file_name, "mimeType": "application/gzip" }).to_string();
    let path = file_path.to_path_buf();
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| e.to_string())?;
    rt.block_on(async move {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let client = reqwest::Client::builder().timeout(Duration::from_secs(300)).build().map_err(|e| e.to_string())?;
        let init = client
            .post("https://www.googleapis.com/upload/drive/v3/files?uploadType=resumable&fields=id")
            .bearer_auth(&token)
            .header("Content-Type", "application/json; charset=UTF-8")
            .header("X-Upload-Content-Type", "application/gzip")
            .header("X-Upload-Content-Length", size.to_string())
            .body(meta)
            .send()
            .await
            .map_err(|e| format!("Drive upload init failed: {e}"))?;
        let session_uri =
            init.headers().get("location").and_then(|v| v.to_str().ok()).map(str::to_owned).ok_or_else(|| "Drive missing upload session URL".to_string())?;
        let resp = client
            .put(&session_uri)
            .header("Content-Type", "application/gzip")
            .header("Content-Length", size.to_string())
            .body(stream_file_body(path))
            .send()
            .await
            .map_err(|e| format!("Drive upload failed: {e}"))?;
        let val: serde_json::Value = resp.json().await.map_err(|e| e.to_string())?;
        val.get("id").and_then(|v| v.as_str()).map(str::to_owned).ok_or_else(|| format!("Drive upload error: {val}"))
    })
}

pub(super) fn download(cfg: &BackupConfig, file_id: &str, dest: &Path) -> Result<(), String> {
    let token = valid_access_token(&cfg.gdrive_client_id)?;
    let url = format!("https://www.googleapis.com/drive/v3/files/{file_id}?alt=media");
    let dest = dest.to_path_buf();
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| e.to_string())?;
    rt.block_on(async move {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let client = reqwest::Client::builder().timeout(Duration::from_secs(300)).build().map_err(|e| e.to_string())?;
        let mut resp = client.get(&url).bearer_auth(token).send().await.map_err(|e| e.to_string())?;
        if !resp.status().is_success() {
            return Err(format!("Drive download failed: {}", resp.status()));
        }
        let mut out = tokio::fs::File::create(&dest).await.map_err(|e| e.to_string())?;
        while let Some(chunk) = resp.chunk().await.map_err(|e| e.to_string())? {
            out.write_all(&chunk).await.map_err(|e| e.to_string())?;
        }
        out.flush().await.map_err(|e| e.to_string())
    })
}

pub(super) fn delete(cfg: &BackupConfig, file_id: &str) -> Result<(), String> {
    let token = valid_access_token(&cfg.gdrive_client_id)?;
    http_json("DELETE", &format!("https://www.googleapis.com/drive/v3/files/{file_id}"), &token, None).map(|_| ())
}

fn valid_access_token(client_id: &str) -> Result<String, String> {
    let raw = keychain::get_secret(GDRIVE_TOKEN_KEY).ok_or_else(|| "Google Drive not connected".to_string())?;
    let mut blob: TokenBlob = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    if now + 60 < blob.expires_unix {
        return Ok(blob.access_token);
    }
    let refresh = blob.refresh_token.clone().ok_or_else(|| "Google Drive token expired".to_string())?;
    let updated = refresh_token(client_id.trim(), &refresh)?;
    blob.access_token = updated.access_token.clone();
    blob.expires_unix = updated.expires_unix;
    keychain::set_secret(GDRIVE_TOKEN_KEY, &serde_json::to_string(&blob).map_err(|e| e.to_string())?)?;
    Ok(blob.access_token)
}

fn exchange_code(client_id: &str, code: &str, verifier: &str, redirect: &str) -> Result<TokenBlob, String> {
    let params = [("client_id", client_id), ("code", code), ("code_verifier", verifier), ("redirect_uri", redirect), ("grant_type", "authorization_code")];
    post_token(&params, None)
}

fn refresh_token(client_id: &str, refresh: &str) -> Result<TokenBlob, String> {
    let params = [("client_id", client_id), ("refresh_token", refresh), ("grant_type", "refresh_token")];
    post_token(&params, Some(refresh.to_string()))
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
        let client = reqwest::Client::new();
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

fn fetch_email(access_token: &str) -> Option<String> {
    let val = http_json("GET", "https://www.googleapis.com/oauth2/v2/userinfo", access_token, None).ok()?;
    val.get("email").and_then(|v| v.as_str()).map(str::to_owned)
}

fn http_json(method: &str, url: &str, token: &str, body: Option<String>) -> Result<serde_json::Value, String> {
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| e.to_string())?;
    rt.block_on(async move {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let client = reqwest::Client::new();
        let m = reqwest::Method::from_bytes(method.as_bytes()).map_err(|e| e.to_string())?;
        let mut req = client.request(m, url).bearer_auth(token);
        if let Some(b) = body {
            req = req.header("Content-Type", "application/json").body(b);
        }
        let resp = req.send().await.map_err(|e| e.to_string())?;
        let status = resp.status();
        let bytes = resp.bytes().await.map_err(|e| e.to_string())?;
        if !status.is_success() {
            return Err(format!("Drive {status}: {}", String::from_utf8_lossy(&bytes)));
        }
        if bytes.is_empty() { Ok(serde_json::json!({})) } else { serde_json::from_slice(&bytes).map_err(|e| e.to_string()) }
    })
}
