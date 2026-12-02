mod remote_cmd;
mod ui_cmds;

use orbis_control::{OrbisCore, TokioRuntimeHost, UdsClient, UdsDaemon, connect_uds_handle, default_socket_path, parse_slash_command};
use orbis_db::{OrbisDb, OrbisStore};
use orbis_mcp::{OrbisMcpServer, serve_http_mcp};
use orbis_remote::{PIN_TTL_SECS, PairingManager, RemoteConfig, RemoteServer, discover_remote_hosts};
use orbis_types::OrbisCommand;
use remote_cmd::{cmd_connect, flag_value, resolve_cli_token, send_remote_ctl};
use std::net::SocketAddr;
use std::process::ExitCode;
use std::sync::Arc;
use ui_cmds::{cmd_check, cmd_commands, cmd_do, cmd_shot, cmd_skill, cmd_status};

fn main() -> ExitCode {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("status") | Some("--status") => cmd_status(),
        Some("discover") => cmd_discover(),
        Some("daemon") => cmd_daemon(&args[1..]),
        Some("ctl") => cmd_ctl(&args[1..]),
        Some("mcp") => cmd_mcp(&args[1..]),
        Some("do") => cmd_do(&args[1..]),
        Some("check") => cmd_check(&args[1..]),
        Some("commands") => cmd_commands(),
        Some("shot") => cmd_shot(&args[1..]),
        Some("--skill") => cmd_skill(),
        Some("--connect") => cmd_connect(&args[1..]),
        Some("--version") | Some("-V") => {
            println!("Orbis Music v{}", orbis_types::APP_VERSION);
            ExitCode::SUCCESS
        }
        Some("--help") | Some("-h") => {
            println!(
                "Orbis Music v{}\n\
                 Usage:\n  \
                   orbis                                                 Launch native 120Hz GPUI desktop app\n  \
                   orbis --version                                       Print app version from CHANGELOG.md\n  \
                   ORBIS_TOKEN=<T> orbis --connect <host> [--cert-fp FP] Mac-to-Mac native GPUI remote mode\n  \
                   orbis daemon [--bind ADDR] [--no-tls] [--pair [MIN]] Run headless core + UDS + Remote + mDNS (--pair: open PIN pairing for MIN minutes, default 5)\n  \
                   ORBIS_TOKEN=<T> orbis ctl [--host H --cert-fp FP] <c> Control local or remote Orbis daemon\n  \
                   orbis mcp [--http 127.0.0.1:47674]                    Run MCP server (attaches to live orbis.sock)\n  \
                   orbis discover                                        Discover LAN hosts via Bonjour mDNS\n  \
                   orbis status                                          Merge live GUI (ui.sock) + library state as JSON\n  \
                   orbis do <cmd> [json-args]                            Run a UI/core command (see `orbis commands`)\n  \
                   orbis check <path>                                    Validate a mod dir, theme or layout JSON\n  \
                   orbis commands                                        List every command in COMMAND_CATALOG\n  \
                   orbis shot [file.png]                                 Capture the live Orbis window as PNG\n  \
                   orbis --skill                                         Print the AGENTS.md customizer manual",
                orbis_types::APP_VERSION
            );
            ExitCode::SUCCESS
        }
        _ => {
            orbis_ui::run_orbis_gui();
            ExitCode::SUCCESS
        }
    }
}

fn cmd_discover() -> ExitCode {
    let out: Vec<_> = discover_remote_hosts(1_500).into_iter().map(|h| serde_json::json!({"name": h.fullname, "host": h.host, "port": h.port})).collect();
    println!("{}", serde_json::to_string_pretty(&out).unwrap_or_default());
    ExitCode::SUCCESS
}

