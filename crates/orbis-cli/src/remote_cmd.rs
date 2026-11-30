use orbis_control::TokioRuntimeHost;
use orbis_remote::{RemoteCoreClient, pinned_rustls_client_config};
use orbis_types::{OrbisCommand, OrbisResponse};
use std::io::Read;
use std::process::ExitCode;

const MAX_REMOTE_CTL_BYTES: usize = 2 * 1024 * 1024;

pub(crate) fn send_remote_ctl(
    host: &str,
    token: &str,
    use_tls: bool,
    cert_fp: Option<String>,
    cmd: &OrbisCommand,
) -> ExitCode {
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
            println!("{}", serde_json::to_string_pretty(&orbis_control::response_json(&body)).unwrap_or_default());
            if st.is_success() { ExitCode::SUCCESS } else { ExitCode::FAILURE }
        }
        Err(e) => {
            eprintln!("orbis ctl --host failed: {e}");
            ExitCode::FAILURE
        }
    }
}

pub(crate) fn cmd_connect(args: &[String]) -> ExitCode {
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
        Err(e) => {
            eprintln!("orbis --connect: connection setup failed: {e}");
            return ExitCode::FAILURE;
        }
    };
    orbis_ui::run_orbis_gui_remote(orbis_ui::RemoteConnectSession { endpoint: ws_url, rt, handle });
    ExitCode::SUCCESS
}

pub(crate) fn resolve_cli_token(args: &[String]) -> Option<String> {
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

pub(crate) fn flag_value(args: &[String], flag: &str) -> Option<String> {
    args.windows(2).find(|w| w[0] == flag).map(|w| w[1].clone())
}
