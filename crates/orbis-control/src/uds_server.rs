use crate::core_bus::CoreHandle;
use crate::tokio_bridge::TokioRuntimeHost;
use anyhow::Result;
use orbis_types::{OrbisCommand, OrbisResponse};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixListener;

pub fn default_socket_path() -> PathBuf {
    dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("app.orbis.music")
        .join("orbis.sock")
}

/// Owner-only (`0600`) Unix Domain Socket JSON-RPC daemon powering `orbis ctl --json` (Shortcuts / Raycast).
pub struct UdsDaemon {
    sock_path: PathBuf,
    task: tokio::task::JoinHandle<()>,
}

impl UdsDaemon {
    pub fn start(rt: &TokioRuntimeHost, core: CoreHandle, sock_path: &Path) -> Result<Self> {
        if let Some(parent) = sock_path.parent() {
            fs::create_dir_all(parent)?;
        }
        let _ = fs::remove_file(sock_path);
        let listener = rt.block_on(async { UnixListener::bind(sock_path) })?;
        // Enforce strict owner-only 0600 permissions per security invariant.
        fs::set_permissions(sock_path, fs::Permissions::from_mode(0o600))?;

        let task = rt.spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                let core_c = core.clone();
                tokio::spawn(async move {
                    let (rd, mut wr) = stream.into_split();
                    let mut lines = BufReader::new(rd).lines();
                    while let Ok(Some(line)) = lines.next_line().await {
                        let resp = match serde_json::from_str::<OrbisCommand>(&line) {
                            Ok(cmd) => core_c.send(cmd).await,
                            Err(err) => OrbisResponse::Error {
                                code: "bad_json".into(),
                                message: err.to_string(),
                            },
                        };
                        if let Ok(mut out) = serde_json::to_string(&resp) {
                            out.push('\n');
                            let _ = wr.write_all(out.as_bytes()).await;
                        }
                    }
                });
            }
        });
        Ok(Self {
            sock_path: sock_path.to_path_buf(),
            task,
        })
    }

    pub fn socket_path(&self) -> &Path {
        &self.sock_path
    }
}

impl Drop for UdsDaemon {
    fn drop(&mut self) {
        self.task.abort();
        let _ = fs::remove_file(&self.sock_path);
    }
}
