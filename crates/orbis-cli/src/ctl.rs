use crate::flag_value;
use orbis_control::{TokioRuntimeHost, UdsClient, default_socket_path, parse_slash_command};
use orbis_types::{OrbisCommand, OrbisResponse};
use std::process::ExitCode;

pub(crate) fn cmd_ctl(args: &[String]) -> ExitCode {
    let remote_host = flag_value(args, "--host");
    let remote_token = flag_value(args, "--token");
    let no_tls = args.iter().any(|a| a == "--no-tls");
    let mut payload = Vec::new();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--json" | "--no-tls" => i += 1,
            "--host" | "--token" => i += 2,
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
    } else if let Some(c) =
        parse_slash_command(&joined).or_else(|| parse_slash_command(&format!("/{joined}")))
    {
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
            println!(
                "{}",
                serde_json::to_string_pretty(&resp).unwrap_or_default()
            );
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!(
                "orbis ctl: failed to reach daemon at {}: {e}",
                default_socket_path().display()
            );
            ExitCode::FAILURE
        }
    }
}

fn send_remote_ctl(host: &str, token: &str, use_tls: bool, cmd: &OrbisCommand) -> ExitCode {
    let url = if host.starts_with("http://") || host.starts_with("https://") {
        format!("{}/api/ctl", host.trim_end_matches('/'))
    } else {
        format!(
            "{}://{host}/api/ctl",
            if use_tls { "https" } else { "http" }
        )
    };
    let Ok(rt) = TokioRuntimeHost::start() else {
        return ExitCode::FAILURE;
    };
    let res = rt.block_on(async {
        let client = reqwest::Client::builder()
            .danger_accept_invalid_certs(use_tls)
            .timeout(std::time::Duration::from_secs(6))
            .build()?;
        let resp = client
            .post(&url)
            .bearer_auth(token)
            .json(cmd)
            .send()
            .await?;
        let status = resp.status();
        let body: OrbisResponse = resp.json().await?;
        Ok::<_, reqwest::Error>((status, body))
    });
    match res {
        Ok((st, body)) => {
            println!(
                "{}",
                serde_json::to_string_pretty(&body).unwrap_or_default()
            );
            if st.is_success() {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }
        Err(e) => {
            eprintln!("orbis ctl --host failed: {e}");
            ExitCode::FAILURE
        }
    }
}
