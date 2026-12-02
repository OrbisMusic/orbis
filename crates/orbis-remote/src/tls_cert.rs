use crate::error::Result;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::net::{SocketAddr, UdpSocket};
use std::path::Path;
use std::sync::Arc;

pub struct GeneratedTls {
    pub server_config: Arc<rustls::ServerConfig>,
    pub cert_fingerprint_sha256: String,
}

/// Self-signed TLS 1.3 (`rcgen` + `rustls`) certificate generator returning both config & SHA-256 fingerprint.
pub fn generate_self_signed_tls_with_fp(san_hosts: Vec<String>) -> Result<GeneratedTls> {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let certified = rcgen::generate_simple_self_signed(san_hosts)?;
    let cert_bytes = certified.cert.der().to_vec();
    let key_bytes = certified.signing_key.serialize_der();
    build_server_config(cert_bytes, key_bytes)
}

/// Loads or creates a persistent self-signed TLS identity stored with strict `0600` permissions.
/// Regenerates when the files are missing/corrupt or the requested SAN list differs from the stored one.
pub fn load_or_create_persistent_tls(cert_dir: &Path, san_hosts: Vec<String>) -> Result<GeneratedTls> {
    fs::create_dir_all(cert_dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(cert_dir, fs::Permissions::from_mode(0o700));
    }
    let cert_path = cert_dir.join("remote-cert.der");
    let key_path = cert_dir.join("remote-key.der");
    let sans_path = cert_dir.join("remote-sans.txt");
    // Only DNS names decide reuse: the auto-detected LAN IP changes per network and must not rotate the
    // pinned fingerprint (clients pin by fingerprint, so a stale IP SAN is harmless).
    let dns_only = |list: &mut dyn Iterator<Item = &str>| -> Vec<String> {
        let mut v: Vec<String> = list.filter(|h| h.parse::<std::net::IpAddr>().is_err()).map(str::to_string).collect();
        v.sort();
        v
    };
    let sans_line = san_hosts.join("\n");
    let want = dns_only(&mut san_hosts.iter().map(String::as_str));
    if fs::read_to_string(&sans_path).is_ok_and(|s| dns_only(&mut s.lines()) == want)
        && let (Ok(cert_bytes), Ok(key_bytes)) = (fs::read(&cert_path), fs::read(&key_path))
        && let Ok(loaded) = build_server_config(cert_bytes, key_bytes)
    {
        return Ok(loaded);
    }
    let _ = rustls::crypto::ring::default_provider().install_default();
    let certified = rcgen::generate_simple_self_signed(san_hosts)?;
    let cert_bytes = certified.cert.der().to_vec();
    let key_bytes = certified.signing_key.serialize_der();
    write_private_file(&cert_path, &cert_bytes)?;
    write_private_file(&key_path, &key_bytes)?;
    write_private_file(&sans_path, sans_line.as_bytes())?;
    build_server_config(cert_bytes, key_bytes)
}

fn write_private_file(path: &Path, data: &[u8]) -> Result<()> {
    let tmp = path.with_extension(format!("tmp-{}", std::process::id()));
    let _ = fs::remove_file(&tmp);
    let mut opts = OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut f = opts.open(&tmp)?;
    f.write_all(data)?;
    f.sync_all()?;
    drop(f);
    fs::rename(&tmp, path)?;
    Ok(())
}

fn build_server_config(cert_bytes: Vec<u8>, key_bytes: Vec<u8>) -> Result<GeneratedTls> {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let cert_fingerprint_sha256 = sha256_hex(&cert_bytes);
    let cert_der = CertificateDer::from(cert_bytes);
    let key_der = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key_bytes));
    let cfg = rustls::ServerConfig::builder().with_no_client_auth().with_single_cert(vec![cert_der], key_der)?;
    Ok(GeneratedTls { server_config: Arc::new(cfg), cert_fingerprint_sha256 })
}

pub fn build_tls_sans(local_addr: SocketAddr, instance_name: &str) -> Vec<String> {
    let mut sans = vec!["localhost".into(), "127.0.0.1".into(), "::1".into(), "orbis.local".into()];
    if let Some(host) = sanitize_host_label(instance_name) {
        let candidate = format!("{host}.local");
        if !sans.contains(&candidate) {
            sans.push(candidate);
        }
    }
    if !local_addr.ip().is_unspecified() {
        let ip = local_addr.ip().to_string();
        if !sans.contains(&ip) {
            sans.push(ip);
        }
    }
    if let Ok(sock) = UdpSocket::bind("0.0.0.0:0")
        && sock.connect("8.8.8.8:80").is_ok()
        && let Ok(addr) = sock.local_addr()
    {
        let ip = addr.ip().to_string();
        if !sans.contains(&ip) {
            sans.push(ip);
        }
    }
    sans
}

/// Lowercase DNS label (`[a-z0-9-]`, no leading/trailing `-`) derived from an instance name; `None` if empty.
pub(crate) fn sanitize_host_label(raw: &str) -> Option<String> {
    let s: String = raw.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c.to_ascii_lowercase() } else { '-' }).collect();
    let trimmed = s.trim_matches('-');
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

/// FIPS 180-4 SHA-256 lowercase hex digest for TLS certificate DER pinning.
pub fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3,
        0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
        0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13,
        0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208,
        0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let mut h: [u32; 8] = [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut msg = Vec::with_capacity(data.len() + 72);
    msg.extend_from_slice(data);
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.as_chunks::<64>().0 {
        let mut w = [0_u32; 64];
        for (i, b) in chunk.as_chunks::<4>().0.iter().enumerate() {
            w[i] = u32::from_be_bytes(*b);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (slot, delta) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *slot = slot.wrapping_add(delta);
        }
    }
    let mut hex = String::with_capacity(64);
    for word in h {
        use std::fmt::Write;
        let _ = write!(hex, "{word:08x}");
    }
    hex
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn sha256_hex_known_answers() {
        assert_eq!(sha256_hex(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        // Two-block message (56 bytes) exercises padding across a block boundary.
        assert_eq!(sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"), "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1");
    }

    #[test]
    fn persistent_tls_reuses_identity_and_regenerates_on_san_change_or_corruption() {
        let dir = std::env::temp_dir().join(format!("orbis-tls-persist-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let sans = vec!["localhost".to_string(), "127.0.0.1".to_string()];
        let a = load_or_create_persistent_tls(&dir, sans.clone()).unwrap();
        let b = load_or_create_persistent_tls(&dir, sans.clone()).unwrap();
        assert_eq!(a.cert_fingerprint_sha256, b.cert_fingerprint_sha256, "restart must keep the pinned fingerprint");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(dir.join("remote-key.der")).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }
        let ip_moved = load_or_create_persistent_tls(&dir, vec!["localhost".into(), "10.0.0.9".into()]).unwrap();
        assert_eq!(b.cert_fingerprint_sha256, ip_moved.cert_fingerprint_sha256, "LAN IP change must keep the fingerprint");
        let c = load_or_create_persistent_tls(&dir, vec!["localhost".into(), "studio.local".into()]).unwrap();
        assert_ne!(b.cert_fingerprint_sha256, c.cert_fingerprint_sha256, "DNS SAN change must regenerate");
        fs::write(dir.join("remote-key.der"), b"garbage").unwrap();
        let d = load_or_create_persistent_tls(&dir, vec!["localhost".into(), "studio.local".into()]).unwrap();
        assert_ne!(c.cert_fingerprint_sha256, d.cert_fingerprint_sha256, "corrupt key must regenerate");
        let _ = fs::remove_dir_all(&dir);
    }
}
