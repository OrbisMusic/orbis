use orbis_control::{
    OrbisCore, TokioRuntimeHost, UdsClient, UdsDaemon, connect_uds_handle, default_socket_path,
    parse_slash_command,
};
use orbis_db::{OrbisDb, OrbisStore};
use orbis_mcp::{OrbisMcpServer, serve_http_mcp};
use orbis_remote::{
    PairingManager, RemoteConfig, RemoteCoreClient, RemoteServer, discover_remote_hosts,
    pinned_rustls_client_config,
};
use orbis_types::{OrbisCommand, OrbisResponse};
use std::io::Read;
use std::net::SocketAddr;
use std::process::ExitCode;
use std::sync::Arc;

const MAX_REMOTE_CTL_BYTES: usize = 2 * 1024 * 1024;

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
                   orbis                                                 Launch native 120Hz GPUI desktop app\n  \
                   ORBIS_TOKEN=<T> orbis --connect <host> [--cert-fp FP] Mac-to-Mac native GPUI remote mode\n  \
                   orbis daemon [--bind ADDR] [--no-tls]                 Run headless core + UDS + Remote + mDNS\n  \
                   ORBIS_TOKEN=<T> orbis ctl [--host H --cert-fp FP] <c> Control local or remote Orbis daemon\n  \
                   orbis mcp [--http 127.0.0.1:47674]                    Run MCP server (attaches to live orbis.sock)\n  \
                   orbis discover                                        Discover LAN hosts via Bonjour mDNS\n  \
                   orbis status                                          Print local library & session JSON"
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
                "app": "Orbis Music", "tracks": tracks.len(), "mixes": mixes.len(),
                "theme": s.theme.name(), "dsp_preset": s.dsp.preset_name, "volume": s.volume,
            });
            println!("{}", serde_json::to_string_pretty(&out).unwrap_or_default());
            ExitCode::SUCCESS
        }
        Err(err) => { eprintln!("orbis: failed to open store: {err}"); ExitCode::FAILURE }
    }
}

fn cmd_discover() -> ExitCode {
    let out: Vec<_> = discover_remote_hosts(1_500)
        .into_iter()
        .map(|h| serde_json::json!({"name": h.fullname, "host": h.host, "port": h.port}))
        .collect();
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
        RemoteConfig { bind_addr: bind, instance_name: "Orbis Music".into(), advertise_mdns: !bind.ip().is_loopback(), enable_tls },
    ) {
        Ok(s) => s,
        Err(e) => { eprintln!("orbis daemon: remote error: {e}"); return ExitCode::FAILURE; }
    };
    println!("Orbis Daemon listening on {} (TLS={enable_tls})", server.local_addr);
    if let Some(ref fp) = server.cert_fingerprint_sha256 {
        println!("TLS SHA-256 Fingerprint: {fp}");
    }
    println!("Unix socket (0600): {}", sock.display());
    println!("6-Digit Pairing PIN: {}", auth.current_pin());
    rt.block_on(async { let _ = tokio::signal::ctrl_c().await; });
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
        let Some(tok) = resolve_cli_token(args) else {
            eprintln!("orbis ctl --host requires ORBIS_TOKEN env var, --token-stdin, or --token");
            return ExitCode::FAILURE;
        };
        return send_remote_ctl(&host, &tok, !no_tls, cert_fp, &cmd);
    }

    match UdsClient::new(&default_socket_path()).send(&cmd) {
        Ok(resp) => { println!("{}", serde_json::to_string_pretty(&resp).unwrap_or_default()); ExitCode::SUCCESS }
        Err(e) => { eprintln!("orbis ctl: failed to reach daemon at {}: {e}", default_socket_path().display()); ExitCode::FAILURE }
    }
}