fn cmd_daemon(args: &[String]) -> ExitCode {
    let bind: SocketAddr = match flag_value(args, "--bind") {
        Some(raw) => match raw.parse() {
            Ok(addr) => addr,
            Err(_) => {
                eprintln!("orbis daemon: invalid --bind address '{raw}' (expected ip:port)");
                return ExitCode::FAILURE;
            }
        },
        None => "0.0.0.0:47675".parse().unwrap(),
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

fn cmd_ctl(args: &[String]) -> ExitCode {
    let remote_host = flag_value(args, "--host");
    let cert_fp = flag_value(args, "--cert-fp").or_else(|| std::env::var("ORBIS_CERT_FP").ok());
    let no_tls = args.iter().any(|a| a == "--no-tls");
    let mut payload = Vec::new();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--json" | "--no-tls" | "--token-stdin" => i += 1,
            "--host" | "--token" | "--cert-fp" => i += 2,
            other => {
                payload.push(other);
                i += 1;
            }
        }
    }
    let joined = payload.join(" ");
    let cmd = if joined.trim().starts_with('{') {
        match serde_json::from_str::<OrbisCommand>(&joined) {
            Ok(c) => c,
            Err(e) => {
                eprintln!("orbis ctl: invalid JSON command: {e}");
                return ExitCode::FAILURE;
            }
        }
    } else if joined.trim().is_empty() || joined.trim() == "snapshot" {
        OrbisCommand::GetSnapshot
    } else if let Some(c) = parse_slash_command(&joined).or_else(|| parse_slash_command(&format!("/{joined}"))) {
        c
    } else {
        eprintln!("orbis ctl: unrecognized command: {joined}");
        return ExitCode::FAILURE;
    };

    if let Some(host) = remote_host {
        let Some(tok) = resolve_cli_token(args) else {
            eprintln!("orbis ctl --host requires ORBIS_TOKEN env var, --token-stdin, or --token");
            return ExitCode::FAILURE;
        };
        return send_remote_ctl(&host, &tok, !no_tls, cert_fp, &cmd);
    }

    match UdsClient::new(&default_socket_path()).send(&cmd) {
        Ok(resp) => {
            println!("{}", serde_json::to_string_pretty(&orbis_control::response_json(&resp)).unwrap_or_default());
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("orbis ctl: failed to reach daemon at {}: {e}", default_socket_path().display());
            ExitCode::FAILURE
        }
    }
}

fn cmd_mcp(args: &[String]) -> ExitCode {
    let Ok(rt) = TokioRuntimeHost::start() else { return ExitCode::FAILURE };
    let sock = default_socket_path();
    let core = match connect_uds_handle(&rt, &sock) {
        Ok(live) => live,
        // Something is listening but didn't answer: starting a second OrbisCore would fight it over the DB/audio.
        Err(e) if std::os::unix::net::UnixStream::connect(&sock).is_ok() => {
            eprintln!("orbis mcp: a live Orbis is on {} but did not respond: {e}", sock.display());
            return ExitCode::FAILURE;
        }
        Err(_) => {
            let app_dir = OrbisStore::app_support_dir();
            let tracks = OrbisStore::open_default().map(|s| s.load_catalog().0).unwrap_or_default();
            let Ok(c) = OrbisCore::start(&app_dir, tracks) else { return ExitCode::FAILURE };
            c
        }
    };
    let server = OrbisMcpServer::new(core);
    if let Some(addr_str) = flag_value(args, "--http") {
        let addr: SocketAddr = match addr_str.parse() {
            Ok(a) => a,
            Err(_) => {
                eprintln!("orbis mcp: invalid --http address '{addr_str}'");
                return ExitCode::FAILURE;
            }
        };
        rt.block_on(async {
            match serve_http_mcp(server, addr).await {
                Ok((bound, token)) => {
                    println!("Orbis MCP HTTP listening at http://{bound}/mcp (SSE: /mcp/events)");
                    println!("Authorization: Bearer {token}");
                    let _ = tokio::signal::ctrl_c().await;
                }
                Err(e) => eprintln!("orbis mcp: HTTP bind failed: {e}"),
            }
        });
        return ExitCode::SUCCESS;
    }
    match rt.block_on(server.serve_stdio()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("orbis mcp: stdio error: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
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
