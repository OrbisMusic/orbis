use crate::core_bus::CoreHandle;
use crate::tokio_bridge::TokioRuntimeHost;
use anyhow::{Result, bail};
use orbis_types::{OrbisCommand, OrbisResponse};
use std::fs;
use std::os::unix::fs::{FileTypeExt, MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixListener;
use tokio::sync::Semaphore;

const MAX_UDS_LINE_BYTES: u64 = 1_048_576;
const MAX_UDS_CONNS: usize = 32;
const UDS_IO_TIMEOUT: Duration = Duration::from_secs(10);

fn current_euid() -> u32 {
    unsafe extern "C" {
        fn geteuid() -> u32;
    }
    unsafe { geteuid() }
}

pub fn default_socket_path() -> PathBuf {
    dirs::data_dir()
        .unwrap_or_else(|| std::env::temp_dir().join(format!("orbis-uid-{}", current_euid())))
        .join("app.orbis.music")
        .join("orbis.sock")
}

/// JSON for a wire reply (UDS / WS / HTTP / MCP); a serialization failure becomes an `error` reply so a
/// caller is never left waiting on a reply that was silently dropped.
pub fn response_json(resp: &OrbisResponse) -> serde_json::Value {
    serde_json::to_value(resp).unwrap_or_else(|e| {
        serde_json::json!({ "status": "error", "data": { "code": "serialize_failed", "message": e.to_string() } })
    })
}

/// Request line that turns a connection into a one-way `CoreEvent` JSON-lines stream (used by `connect_uds_handle`).
pub(crate) const UDS_SUBSCRIBE_LINE: &str = "subscribe_events";

/// Owner-only (`0600`) Unix Domain Socket JSON-RPC daemon with peer UID verification & bounded reads.
pub struct UdsDaemon {
    sock_path: PathBuf,
    /// `(dev, ino)` of the socket we bound, so Drop never unlinks a newer instance's socket.
    bound_id: (u64, u64),
    task: tokio::task::JoinHandle<()>,
}

impl UdsDaemon {
    pub fn start(rt: &TokioRuntimeHost, core: CoreHandle, sock_path: &Path) -> Result<Self> {
        let Some(parent) = sock_path.parent() else {
            bail!("invalid socket path without parent directory");
        };
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
            let _ = fs::set_permissions(parent, fs::Permissions::from_mode(0o700));
        }
        if let Ok(meta) = fs::symlink_metadata(sock_path) {
            if !meta.file_type().is_socket() {
                bail!("refusing to replace non-socket path {}", sock_path.display());
            }
            if std::os::unix::net::UnixStream::connect(sock_path).is_ok() {
                bail!("another Orbis instance is already running on {}", sock_path.display());
            }
            let _ = fs::remove_file(sock_path);
        }

        // Bind to a temporary name inside the 0700 directory, chmod 0600, then atomically rename.
        let tmp_name = format!(".orbis-bind-{}.sock", std::process::id());
        let tmp_path = parent.join(tmp_name);
        let _ = fs::remove_file(&tmp_path);
        let listener = rt.block_on(async { UnixListener::bind(&tmp_path) })?;
        fs::set_permissions(&tmp_path, fs::Permissions::from_mode(0o600))?;
        if let Err(err) = fs::rename(&tmp_path, sock_path) {
            let _ = fs::remove_file(&tmp_path);
            return Err(err.into());
        }
        let meta = fs::symlink_metadata(sock_path)?;
        let bound_id = (meta.dev(), meta.ino());

        let owner_uid = current_euid();
        let conn_sem = Arc::new(Semaphore::new(MAX_UDS_CONNS));
        let task = rt.spawn(async move {
            loop {
                match listener.accept().await {
                    Ok((stream, _)) => {
                        let Ok(cred) = stream.peer_cred() else { continue };
                        if cred.uid() != owner_uid {
                            continue;
                        }
                        let Ok(permit) = Arc::clone(&conn_sem).try_acquire_owned() else {
                            continue;
                        };
                        let core_c = core.clone();
                        tokio::spawn(async move {
                            let _permit = permit;
                            let (rd, mut wr) = stream.into_split();
                            let mut reader = BufReader::new(rd);
                            let mut buf = Vec::new();
                            loop {
                                buf.clear();
                                let read_res = tokio::time::timeout(
                                    UDS_IO_TIMEOUT,
                                    (&mut reader).take(MAX_UDS_LINE_BYTES + 1).read_until(b'\n', &mut buf),
                                )
                                .await;
                                let Ok(Ok(n)) = read_res else { break };
                                if n == 0 || buf.len() as u64 > MAX_UDS_LINE_BYTES {
                                    break;
                                }
                                let Ok(line) = std::str::from_utf8(&buf) else { break };
                                if line.trim() == UDS_SUBSCRIBE_LINE {
                                    let events = core_c.subscribe_events();
                                    while let Ok(ev) = events.recv().await {
                                        let Ok(mut out) = serde_json::to_string(&ev) else { continue };
                                        out.push('\n');
                                        if tokio::time::timeout(UDS_IO_TIMEOUT, wr.write_all(out.as_bytes()))
                                            .await
                                            .map_or(true, |r| r.is_err())
                                        {
                                            break;
                                        }
                                    }
                                    break;
                                }
                                let resp = match serde_json::from_str::<OrbisCommand>(line.trim()) {
                                    Ok(cmd) => core_c.send(cmd).await,
                                    Err(err) => OrbisResponse::Error {
                                        code: "bad_json".into(),
                                        message: err.to_string(),
                                    },
                                };
                                let mut out = response_json(&resp).to_string();
                                out.push('\n');
                                if tokio::time::timeout(UDS_IO_TIMEOUT, wr.write_all(out.as_bytes()))
                                    .await
                                    .map_or(true, |r| r.is_err())
                                {
                                    break;
                                }
                            }
                        });
                    }
                    Err(_) => {
                        tokio::time::sleep(Duration::from_millis(50)).await;
                    }
                }
            }
        });
        Ok(Self { sock_path: sock_path.to_path_buf(), bound_id, task })
    }
}

impl Drop for UdsDaemon {
    fn drop(&mut self) {
        self.task.abort();
        if fs::symlink_metadata(&self.sock_path)
            .is_ok_and(|m| m.file_type().is_socket() && (m.dev(), m.ino()) == self.bound_id)
        {
            let _ = fs::remove_file(&self.sock_path);
        }
    }
}
