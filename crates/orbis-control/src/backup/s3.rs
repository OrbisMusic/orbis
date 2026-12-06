//! S3 / S3-compatible (AWS S3, Cloudflare R2, MinIO) streaming client using AWS Signature V4.

use super::keychain;
use super::s3_sig::{hex_lower, normalized_prefix, pct_encode, sign_request};
use orbis_types::{BackupConfig, BackupLocation, BackupScope, BackupVersionEntry};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::Path;

const S3_SECRET_KEY: &str = "s3-secret-key";

pub fn save_secret(secret: &str) -> Result<(), String> {
    keychain::set_secret(S3_SECRET_KEY, secret)
}

pub fn has_secret() -> bool {
    keychain::get_secret(S3_SECRET_KEY).is_some()
}

pub(super) fn list_backups(cfg: &BackupConfig) -> Result<Vec<BackupVersionEntry>, String> {
    let secret = keychain::get_secret(S3_SECRET_KEY).ok_or_else(|| "S3 secret key not configured".to_string())?;
    let prefix = normalized_prefix(&cfg.s3_prefix);
    let query = format!("list-type=2&prefix={}", pct_encode(&prefix));
    let xml = run_bytes_request(cfg, &secret, "GET", "", &query, b"")?;
    let body = String::from_utf8_lossy(&xml);
    let mut out = Vec::new();
    for chunk in body.split("<Contents>").skip(1) {
        let Some(key) = xml_tag(chunk, "Key") else { continue };
        if !key.ends_with(".orbisbackup") {
            continue;
        }
        let size = xml_tag(chunk, "Size").and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
        let file_name = key.rsplit('/').next().unwrap_or(&key).to_string();
        let created_unix = file_name.strip_prefix("orbis-").and_then(|s| s.split('-').next()).and_then(|n| n.parse().ok()).unwrap_or(0);
        out.push(BackupVersionEntry {
            id: format!("s3:{key}"),
            file_name,
            created_unix,
            size_bytes: size,
            scope: BackupScope::default(),
            location: BackupLocation::S3,
            note: "S3".into(),
            local_path: None,
            remote_id: Some(key),
        });
    }
    Ok(out)
}

pub(super) fn upload(cfg: &BackupConfig, file_path: &Path, file_name: &str) -> Result<String, String> {
    let secret = keychain::get_secret(S3_SECRET_KEY).ok_or_else(|| "S3 secret key not configured".to_string())?;
    let key = format!("{}{file_name}", normalized_prefix(&cfg.s3_prefix));
    let size = std::fs::metadata(file_path).map_err(|e| format!("stat archive: {e}"))?.len();
    const PART: usize = 5 * 1024 * 1024;
    if size as usize <= PART {
        let bytes = std::fs::read(file_path).map_err(|e| format!("read archive: {e}"))?;
        run_bytes_request(cfg, &secret, "PUT", &key, "", &bytes)?;
        return Ok(key);
    }
    let init_xml = run_bytes_request(cfg, &secret, "POST", &key, "uploads=", b"")?;
    let upload_id = xml_tag(&String::from_utf8_lossy(&init_xml), "UploadId").ok_or_else(|| "S3 missing UploadId".to_string())?;
    let mut file = std::fs::File::open(file_path).map_err(|e| format!("open archive: {e}"))?;
    let mut buf = vec![0_u8; PART];
    let mut parts = Vec::new();
    let mut part_no = 1_usize;
    loop {
        let n = read_chunk(&mut file, &mut buf)?;
        if n == 0 {
            break;
        }
        let q = format!("partNumber={part_no}&uploadId={}", pct_encode(&upload_id));
        let etag = put_part_with_etag(cfg, &secret, &key, &q, &buf[..n])?;
        parts.push(format!("<Part><PartNumber>{part_no}</PartNumber><ETag>{etag}</ETag></Part>"));
        part_no += 1;
    }
    let complete = format!("<CompleteMultipartUpload>{}</CompleteMultipartUpload>", parts.concat());
    run_bytes_request(cfg, &secret, "POST", &key, &format!("uploadId={}", pct_encode(&upload_id)), complete.as_bytes())?;
    Ok(key)
}

