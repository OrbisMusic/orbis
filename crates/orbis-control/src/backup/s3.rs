//! S3 / S3-compatible (AWS S3, Cloudflare R2, MinIO) streaming client using AWS Signature V4.

use super::keychain;
use orbis_types::{BackupConfig, BackupLocation, BackupScope, BackupVersionEntry};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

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
    let (payload_hash, size) = hash_file_sha256(file_path)?;
    let key = format!("{}{file_name}", normalized_prefix(&cfg.s3_prefix));
    let (url, amz_date, auth) = sign_request(cfg, &secret, "PUT", &key, "", &payload_hash)?;
    let path = file_path.to_path_buf();
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| e.to_string())?;
    rt.block_on(async move {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let client = reqwest::Client::builder().timeout(std::time::Duration::from_secs(300)).build().map_err(|e| e.to_string())?;
        let resp = client
            .put(&url)
            .header("x-amz-date", &amz_date)
            .header("x-amz-content-sha256", &payload_hash)
            .header("Content-Length", size.to_string())
            .header("Authorization", auth)
            .body(stream_file_body(path))
            .send()
            .await
            .map_err(|e| format!("S3 upload failed: {e}"))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(format!("S3 {status}: {text}"));
        }
        Ok(key)
    })
}

pub(super) fn download(cfg: &BackupConfig, key: &str, dest: &Path) -> Result<(), String> {
    let secret = keychain::get_secret(S3_SECRET_KEY).ok_or_else(|| "S3 secret key not configured".to_string())?;
    let payload_hash = hex_lower(&Sha256::digest(b""));
    let (url, amz_date, auth) = sign_request(cfg, &secret, "GET", key, "", &payload_hash)?;
    let dest = dest.to_path_buf();
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| e.to_string())?;
    rt.block_on(async move {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let client = reqwest::Client::builder().timeout(std::time::Duration::from_secs(300)).build().map_err(|e| e.to_string())?;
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
        let mut out = tokio::fs::File::create(&dest).await.map_err(|e| format!("write download: {e}"))?;
        while let Some(chunk) = resp.chunk().await.map_err(|e| format!("S3 read failed: {e}"))? {
            out.write_all(&chunk).await.map_err(|e| format!("write download: {e}"))?;
        }
        out.flush().await.map_err(|e| e.to_string())
    })
}

pub(super) fn delete(cfg: &BackupConfig, key: &str) -> Result<(), String> {
    let secret = keychain::get_secret(S3_SECRET_KEY).ok_or_else(|| "S3 secret key not configured".to_string())?;
    run_bytes_request(cfg, &secret, "DELETE", key, "", b"").map(|_| ())
}

fn hash_file_sha256(path: &Path) -> Result<(String, u64), String> {
    let mut file = std::fs::File::open(path).map_err(|e| format!("open archive: {e}"))?;
    let size = file.metadata().map_err(|e| e.to_string())?.len();
    let mut hasher = Sha256::new();
    std::io::copy(&mut file, &mut hasher).map_err(|e| format!("hash archive: {e}"))?;
    Ok((hex_lower(&hasher.finalize()), size))
}

pub(super) fn stream_file_body(path: PathBuf) -> reqwest::Body {
    let stream = futures_util::stream::unfold(None::<tokio::fs::File>, move |state| {
        let path = path.clone();
        async move {
            let mut file = match state {
                Some(f) => f,
                None => tokio::fs::File::open(&path).await.ok()?,
            };
            let mut buf = vec![0_u8; 64 * 1024];
            match file.read(&mut buf).await {
                Ok(0) => None,
                Ok(n) => {
                    buf.truncate(n);
                    Some((Ok::<Vec<u8>, std::io::Error>(buf), Some(file)))
                }
                Err(e) => Some((Err(e), None)),
            }
        }
    });
    reqwest::Body::wrap_stream(stream)
}