fn send_remote_ctl(host: &str, token: &str, use_tls: bool, cert_fp: Option<String>, cmd: &OrbisCommand) -> ExitCode {
    let lower = host.trim().to_ascii_lowercase();
    if lower.starts_with("http://") && use_tls {
        eprintln!("orbis ctl: refusing cleartext http:// without explicit --no-tls");
        return ExitCode::FAILURE;
    }
    let url = if lower.starts_with("http://") || lower.starts_with("https://") {
        format!("{}/api/ctl", host.trim().trim_end_matches('/'))
    } else {
        format!("{}://{}/api/ctl", if use_tls { "https" } else { "http" }, host.trim())
    };
    let Ok(rt) = TokioRuntimeHost::start() else { return ExitCode::FAILURE };
    let res = rt.block_on(async {
        let mut builder = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(6))
            .redirect(reqwest::redirect::Policy::none());
        if url.to_ascii_lowercase().starts_with("https://") {
            builder = builder.tls_backend_preconfigured(pinned_rustls_client_config(cert_fp));
        }
        let client = builder.build()?;
        let mut resp = client.post(&url).bearer_auth(token).json(cmd).send().await?;
        let status = resp.status();
        let mut raw = Vec::new();
        while let Some(chunk) = resp.chunk().await? {
            if raw.len().saturating_add(chunk.len()) > MAX_REMOTE_CTL_BYTES {
                return Err(anyhow::anyhow!("remote response exceeded 2 MiB safety cap"));
            }
            raw.extend_from_slice(&chunk);
        }
        let body: OrbisResponse = serde_json::from_slice(&raw)?;
        Ok::<_, anyhow::Error>((status, body))
    });
    match res {
        Ok((st, body)) => {
            println!("{}", serde_json::to_string_pretty(&body).unwrap_or_default());
            if st.is_success() { ExitCode::SUCCESS } else { ExitCode::FAILURE }
        }
        Err(e) => { eprintln!("orbis ctl --host failed: {e}"); ExitCode::FAILURE }
    }
}

fn cmd_mcp(args: &[String]) -> ExitCode {
    let Ok(rt) = TokioRuntimeHost::start() else { return ExitCode::FAILURE };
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
        let addr: SocketAddr = match addr_str.parse() {
            Ok(a) => a,
            Err(_) => { eprintln!("orbis mcp: invalid --http address '{addr_str}'"); return ExitCode::FAILURE; }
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
        Err(e) => { eprintln!("orbis mcp: stdio error: {e}"); ExitCode::FAILURE }
    }
}

fn cmd_connect(args: &[String]) -> ExitCode {
    let Some(host) = args.first().cloned() else {
        eprintln!("Usage: ORBIS_TOKEN=<T> orbis --connect <host[:port]> [--cert-fp <sha256>] [--no-tls]");
        return ExitCode::FAILURE;
    };
    let Some(tok) = resolve_cli_token(args) else {
        eprintln!("orbis --connect: provide bearer token via ORBIS_TOKEN, --token-stdin, or --token");
        return ExitCode::FAILURE;
    };
    let cert_fp = flag_value(args, "--cert-fp").or_else(|| std::env::var("ORBIS_CERT_FP").ok());
    let no_tls = args.iter().any(|a| a == "--no-tls");
    let lower = host.trim().to_ascii_lowercase();
    if lower.starts_with("ws://") && !no_tls {
        eprintln!("orbis --connect: refusing cleartext ws:// without explicit --no-tls");
        return ExitCode::FAILURE;
    }
    let ws_url = if lower.starts_with("ws://") || lower.starts_with("wss://") {
        host.trim().to_string()
    } else if no_tls {
        format!("ws://{}/ws", host.trim())
    } else {
        format!("wss://{}/ws", host.trim())
    };
    let Ok(rt) = TokioRuntimeHost::start() else { return ExitCode::FAILURE };
    let handle = match RemoteCoreClient::connect_pinned(&rt, &ws_url, &tok, cert_fp.as_deref()) {
        Ok(h) => h,
        Err(e) => { eprintln!("orbis --connect: connection setup failed: {e}"); return ExitCode::FAILURE; }
    };
    orbis_ui::run_orbis_gui_remote(orbis_ui::RemoteConnectSession { endpoint: ws_url, rt, handle });
    ExitCode::SUCCESS
}

fn resolve_cli_token(args: &[String]) -> Option<String> {
    if args.iter().any(|a| a == "--token-stdin") {
        let mut s = String::new();
        std::io::stdin().take(4096).read_to_string(&mut s).ok()?;
        let t = s.trim().to_string();
        return (!t.is_empty()).then_some(t);
    }
    if let Ok(env_tok) = std::env::var("ORBIS_TOKEN") && !env_tok.trim().is_empty() {
        return Some(env_tok.trim().to_string());
    }
    if let Some(cli_tok) = flag_value(args, "--token") {
        eprintln!("warning: --token exposes credentials in process list; prefer ORBIS_TOKEN or --token-stdin");
        return (!cli_tok.trim().is_empty()).then_some(cli_tok.trim().to_string());
    }
    None
}

fn flag_value(args: &[String], flag: &str) -> Option<String> {
    args.windows(2).find(|w| w[0] == flag).map(|w| w[1].clone())
}
