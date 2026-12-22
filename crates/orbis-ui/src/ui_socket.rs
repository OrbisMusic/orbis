//! Owner-only (`0600`) `~/.orbis/run/ui.sock`: newline-JSON `{cmd, args}` requests are
//! read on plain background threads and bridged over `async-channel` to the GPUI main thread.

#[path = "window_shot.rs"]
pub mod window_shot;

use crate::remote_bridge::{SOCKET_RETRY, SOCKET_TRIES};
use crate::state::OrbisApp;
use async_channel::{Receiver, Sender};
use gpui::Context;
use serde_json::{Value, json};
use std::fs;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// `(cmd, args, reply)` handed to whoever owns the receiver (the GPUI window, or a test stub).
pub type UiRequest = (String, Value, Sender<Value>);

const MAX_LINE: u64 = 1 << 20;

pub struct UiSocketServer {
    path: PathBuf,
    stop: Arc<AtomicBool>,
}

impl UiSocketServer {
    /// Binds `path` (`0600`), replacing a stale socket but never stealing a live one.
    pub fn start(path: &Path) -> io::Result<(Self, Receiver<UiRequest>)> {
        if UnixStream::connect(path).is_ok() {
            return Err(io::Error::new(io::ErrorKind::AddrInUse, format!("another Orbis window already serves {}", path.display())));
        }
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        // Bind under a temporary name, chmod, then rename: the socket never exists at `path` with a looser mode.
        let tmp = path.with_extension(format!("bind-{}", std::process::id()));
        let _ = fs::remove_file(&tmp);
        let listener = UnixListener::bind(&tmp)?;
        let moved = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600)).and_then(|()| fs::rename(&tmp, path));
        if let Err(e) = moved {
            let _ = fs::remove_file(&tmp);
            return Err(e);
        }
        let (tx, rx) = async_channel::unbounded();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_c = Arc::clone(&stop);
        std::thread::Builder::new().name("orbis-ui-sock".into()).spawn(move || {
            for stream in listener.incoming() {
                if stop_c.load(Ordering::Relaxed) {
                    break;
                }
                if let Ok(stream) = stream {
                    let tx = tx.clone();
                    std::thread::spawn(move || serve_conn(stream, &tx));
                }
            }
        })?;
        let path = path.to_path_buf();
        Ok((Self { path, stop }, rx))
    }

    pub fn socket_path(&self) -> &Path {
        &self.path
    }
}

impl Drop for UiSocketServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        let _ = UnixStream::connect(&self.path); // unblocks `accept`
        let _ = fs::remove_file(&self.path);
    }
}

fn serve_conn(stream: UnixStream, tx: &Sender<UiRequest>) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(60)));
    let Ok(mut wr) = stream.try_clone() else {
        return;
    };
    let mut rd = BufReader::new(stream);
    loop {
        let mut line = String::new();
        match (&mut rd).take(MAX_LINE).read_line(&mut line) {
            Ok(0) | Err(_) => return,
            Ok(_) => {}
        }
        let too_long = !line.ends_with('\n') && line.len() as u64 >= MAX_LINE;
        let reply = if too_long { json!({ "ok": false, "error": "request exceeds 1 MiB" }) } else { handle_line(&line, tx) };
        let mut out = reply.to_string();
        out.push('\n');
        if wr.write_all(out.as_bytes()).is_err() || too_long {
            return;
        }
    }
}

fn handle_line(line: &str, tx: &Sender<UiRequest>) -> Value {
    let (cmd, args) = match parse_request(line) {
        Ok(req) => req,
        Err(error) => return json!({ "ok": false, "error": error }),
    };
    let (reply_tx, reply_rx) = async_channel::bounded(1);
    if tx.send_blocking((cmd, args, reply_tx)).is_err() {
        return json!({ "ok": false, "error": "Orbis window is shutting down" });
    }
    reply_rx.recv_blocking().unwrap_or_else(|_| json!({ "ok": false, "error": "no reply from Orbis window" }))
}