fn sign_request(cfg: &BackupConfig, secret: &str, method: &str, key: &str, query: &str, payload_hash: &str) -> Result<(String, String, String), String> {
    if cfg.s3_bucket.trim().is_empty() || cfg.s3_access_key.trim().is_empty() {
        return Err("S3 bucket and access key are required".into());
    }
    let endpoint = if cfg.s3_endpoint.trim().is_empty() {
        format!("https://s3.{}.amazonaws.com", cfg.s3_region.trim())
    } else {
        cfg.s3_endpoint.trim().trim_end_matches('/').to_string()
    };
    let parsed = url::Url::parse(&endpoint).map_err(|e| format!("invalid S3 endpoint: {e}"))?;
    let host = parsed.host_str().ok_or_else(|| "S3 endpoint missing host".to_string())?;
    let host_header = match parsed.port() {
        Some(p) => format!("{host}:{p}"),
        None => host.to_string(),
    };
    let encoded_key = key.split('/').filter(|s| !s.is_empty()).map(pct_encode).collect::<Vec<_>>().join("/");
    let uri_path = if encoded_key.is_empty() { format!("/{}", cfg.s3_bucket.trim()) } else { format!("/{}/{encoded_key}", cfg.s3_bucket.trim()) };
    let url = if query.is_empty() { format!("{endpoint}{uri_path}") } else { format!("{endpoint}{uri_path}?{query}") };
    let (amz_date, date_stamp) = utc_stamps();
    let canonical_headers = format!("host:{host_header}\nx-amz-content-sha256:{payload_hash}\nx-amz-date:{amz_date}\n");
    let signed_headers = "host;x-amz-content-sha256;x-amz-date";
    let canonical_req = format!("{method}\n{uri_path}\n{query}\n{canonical_headers}\n{signed_headers}\n{payload_hash}");
    let region = cfg.s3_region.trim();
    let scope = format!("{date_stamp}/{region}/s3/aws4_request");
    let string_to_sign = format!("AWS4-HMAC-SHA256\n{amz_date}\n{scope}\n{}", hex_lower(&Sha256::digest(canonical_req.as_bytes())));
    let sig_key = signing_key(secret, &date_stamp, region);
    let sig = hex_lower(&hmac_sha256(&sig_key, string_to_sign.as_bytes()));
    let auth = format!("AWS4-HMAC-SHA256 Credential={}/{scope}, SignedHeaders={signed_headers}, Signature={sig}", cfg.s3_access_key.trim());
    Ok((url, amz_date, auth))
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

fn signing_key(secret: &str, date: &str, region: &str) -> Vec<u8> {
    let k_date = hmac_sha256(format!("AWS4{secret}").as_bytes(), date.as_bytes());
    let k_region = hmac_sha256(&k_date, region.as_bytes());
    let k_service = hmac_sha256(&k_region, b"s3");
    hmac_sha256(&k_service, b"aws4_request")
}

fn hex_lower(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub(crate) fn hmac_sha256(key: &[u8], data: &[u8]) -> Vec<u8> {
    let mut k_pad = [0_u8; 64];
    if key.len() > 64 {
        k_pad[..32].copy_from_slice(&Sha256::digest(key));
    } else {
        k_pad[..key.len()].copy_from_slice(key);
    }
    let (mut ipad, mut opad) = ([0x36_u8; 64], [0x5c_u8; 64]);
    for i in 0..64 {
        ipad[i] ^= k_pad[i];
        opad[i] ^= k_pad[i];
    }
    let inner = Sha256::new().chain_update(ipad).chain_update(data).finalize();
    Sha256::new().chain_update(opad).chain_update(inner).finalize().to_vec()
}

fn normalized_prefix(p: &str) -> String {
    let trimmed = p.trim().trim_start_matches('/');
    if trimmed.is_empty() || trimmed.ends_with('/') { trimmed.to_string() } else { format!("{trimmed}/") }
}

fn pct_encode(s: &str) -> String {
    url::form_urlencoded::byte_serialize(s.as_bytes()).collect::<String>().replace('+', "%20")
}

fn xml_tag(xml: &str, tag: &str) -> Option<String> {
    let start = xml.find(&format!("<{tag}>"))? + tag.len() + 2;
    let end = xml[start..].find(&format!("</{tag}>"))?;
    Some(xml[start..start + end].to_string())
}

fn utc_stamps() -> (String, String) {
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs()) as i64;
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let (h, m, s) = (rem / 3600, (rem % 3600) / 60, rem % 60);
    let (y, mo, d) = civil_from_days(days);
    (format!("{y:04}{mo:02}{d:02}T{h:02}{m:02}{s:02}Z"), format!("{y:04}{mo:02}{d:02}"))
}

fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    (y + i64::from(m <= 2), m, d)
}
