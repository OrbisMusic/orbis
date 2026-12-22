//! Google Drive streaming REST API v3 sync.

use super::gdrive_oauth::{GDRIVE_TOKEN_KEY, valid_access_token};
use super::{delete_secret, get_secret};
use orbis_types::{BackupConfig, BackupLocation, BackupScope, BackupVersionEntry};
use std::io::Write;
use std::path::Path;
use std::time::Duration;

pub use super::gdrive_oauth::connect_oauth;

pub fn is_connected() -> bool {
    get_secret(GDRIVE_TOKEN_KEY).is_some()
}

pub fn disconnect() -> Result<(), String> {
    delete_secret(GDRIVE_TOKEN_KEY)
}

pub(super) fn safe_backup_name(name: &str) -> bool {
    !name.is_empty()
        && !name.contains('/')
        && !name.contains('\\')
        && !name.contains("..")
        && Path::new(name).file_name().and_then(|s| s.to_str()) == Some(name)
}

pub(super) fn list_backups(cfg: &BackupConfig) -> Result<Vec<BackupVersionEntry>, String> {
    let token = valid_access_token(&cfg.gdrive_client_id)?;
    let mut url = url::Url::parse("https://www.googleapis.com/drive/v3/files").map_err(|e| e.to_string())?;
    url.query_pairs_mut().append_pair("q", "name contains '.orbisbackup' and trashed = false").append_pair("fields", "files(id,name,size,createdTime)");
    let body = http_json("GET", url.as_str(), &token, None)?;
    let files = body.get("files").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    let mut out = Vec::new();
    for f in files {
        let Some(id) = f.get("id").and_then(|v| v.as_str()).map(str::to_owned) else { continue };
        let Some(name) = f.get("name").and_then(|v| v.as_str()).map(str::to_owned) else { continue };
        if !safe_backup_name(&name) {
            continue;
        }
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
        const CHUNK: usize = 4 * 1024 * 1024;
        let mut file = std::fs::File::open(&path).map_err(|e| e.to_string())?;
        let mut buf = vec![0_u8; CHUNK];
        let mut offset = 0_u64;
        loop {
            let n = super::s3::read_chunk(&mut file, &mut buf)?;
            if n == 0 && offset > 0 {
                return Err("Drive upload ended unexpectedly".into());
            }
            let range = if n == 0 { format!("bytes */{size}") } else { format!("bytes {offset}-{}/{size}", offset + n as u64 - 1) };
            let resp = client
                .put(&session_uri)
                .header("Content-Type", "application/gzip")
                .header("Content-Range", range)
                .body(buf[..n].to_vec())
                .send()
                .await
                .map_err(|e| format!("Drive upload failed: {e}"))?;
            if resp.status().as_u16() == 308 {
                offset += n as u64;
                continue;
            }
            let val: serde_json::Value = resp.json().await.map_err(|e| e.to_string())?;
            return val.get("id").and_then(|v| v.as_str()).map(str::to_owned).ok_or_else(|| format!("Drive upload error: {val}"));
        }
    })
}

pub(super) fn download(cfg: &BackupConfig, file_id: &str, dest: &Path) -> Result<(), String> {
    let token = valid_access_token(&cfg.gdrive_client_id)?;
    let url = format!("https://www.googleapis.com/drive/v3/files/{file_id}?alt=media");
    let dest = dest.to_path_buf();
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| e.to_string())?;
    rt.block_on(async move {
        let _ = rustls::crypto::ring::default_provider().install_default();
        // No whole-request deadline: a large catalog backup on a slow link is fine while bytes keep arriving.
        let client =
            reqwest::Client::builder().connect_timeout(Duration::from_secs(30)).read_timeout(Duration::from_secs(60)).build().map_err(|e| e.to_string())?;
        let mut resp = client.get(&url).bearer_auth(token).send().await.map_err(|e| e.to_string())?;
        if !resp.status().is_success() {
            return Err(format!("Drive download failed: {}", resp.status()));
        }
        let mut out = std::fs::File::create(&dest).map_err(|e| e.to_string())?;
        let mut total = 0_u64;
        while let Some(chunk) = resp.chunk().await.map_err(|e| e.to_string())? {
            total += chunk.len() as u64;
            if total > super::helpers::MAX_DOWNLOAD_BYTES {
                return Err("Drive download is larger than a backup can be".into());
            }
            out.write_all(&chunk).map_err(|e| e.to_string())?;
        }
        out.flush().map_err(|e| e.to_string())
    })
}

pub(super) fn delete(cfg: &BackupConfig, file_id: &str) -> Result<(), String> {
    let token = valid_access_token(&cfg.gdrive_client_id)?;
    http_json("DELETE", &format!("https://www.googleapis.com/drive/v3/files/{file_id}"), &token, None).map(|_| ())
}

pub(super) fn fetch_email(access_token: &str) -> Option<String> {
    let val = http_json("GET", "https://www.googleapis.com/oauth2/v2/userinfo", access_token, None).ok()?;
    val.get("email").and_then(|v| v.as_str()).map(str::to_owned)
}

fn http_json(method: &str, url: &str, token: &str, body: Option<String>) -> Result<serde_json::Value, String> {
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| e.to_string())?;
    rt.block_on(async move {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let client = reqwest::Client::builder().timeout(Duration::from_secs(60)).build().map_err(|e| e.to_string())?;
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

#[cfg(test)]
mod tests {
    use super::safe_backup_name;

    #[test]
    fn safe_backup_name_rejects_traversal() {
        assert!(safe_backup_name("orbis-123-0-manual.orbisbackup"));
        assert!(!safe_backup_name(""));
        assert!(!safe_backup_name("../../../Library/LaunchAgents/x.orbisbackup.plist"));
        assert!(!safe_backup_name("a/b.orbisbackup"));
        assert!(!safe_backup_name("a\\b.orbisbackup"));
        assert!(!safe_backup_name("..orbisbackup"));
    }
}
