use anyhow::Result;
use mdns_sd::{ServiceDaemon, ServiceEvent, ServiceInfo};
use std::collections::HashMap;
use std::time::{Duration, Instant};

pub const ORBIS_MDNS_TYPE: &str = "_orbis-remote._tcp.local.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveredHost {
    pub fullname: String,
    pub host: String,
    pub port: u16,
}

/// Advertises `_orbis-remote._tcp.local.` via Bonjour/mDNS (RFC 6762 / RFC 6763).
pub struct MdnsAdvertiser {
    daemon: ServiceDaemon,
    fullname: String,
}

impl MdnsAdvertiser {
    pub fn start(instance_name: &str, port: u16) -> Result<Self> {
        let daemon = ServiceDaemon::new()?;
        let host_label = format!("{}.local.", sanitize_host(instance_name));
        let mut props = HashMap::new();
        props.insert("app".into(), "orbis-music".into());
        props.insert("ver".into(), "1".into());
        let info = ServiceInfo::new(
            ORBIS_MDNS_TYPE,
            instance_name,
            &host_label,
            "",
            port,
            props,
        )?.enable_addr_auto();
        let fullname = info.get_fullname().to_string();
        daemon.register(info)?;
        Ok(Self { daemon, fullname })
    }

    pub fn fullname(&self) -> &str {
        &self.fullname
    }
}

impl Drop for MdnsAdvertiser {
    fn drop(&mut self) {
        let _ = self.daemon.unregister(&self.fullname);
        let _ = self.daemon.shutdown();
    }
}

/// Discovers Orbis Music hosts advertising on the local LAN within `timeout_ms`.
pub fn discover_remote_hosts(timeout_ms: u64) -> Vec<DiscoveredHost> {
    let Ok(daemon) = ServiceDaemon::new() else { return Vec::new() };
    let Ok(rx) = daemon.browse(ORBIS_MDNS_TYPE) else { return Vec::new() };
    let deadline = Instant::now() + Duration::from_millis(timeout_ms.clamp(100, 5_000));
    let mut found = Vec::new();
    while Instant::now() < deadline {
        let left = deadline.saturating_duration_since(Instant::now());
        match rx.recv_timeout(left.min(Duration::from_millis(100))) {
            Ok(ServiceEvent::ServiceResolved(info)) => {
                let addr = info
                    .get_addresses_v4()
                    .into_iter()
                    .next()
                    .map(|ip| ip.to_string())
                    .unwrap_or_else(|| info.get_hostname().trim_end_matches('.').to_string());
                let entry = DiscoveredHost {
                    fullname: info.get_fullname().to_string(),
                    host: addr,
                    port: info.get_port(),
                };
                if !found.contains(&entry) {
                    found.push(entry);
                    if found.len() >= 64 {
                        break;
                    }
                }
            }
            Ok(_) => {}
            Err(e) if e.to_string().to_ascii_lowercase().contains("time") => continue,
            Err(_) => break,
        }
    }
    let _ = daemon.shutdown();
    found
}

fn sanitize_host(raw: &str) -> String {
    let s: String = raw
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' { c.to_ascii_lowercase() } else { '-' })
        .collect();
    let trimmed = s.trim_matches('-');
    if trimmed.is_empty() { "orbis-host".into() } else { trimmed.to_string() }
}
