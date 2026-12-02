use crate::remote_cmd::flag_value;
use orbis_control::{OrbisCore, TokioRuntimeHost, UdsDaemon, default_socket_path};
use orbis_db::{OrbisDb, OrbisStore};
use orbis_remote::{PIN_TTL_SECS, PairingManager, RemoteConfig, RemoteServer};
use std::net::SocketAddr;
use std::process::ExitCode;
use std::sync::Arc;

pub(crate) fn cmd_daemon(args: &[String]) -> ExitCode {
    let bind: SocketAddr = match flag_value(args, "--bind") {
        Some(raw) => match raw.parse() {
            Ok(addr) => addr,
            Err(_) => {
                eprintln!("orbis daemon: invalid --bind address '{raw}' (expected ip:port)");
                return ExitCode::FAILURE;
            }
        },
        None => SocketAddr::from(([0, 0, 0, 0], 47675)),
    };
    let enable_tls = !args.iter().any(|a| a == "--no-tls");
    if !enable_tls && !bind.ip().is_loopback() {
        // Cleartext would hand the pairing PIN and the never-expiring device token to anyone on the network.
        eprintln!("orbis daemon: --no-tls is only allowed with a loopback --bind (e.g. --bind 127.0.0.1:47675)");
        return ExitCode::FAILURE;
    }
    let app_dir = OrbisStore::app_support_dir();
    let tracks = OrbisStore::open_default().map(|s| s.load_catalog().0).unwrap_or_default();
    let Ok(core) = OrbisCore::start(&app_dir, tracks) else {
        eprintln!("orbis daemon: failed to start OrbisCore");
        return ExitCode::FAILURE;
    };
    let Ok(rt) = TokioRuntimeHost::start() else { return ExitCode::FAILURE };
    let sock = default_socket_path();
    let _uds = match UdsDaemon::start(&rt, core.clone(), &sock) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("orbis daemon: UDS error: {e}");
            return ExitCode::FAILURE;
        }
    };
    let db = OrbisDb::open(&app_dir.join("orbis.sqlite")).ok();
    let auth = Arc::new(PairingManager::new(db));
    let server = match RemoteServer::start(
        &rt,
        core,
        Arc::clone(&auth),
        RemoteConfig {
            bind_addr: bind,
            instance_name: "Orbis Music".into(),
            advertise_mdns: !bind.ip().is_loopback(),
            enable_tls,
            tls_dir: Some(app_dir.join("remote-tls")),
        },
    ) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("orbis daemon: remote error: {e}");
            return ExitCode::FAILURE;
        }
    };
    println!("Orbis Daemon listening on {} (TLS={enable_tls})", server.local_addr);
    if let Some(ref fp) = server.cert_fingerprint_sha256 {
        println!("TLS SHA-256 Fingerprint: {fp}");
    }
    println!("Unix socket (0600): {}", sock.display());
    // Pairing is closed unless asked for, and then only for a bounded window (the daemon binds 0.0.0.0).
    match pair_window_minutes(args) {
        Some(mins) => {
            rt.spawn(async move {
                let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(mins * 60);
                let mut tick = tokio::time::interval(std::time::Duration::from_secs(PIN_TTL_SECS));
                loop {
                    tick.tick().await;
                    if tokio::time::Instant::now() >= deadline {
                        break;
                    }
                    println!("6-Digit Pairing PIN: {}", auth.rotate_pin());
                }
                auth.expire_pin_now();
                println!("Pairing window closed; restart with --pair to pair another device");
            });
        }
        None => println!("Pairing closed; run `orbis daemon --pair [MINUTES]` to pair a device"),
    }
    rt.block_on(async {
        let _ = tokio::signal::ctrl_c().await;
    });
    ExitCode::SUCCESS
}

/// `--pair [MINUTES]` → pairing window length (default 5, max 60); `None` keeps pairing closed.
fn pair_window_minutes(args: &[String]) -> Option<u64> {
    let i = args.iter().position(|a| a == "--pair")?;
    Some(args.get(i + 1).and_then(|v| v.parse::<u64>().ok()).unwrap_or(5).clamp(1, 60))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::pair_window_minutes;

    #[test]
    fn pairing_stays_closed_without_flag_and_is_bounded_with_it() {
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(pair_window_minutes(&a(&["--bind", "0.0.0.0:1"])), None);
        assert_eq!(pair_window_minutes(&a(&["--pair"])), Some(5));
        assert_eq!(pair_window_minutes(&a(&["--pair", "--no-tls"])), Some(5));
        assert_eq!(pair_window_minutes(&a(&["--pair", "10"])), Some(10));
        assert_eq!(pair_window_minutes(&a(&["--pair", "9999"])), Some(60));
    }
}
