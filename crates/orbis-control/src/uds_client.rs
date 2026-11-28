use crate::core_bus::{CoreHandle, RpcRequest};
use crate::tokio_bridge::TokioRuntimeHost;
use anyhow::Result;
use orbis_types::{CoreEvent, OrbisCommand, OrbisResponse};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// Synchronous lightweight client for `orbis ctl --json` communicating over AppSupport `orbis.sock`.
pub struct UdsClient {
    sock_path: PathBuf,
}

impl UdsClient {
    pub fn new(sock_path: &Path) -> Self {
        Self {
            sock_path: sock_path.to_path_buf(),
        }
    }

    pub fn send(&self, cmd: &OrbisCommand) -> Result<OrbisResponse> {
        let mut stream = UnixStream::connect(&self.sock_path)?;
        let mut line = serde_json::to_string(cmd)?;
        line.push('\n');
        stream.write_all(line.as_bytes())?;
        stream.flush()?;

        let mut reader = BufReader::new(stream);
        let mut reply = String::new();
        reader.read_line(&mut reply)?;
        Ok(serde_json::from_str(&reply)?)
    }
}

/// Connects a `CoreHandle` directly to a live running GUI/daemon over `0600` `orbis.sock`
/// so `orbis mcp` controls the active desktop/headless player instead of spawning a second engine.
pub fn connect_uds_handle(rt: &TokioRuntimeHost, sock_path: &Path) -> Result<CoreHandle> {
    // Verify the daemon socket is reachable before returning a handle.
    let probe = UdsClient::new(sock_path);
    let _ = probe.send(&OrbisCommand::GetSnapshot)?;

    let (req_tx, req_rx) = async_channel::unbounded::<RpcRequest>();
    let event_subs: Arc<Mutex<Vec<async_channel::Sender<CoreEvent>>>> =
        Arc::new(Mutex::new(Vec::new()));
    let path = sock_path.to_path_buf();
    rt.spawn(async move {
        while let Ok((cmd, reply_tx)) = req_rx.recv().await {
            let p = path.clone();
            let resp = tokio::task::spawn_blocking(move || UdsClient::new(&p).send(&cmd))
                .await
                .ok()
                .and_then(Result::ok)
                .unwrap_or_else(|| OrbisResponse::Error {
                    code: "uds_error".into(),
                    message: "failed to reach live Orbis daemon over orbis.sock".into(),
                });
            let _ = reply_tx.send(resp).await;
        }
    });
    Ok(CoreHandle::from_channel(req_tx, event_subs))
}

/// Sends one newline-JSON `{cmd, args}` request to the live GUI's `0600` `ui.sock` and
/// returns its `{ok, result}` / `{ok: false, error}` reply.
pub fn ui_sock_request(
    sock_path: &Path,
    cmd: &str,
    args: &serde_json::Value,
) -> Result<serde_json::Value> {
    let mut stream = UnixStream::connect(sock_path)?;
    stream.set_read_timeout(Some(std::time::Duration::from_secs(15)))?;
    let mut line = serde_json::to_string(&serde_json::json!({ "cmd": cmd, "args": args }))?;
    line.push('\n');
    stream.write_all(line.as_bytes())?;
    let mut reply = String::new();
    BufReader::new(stream).read_line(&mut reply)?;
    Ok(serde_json::from_str(&reply)?)
}
