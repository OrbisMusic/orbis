use orbis_control::{
    OrbisCore, TokioRuntimeHost, UdsClient, UdsDaemon, connect_uds_handle, default_socket_path,
    parse_slash_command,
};
use orbis_db::{OrbisDb, OrbisStore};
use orbis_mcp::{OrbisMcpServer, serve_http_mcp};
use orbis_remote::{PairingManager, RemoteConfig, RemoteCoreClient, RemoteServer, discover_remote_hosts};
use orbis_types::{OrbisCommand, OrbisResponse};
use std::net::SocketAddr;
use std::process::ExitCode;
use std::sync::Arc;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("status") | Some("--status") => cmd_status(),
        Some("discover") => cmd_discover(),
        Some("daemon") => cmd_daemon(&args[1..]),
        Some("ctl") => cmd_ctl(&args[1..]),
        Some("mcp") => cmd_mcp(&args[1..]),
        Some("--connect") => cmd_connect(&args[1..]),
        Some("--help") | Some("-h") => {
            println!(
                "Orbis Music CLI\n\
                 Usage:\n  \
                   orbis                                      Launch native 120Hz GPUI desktop app\n  \
                   orbis --connect <host> --token <T>         Mac-to-Mac native GPUI remote mode\n  \
                   orbis daemon [--bind ADDR] [--no-tls]      Run headless core + UDS + Remote + mDNS\n  \
                   orbis ctl [--host H --token T] [--json] <cmd> Control local or remote Orbis daemon\n  \
                   orbis mcp [--http 127.0.0.1:47674]         Run MCP server (attaches to live orbis.sock)\n  \
                   orbis discover                             Discover LAN hosts via Bonjour mDNS\n  \
                   orbis status                               Print local library & session JSON"
            );
            ExitCode::SUCCESS
        }
        _ => {
            orbis_ui::run_orbis_gui();
            ExitCode::SUCCESS
        }
    }
}

fn cmd_status() -> ExitCode {
    match OrbisStore::open_default() {
        Ok(store) => {
            let (tracks, mixes) = store.load_catalog();
            let ids: Vec<String> = tracks.iter().map(|t| t.id.clone()).collect();
            let s = store.load_session(&ids);
            let out = serde_json::json!({
                "app": "Orbis Music",
                "tracks": tracks.len(),
                "mixes": mixes.len(),
                "theme": s.theme.name(),
                "dsp_preset": s.dsp.preset_name,
                "volume": s.volume,
            });
            println!("{}", serde_json::to_string_pretty(&out).unwrap_or_default());
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("orbis: failed to open store: {err}");
            ExitCode::FAILURE
        }
    }
}

fn cmd_discover() -> ExitCode {
    let hosts = discover_remote_hosts(1_500);
    let out: Vec<_> = hosts
        .into_iter()
        .map(|h| serde_json::json!({"name": h.fullname, "host": h.host, "port": h.port}))
        .collect();
    println!("{}", serde_json::to_string_pretty(&out).unwrap_or_default());
    ExitCode::SUCCESS
}

fn cmd_daemon(args: &[String]) -> ExitCode {
    let bind: SocketAddr = flag_value(args, "--bind")
        .and_then(|s| s.parse().ok())
        .unwrap_or_else(|| "0.0.0.0:47675".parse().unwrap());
    let enable_tls = !args.iter().any(|a| a == "--no-tls");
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
        Err(e) => { eprintln!("orbis daemon: UDS error: {e}"); return ExitCode::FAILURE; }
    };
    let db = OrbisDb::open(&app_dir.join("orbis.sqlite")).ok();
    let auth = Arc::new(PairingManager::new(db));
    let server = match RemoteServer::start(
        &rt, core, Arc::clone(&auth),
        RemoteConfig { bind_addr: bind, instance_name: "Orbis Music".into(), advertise_mdns: true, enable_tls },
    ) {
        Ok(s) => s,
        Err(e) => { eprintln!("orbis daemon: remote error: {e}"); return ExitCode::FAILURE; }
    };
    println!("Orbis Daemon listening on {} (TLS={enable_tls})", server.local_addr);
    println!("Unix socket (0600): {}", sock.display());
    println!("6-Digit Pairing PIN: {}", auth.current_pin());
    rt.block_on(async { let _ = tokio::signal::ctrl_c().await; });
    ExitCode::SUCCESS
}

