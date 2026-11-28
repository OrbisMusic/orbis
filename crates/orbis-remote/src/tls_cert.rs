use anyhow::Result;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use std::net::{SocketAddr, UdpSocket};
use std::sync::Arc;

/// Self-signed TLS 1.3 (`rcgen` + `rustls`) certificate generator for LAN / Tailscale HTTPS+WSS.
pub fn generate_self_signed_tls(san_hosts: Vec<String>) -> Result<Arc<rustls::ServerConfig>> {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let certified = rcgen::generate_simple_self_signed(san_hosts)?;
    let cert_der = CertificateDer::from(certified.cert.der().to_vec());
    let key_der = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(
        certified.signing_key.serialize_der(),
    ));
    let cfg = rustls::ServerConfig::builder()
        .with_no_client_auth()
        .with_single_cert(vec![cert_der], key_der)?;
    Ok(Arc::new(cfg))
}

pub fn build_tls_sans(local_addr: SocketAddr, instance_name: &str) -> Vec<String> {
    let mut sans = vec![
        "localhost".into(),
        "127.0.0.1".into(),
        "::1".into(),
        "orbis.local".into(),
    ];
    let mdns_host: String = instance_name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    let trimmed = mdns_host.trim_matches('-');
    if !trimmed.is_empty() {
        let candidate = format!("{trimmed}.local");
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