pub(super) fn download(cfg: &BackupConfig, key: &str, dest: &Path) -> Result<(), String> {
    let secret = keychain::get_secret(S3_SECRET_KEY).ok_or_else(|| "S3 secret key not configured".to_string())?;
    let payload_hash = hex_lower(&Sha256::digest(b""));
    let (url, amz_date, auth) = sign_request(cfg, &secret, "GET", key, "", &payload_hash)?;
    let dest = dest.to_path_buf();
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| e.to_string())?;
    rt.block_on(async move {
        let _ = rustls::crypto::ring::default_provider().install_default();
        // No whole-request deadline: a large catalog backup on a slow link is fine while bytes keep arriving.
        let client = reqwest::Client::builder()
            .connect_timeout(std::time::Duration::from_secs(30))
            .read_timeout(std::time::Duration::from_secs(60))
            .build()
            .map_err(|e| e.to_string())?;
        let mut resp = client
            .get(&url)
            .header("x-amz-date", &amz_date)
            .header("x-amz-content-sha256", &payload_hash)
            .header("Authorization", auth)
            .send()
            .await
            .map_err(|e| format!("S3 download failed: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("S3 {}", resp.status()));
        }
        let mut out = std::fs::File::create(&dest).map_err(|e| format!("write download: {e}"))?;
        let mut total = 0_u64;
        while let Some(chunk) = resp.chunk().await.map_err(|e| format!("S3 read failed: {e}"))? {
            total += chunk.len() as u64;
            if total > super::helpers::MAX_DOWNLOAD_BYTES {
                return Err("S3 download is larger than a backup can be".into());
            }
            out.write_all(&chunk).map_err(|e| format!("write download: {e}"))?;
        }
        out.flush().map_err(|e| e.to_string())
    })
}

pub(super) fn delete(cfg: &BackupConfig, key: &str) -> Result<(), String> {
    let secret = keychain::get_secret(S3_SECRET_KEY).ok_or_else(|| "S3 secret key not configured".to_string())?;
    run_bytes_request(cfg, &secret, "DELETE", key, "", b"").map(|_| ())
}

pub(super) fn read_chunk(file: &mut std::fs::File, buf: &mut [u8]) -> Result<usize, String> {
    let mut n = 0_usize;
    while n < buf.len() {
        let r = file.read(&mut buf[n..]).map_err(|e| format!("read archive: {e}"))?;
        if r == 0 {
            break;
        }
        n += r;
    }
    Ok(n)
}

fn put_part_with_etag(cfg: &BackupConfig, secret: &str, key: &str, query: &str, body: &[u8]) -> Result<String, String> {
    let payload_hash = hex_lower(&Sha256::digest(body));
    let (url, amz_date, auth) = sign_request(cfg, secret, "PUT", key, query, &payload_hash)?;
    let body_owned = body.to_vec();
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| e.to_string())?;
    rt.block_on(async move {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let client = reqwest::Client::builder().timeout(std::time::Duration::from_secs(300)).build().map_err(|e| e.to_string())?;
        let resp = client
            .put(&url)
            .header("x-amz-date", &amz_date)
            .header("x-amz-content-sha256", &payload_hash)
            .header("Authorization", auth)
            .body(body_owned)
            .send()
            .await
            .map_err(|e| format!("S3 part failed: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("S3 part {}", resp.status()));
        }
        Ok(resp.headers().get("etag").and_then(|v| v.to_str().ok()).unwrap_or_default().to_string())
    })
}

fn run_bytes_request(cfg: &BackupConfig, secret: &str, method: &str, key: &str, query: &str, body: &[u8]) -> Result<Vec<u8>, String> {
    let payload_hash = hex_lower(&Sha256::digest(body));
    let (url, amz_date, auth) = sign_request(cfg, secret, method, key, query, &payload_hash)?;
    let body_owned = body.to_vec();
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| e.to_string())?;
    rt.block_on(async move {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let client = reqwest::Client::builder().timeout(std::time::Duration::from_secs(60)).build().map_err(|e| e.to_string())?;
        let m = reqwest::Method::from_bytes(method.as_bytes()).map_err(|e| e.to_string())?;
        let resp = client
            .request(m, &url)
            .header("x-amz-date", &amz_date)
            .header("x-amz-content-sha256", &payload_hash)
            .header("Authorization", auth)
            .body(body_owned)
            .send()
            .await
            .map_err(|e| format!("S3 request failed: {e}"))?;
        let status = resp.status();
        let bytes = resp.bytes().await.map_err(|e| format!("S3 read failed: {e}"))?;
        if !status.is_success() {
            return Err(format!("S3 {status}: {}", String::from_utf8_lossy(&bytes)));
        }
        Ok(bytes.to_vec())
    })
}

fn xml_tag(xml: &str, tag: &str) -> Option<String> {
    let start = xml.find(&format!("<{tag}>"))? + tag.len() + 2;
    let end = xml[start..].find(&format!("</{tag}>"))?;
    Some(xml[start..start + end].to_string())
}