fn cmd_ctl(args: &[String]) -> ExitCode {
    let remote_host = flag_value(args, "--host");
    let remote_token = flag_value(args, "--token");
    let no_tls = args.iter().any(|a| a == "--no-tls");
    let mut payload = Vec::new();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--json" | "--no-tls" => i += 1,
            "--host" | "--token" => i += 2,
            other => { payload.push(other); i += 1; }
        }
    }
    let joined = payload.join(" ");
    let cmd = if joined.trim().starts_with('{') {
        match serde_json::from_str::<OrbisCommand>(&joined) {
            Ok(c) => c,
            Err(e) => { eprintln!("orbis ctl: invalid JSON command: {e}"); return ExitCode::FAILURE; }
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
        let Some(tok) = remote_token else {
            eprintln!("orbis ctl --host requires --token <bearer>");
            return ExitCode::FAILURE;
        };
        return send_remote_ctl(&host, &tok, !no_tls, &cmd);
    }

    match UdsClient::new(&default_socket_path()).send(&cmd) {
        Ok(resp) => {
            println!("{}", serde_json::to_string_pretty(&resp).unwrap_or_default());
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("orbis ctl: failed to reach daemon at {}: {e}", default_socket_path().display());
            ExitCode::FAILURE
        }
    }
}

fn send_remote_ctl(host: &str, token: &str, use_tls: bool, cmd: &OrbisCommand) -> ExitCode {
    let url = if host.starts_with("http://") || host.starts_with("https://") {
        format!("{}/api/ctl", host.trim_end_matches('/'))
    } else {
        format!("{}://{host}/api/ctl", if use_tls { "https" } else { "http" })
    };
    let Ok(rt) = TokioRuntimeHost::start() else { return ExitCode::FAILURE };
    let res = rt.block_on(async {
        let client = reqwest::Client::builder()
            .danger_accept_invalid_certs(use_tls)
            .timeout(std::time::Duration::from_secs(6))
            .build()?;
        let resp = client.post(&url).bearer_auth(token).json(cmd).send().await?;
        let status = resp.status();
        let body: OrbisResponse = resp.json().await?;
        Ok::<_, reqwest::Error>((status, body))
    });
    match res {
        Ok((st, body)) => {
            println!("{}", serde_json::to_string_pretty(&body).unwrap_or_default());
            if st.is_success() { ExitCode::SUCCESS } else { ExitCode::FAILURE }
        }
        Err(e) => {
            eprintln!("orbis ctl --host failed: {e}");
            ExitCode::FAILURE
        }
    }
}

fn cmd_mcp(args: &[String]) -> ExitCode {
    let Ok(rt) = TokioRuntimeHost::start() else { return ExitCode::FAILURE };
    // Prefer attaching to live GUI/daemon over 0600 orbis.sock; fall back to standalone OrbisCore.
    let core = match connect_uds_handle(&rt, &default_socket_path()) {
        Ok(live) => live,
        Err(_) => {
            let app_dir = OrbisStore::app_support_dir();
            let tracks = OrbisStore::open_default().map(|s| s.load_catalog().0).unwrap_or_default();
            let Ok(c) = OrbisCore::start(&app_dir, tracks) else { return ExitCode::FAILURE };
            c
        }
    };
    let server = OrbisMcpServer::new(core);
    if let Some(addr_str) = flag_value(args, "--http") {
        let addr: SocketAddr = addr_str.parse().unwrap_or_else(|_| "127.0.0.1:47674".parse().unwrap());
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
        Err(e) => { eprintln!("orbis mcp: stdio error: {e}"); ExitCode::FAILURE }
    }
}

fn cmd_connect(args: &[String]) -> ExitCode {
    let Some(host) = args.first().cloned() else {
        eprintln!("Usage: orbis --connect <host[:port]> --token <bearer> [--no-tls]");
        return ExitCode::FAILURE;
    };
    let Some(tok) = flag_value(args, "--token") else {
        eprintln!("orbis --connect: missing required --token <bearer>");
        return ExitCode::FAILURE;
    };
    let no_tls = args.iter().any(|a| a == "--no-tls");
    let ws_url = if host.starts_with("ws://") || host.starts_with("wss://") {
        host.clone()
    } else if no_tls {
        format!("ws://{host}/ws")
    } else {
        format!("wss://{host}/ws")
    };
    let Ok(rt) = TokioRuntimeHost::start() else { return ExitCode::FAILURE };
    let handle = match RemoteCoreClient::connect(&rt, &ws_url, &tok) {
        Ok(h) => h,
        Err(e) => { eprintln!("orbis --connect: connection setup failed: {e}"); return ExitCode::FAILURE; }
    };
    orbis_ui::run_orbis_gui_remote(orbis_ui::RemoteConnectSession { endpoint: ws_url, rt, handle });
    ExitCode::SUCCESS
}

fn flag_value(args: &[String], flag: &str) -> Option<String> {
    args.windows(2).find(|w| w[0] == flag).map(|w| w[1].clone())
}
