use orbis_types::BackupConfig;
use sha2::{Digest, Sha256};
use std::time::{SystemTime, UNIX_EPOCH};

pub(super) fn sign_request(
    cfg: &BackupConfig,
    secret: &str,
    method: &str,
    key: &str,
    query: &str,
    payload_hash: &str,
) -> Result<(String, String, String), String> {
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

pub(super) fn normalized_prefix(p: &str) -> String {
    let trimmed = p.trim().trim_start_matches('/');
    if trimmed.is_empty() || trimmed.ends_with('/') { trimmed.to_string() } else { format!("{trimmed}/") }
}

pub(super) fn pct_encode(s: &str) -> String {
    url::form_urlencoded::byte_serialize(s.as_bytes()).collect::<String>().replace('+', "%20")
}

pub(super) fn hex_lower(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn signing_key(secret: &str, date: &str, region: &str) -> Vec<u8> {
    let k_date = hmac_sha256(format!("AWS4{secret}").as_bytes(), date.as_bytes());
    let k_region = hmac_sha256(&k_date, region.as_bytes());
    let k_service = hmac_sha256(&k_region, b"s3");
    hmac_sha256(&k_service, b"aws4_request")
}

fn hmac_sha256(key: &[u8], data: &[u8]) -> Vec<u8> {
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

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::{hex_lower, hmac_sha256};

    #[test]
    fn hmac_sha256_matches_rfc4231_vector() {
        let sig = hmac_sha256(&[0x0b; 20], b"Hi There");
        assert_eq!(hex_lower(&sig), "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7");
    }
}
