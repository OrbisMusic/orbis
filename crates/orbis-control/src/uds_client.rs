use crate::core_bus::{CoreHandle, RpcRequest};
use crate::tokio_bridge::TokioRuntimeHost;
use crate::uds_server::UDS_SUBSCRIBE_LINE;
use anyhow::{Result, bail};
use orbis_types::{CoreEvent, OrbisCommand, OrbisResponse};
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const UDS_CLIENT_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_UDS_REPLY_BYTES: u64 = 4 * 1024 * 1024;

/// Synchronous lightweight client for `orbis ctl --json` communicating over AppSupport `orbis.sock`.
pub struct UdsClient {
    sock_path: PathBuf,
}

impl UdsClient {
    pub fn new(sock_path: &Path) -> Self {
        Self { sock_path: sock_path.to_path_buf() }
    }

    pub fn send(&self, cmd: &OrbisCommand) -> Result<OrbisResponse> {
        let mut stream = UnixStream::connect(&self.sock_path)?;
        let _ = stream.set_read_timeout(Some(UDS_CLIENT_TIMEOUT));
        let _ = stream.set_write_timeout(Some(UDS_CLIENT_TIMEOUT));
        let mut line = serde_json::to_string(cmd)?;
        line.push('\n');
        stream.write_all(line.as_bytes())?;
        stream.flush()?;

        let mut reader = BufReader::new(stream).take(MAX_UDS_REPLY_BYTES + 1);
        let mut reply = String::new();
        reader.read_line(&mut reply)?;
        if reply.len() as u64 > MAX_UDS_REPLY_BYTES {
            bail!("UDS reply exceeded maximum allowed size");
        }
        Ok(serde_json::from_str(&reply)?)
    }
}

/// Connects a `CoreHandle` directly to a live running GUI/daemon over `0600` `orbis.sock`
/// so `orbis mcp` controls the active desktop/headless player instead of spawning a second engine.
pub fn connect_uds_handle(rt: &TokioRuntimeHost, sock_path: &Path) -> Result<CoreHandle> {
    let probe = UdsClient::new(sock_path);
    let _ = probe.send(&OrbisCommand::GetSnapshot)?;

    let (req_tx, req_rx) = async_channel::bounded::<RpcRequest>(256);
    let event_subs: Arc<Mutex<Vec<async_channel::Sender<CoreEvent>>>> = Arc::new(Mutex::new(Vec::new()));
    spawn_event_reader(sock_path, Arc::clone(&event_subs))?;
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

/// Feeds daemon-pushed `CoreEvent`s into `event_subs` over a dedicated `subscribe_events` connection.
/// Ends silently when the daemon goes away (commands then surface `uds_error`).
fn spawn_event_reader(sock_path: &Path, event_subs: Arc<Mutex<Vec<async_channel::Sender<CoreEvent>>>>) -> Result<()> {
    let mut stream = UnixStream::connect(sock_path)?;
    let _ = stream.set_write_timeout(Some(UDS_CLIENT_TIMEOUT));
    stream.write_all(format!("{UDS_SUBSCRIBE_LINE}\n").as_bytes())?;
    std::thread::Builder::new().name("orbis-uds-events".into()).spawn(move || {
        let mut reader = BufReader::new(stream);
        let mut line = String::new();
        loop {
            line.clear();
            match (&mut reader).take(MAX_UDS_REPLY_BYTES).read_line(&mut line) {
                Ok(0) | Err(_) => break,
                Ok(_) => {}
            }
            let Ok(ev) = serde_json::from_str::<CoreEvent>(&line) else { continue };
            let mut subs = event_subs.lock().unwrap_or_else(|e| e.into_inner());
            subs.retain(|s| !s.is_closed());
            for s in subs.iter() {
                let _ = s.try_send(ev.clone());
            }
        }
    })?;
    Ok(())
}

/// Sends one newline-JSON `{cmd, args}` request to the live GUI's `0600` `ui.sock` and
/// returns its `{ok, result}` / `{ok: false, error}` reply.
pub fn ui_sock_request(sock_path: &Path, cmd: &str, args: &serde_json::Value) -> Result<serde_json::Value> {
    let mut stream = UnixStream::connect(sock_path)?;
    stream.set_read_timeout(Some(Duration::from_secs(15)))?;
    let mut line = serde_json::to_string(&serde_json::json!({ "cmd": cmd, "args": args }))?;
    line.push('\n');
    stream.write_all(line.as_bytes())?;
    let mut reply = String::new();
    BufReader::new(stream).read_line(&mut reply)?;
    Ok(serde_json::from_str(&reply)?)
}
