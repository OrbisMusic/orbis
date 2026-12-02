// A command-line tool: printing results to stdout is its job.
#![allow(clippy::print_stdout)]

mod daemon_cmd;
mod remote_cmd;
mod ui_cmds;

use daemon_cmd::cmd_daemon;
use orbis_control::{CoreHandle, OrbisCore, TokioRuntimeHost, UdsClient, connect_uds_handle, default_socket_path, parse_slash_command};
use orbis_db::{OrbisDb, OrbisStore};
use orbis_mcp::{OrbisMcpServer, serve_http_mcp};
use orbis_remote::discover_remote_hosts;
use orbis_types::OrbisCommand;
use remote_cmd::{cmd_connect, flag_value, resolve_cli_token, send_remote_ctl};
use std::net::SocketAddr;
use std::process::ExitCode;
use ui_cmds::{cmd_check, cmd_commands, cmd_do, cmd_shot, cmd_skill, cmd_status};

#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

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

/// Opens the store's one writer, reads the catalog through a read-only store, and starts the core on that writer.
fn start_local_core() -> Option<(CoreHandle, OrbisDb)> {
    let db = OrbisDb::open(&OrbisStore::default_path()).ok()?;
    let tracks = OrbisStore::open_default().map(|s| s.load_catalog().0).unwrap_or_default();
    let core = OrbisCore::start(&OrbisStore::app_support_dir(), db.clone(), tracks).ok()?;
    Some((core, db))
}

fn cmd_discover() -> ExitCode {
    let out: Vec<_> = discover_remote_hosts(1_500).into_iter().map(|h| serde_json::json!({"name": h.fullname, "host": h.host, "port": h.port})).collect();
    println!("{}", serde_json::to_string_pretty(&out).unwrap_or_default());
    ExitCode::SUCCESS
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
            let Some((c, _)) = start_local_core() else { return ExitCode::FAILURE };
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
