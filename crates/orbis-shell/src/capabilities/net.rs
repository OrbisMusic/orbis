//! Network allowlist, public-IP filter and DNS resolver for mod fetches.

use super::CapError;
use std::net::{IpAddr, SocketAddr};

pub(crate) fn check_net_allowlist(url: &str, allowlist: &[String]) -> Result<(), CapError> {
    if url.chars().any(char::is_control) {
        return Err(CapError::DomainNotAllowed);
    }
    let parsed = reqwest::Url::parse(url).map_err(|_| CapError::DomainNotAllowed)?;
    if !matches!(parsed.scheme(), "http" | "https") || parsed.cannot_be_a_base() {
        return Err(CapError::DomainNotAllowed);
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(CapError::DomainNotAllowed);
    }
    let Some(host) = parsed.host_str() else {
        return Err(CapError::DomainNotAllowed);
    };
    let host = host.to_ascii_lowercase();
    if host.is_empty() || host.ends_with('.') || host.contains("..") {
        return Err(CapError::DomainNotAllowed);
    }
    if allowlist.iter().any(|pat| domain_matches(&host, pat)) { Ok(()) } else { Err(CapError::DomainNotAllowed) }
}

fn domain_matches(host: &str, pattern: &str) -> bool {
    let pat = pattern.trim().to_ascii_lowercase();
    if pat.is_empty() || pat.ends_with('.') {
        return false;
    }
    if let Some(base) = pat.strip_prefix("*.") {
        if base.is_empty() || base.contains('*') || base.starts_with('.') {
            return false;
        }
        let Some(prefix) = host.strip_suffix(base) else {
            return false;
        };
        return prefix.ends_with('.') && prefix.len() > 1;
    }
    !pat.contains('*') && host == pat
}

/// `false` for loopback, private (RFC 1918 / ULA), link-local, CGNAT, multicast, and other
/// non-global addresses that an allowlisted domain must not resolve to (DNS-rebinding SSRF).
pub(crate) fn is_public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let [a, b, ..] = v4.octets();
            !(v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || v4.is_unspecified()
                || v4.is_broadcast()
                || v4.is_multicast()
                || v4.is_documentation()
                || a == 0
                || (a == 100 && (64..128).contains(&b))
                || a >= 240)
        }
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return is_public_ip(IpAddr::V4(v4));
            }
            let seg0 = v6.segments()[0];
            !(v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || (seg0 & 0xfe00) == 0xfc00
                || (seg0 & 0xffc0) == 0xfe80
                || seg0 == 0x2001 && v6.segments()[1] == 0x0db8)
        }
    }
}

/// System DNS resolution that drops non-public addresses. IP-literal URLs never reach a resolver,
/// so a manifest that allowlists e.g. `127.0.0.1` explicitly still works.
pub(crate) struct PublicOnlyResolver;

impl reqwest::dns::Resolve for PublicOnlyResolver {
    fn resolve(&self, name: reqwest::dns::Name) -> reqwest::dns::Resolving {
        let host = name.as_str().to_string();
        Box::pin(async move {
            let addrs: Vec<SocketAddr> = tokio::net::lookup_host((host.as_str(), 0)).await?.filter(|a| is_public_ip(a.ip())).collect();
            if addrs.is_empty() {
                return Err(format!("{host} resolves only to non-public addresses").into());
            }
            Ok(Box::new(addrs.into_iter()) as reqwest::dns::Addrs)
        })
    }
}