/// Trust-boundary validation: `cmd` is a dotted identifier, `args` an object (or absent).
pub fn parse_request(line: &str) -> Result<(String, Value), String> {
    let v: Value = serde_json::from_str(line.trim()).map_err(|e| format!("bad json: {e}"))?;
    let cmd = v.get("cmd").and_then(Value::as_str).ok_or("missing string field 'cmd'")?;
    let valid = !cmd.is_empty() && cmd.len() <= 64 && cmd.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'_');
    if !valid {
        return Err(format!("invalid command name {cmd:?}"));
    }
    let args = match v.get("args") {
        None | Some(Value::Null) => json!({}),
        Some(a @ Value::Object(_)) => a.clone(),
        Some(_) => return Err("'args' must be a JSON object".into()),
    };
    Ok((cmd.to_string(), args))
}

impl OrbisApp {
    /// Binds `ui.sock` and serves it from the GPUI thread; `None` when headless or already taken.
    pub(crate) fn start_ui_socket(&mut self, cx: &mut Context<'_, Self>) {
        self.try_ui_socket(SOCKET_TRIES, cx);
    }

    fn try_ui_socket(&mut self, tries: u32, cx: &mut Context<'_, Self>) {
        let Some(path) = self.shell.home.as_ref().map(|h| h.paths().ui_sock.clone()) else {
            return;
        };
        let (server, rx) = match UiSocketServer::start(&path) {
            Ok(pair) => pair,
            Err(e) if e.kind() == io::ErrorKind::AddrInUse && tries > 1 => {
                cx.spawn(async move |this, cx| {
                    gpui::Timer::after(SOCKET_RETRY).await;
                    let _ = this.update(cx, |app, cx| app.try_ui_socket(tries - 1, cx));
                })
                .detach();
                return;
            }
            Err(e) => {
                eprintln!("orbis: ui.sock disabled: {e}");
                return;
            }
        };
        self.ui_socket = Some(server);
        cx.spawn(async move |this, cx| {
            while let Ok((cmd, args, reply)) = rx.recv().await {
                if cmd == "shot" {
                    let captured = this.update(cx, |app, _| {
                        let res = window_shot::capture_raw_args(&args);
                        let _ = app.wake_tx.try_send(());
                        res
                    });
                    let out = match captured {
                        Ok(Ok((path, w, h, rgba))) => cx.background_executor().spawn(async move { window_shot::save_captured_png(&path, w, h, rgba) }).await,
                        Ok(Err(error)) => json!({ "ok": false, "error": error }),
                        Err(_) => json!({ "ok": false, "error": "window closed" }),
                    };
                    let _ = reply.send(out).await;
                    continue;
                }
                let out =
                    this.update(cx, |app, cx| app.handle_sock_command(&cmd, args, cx)).unwrap_or_else(|_| json!({ "ok": false, "error": "window closed" }));
                let _ = reply.send(out).await;
            }
        })
        .detach();
    }

    fn handle_sock_command(&mut self, cmd: &str, args: Value, cx: &mut Context<'_, Self>) -> Value {
        let out = match cmd {
            "status" => json!({ "ok": true, "result": self.live_status() }),
            _ => self.execute_ui_command(cmd, args, cx),
        };
        let _ = self.wake_tx.try_send(());
        out
    }

    fn live_status(&self) -> Value {
        let sh = &self.shell;
        let mods: Vec<Value> = sh.mounts.iter().map(|m| json!({ "mod": m.mod_name, "mount": m.mount_key, "error": sh.mount_error(&m.mount_key) })).collect();
        json!({
            "theme": sh.workspace.theme.id,
            "layout": sh.workspace.layout.id,
            "zoom": sh.zoom,
            "enabled_mods": sh.workspace.enabled_mods,
            "mounts": mods,
            "overlays": sh.overlays.iter().map(|(id, _, _)| id).collect::<Vec<_>>(),
            "home": sh.home.as_ref().map(|h| h.paths().root.clone()),
            "ui_sock": self.ui_socket.as_ref().map(|s| s.socket_path().to_path_buf()),
        })
    }
}
