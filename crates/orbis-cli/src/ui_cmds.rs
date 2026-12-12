//! `orbis do | check | status | commands | shot | --skill`: the live-GUI (`ui.sock`) control plane.

use orbis_control::{UdsClient, default_socket_path, ui_sock_request};
use orbis_db::OrbisStore;
use orbis_deck::{COMMAND_CATALOG, HomePaths, OrbisHome, render_agents_md, resolve_home_dir};
use orbis_types::OrbisCommand;
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

fn ui_sock() -> PathBuf {
    HomePaths::from_root(resolve_home_dir()).ui_sock
}

fn print_json(v: &Value) {
    println!("{}", serde_json::to_string_pretty(v).unwrap_or_default());
}

fn exit_for(reply: &Value) -> ExitCode {
    print_json(reply);
    if reply["ok"] == true { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}

/// Catalog name -> `OrbisCommand` tag for core commands that `orbis.sock` can run headless.
fn core_tag(cmd: &str) -> Option<&'static str> {
    Some(match cmd {
        "playback.play" => "play",
        "playback.pause" => "pause",
        "playback.toggle" => "toggle_play",
        "playback.next" => "next",
        "playback.prev" => "prev",
        "playback.seek" => "seek",
        "playback.volume" => "set_volume",
        "playback.mute" => "set_mute",
        "queue.play_track" => "play_track",
        "queue.enqueue" => "enqueue_track",
        "queue.orbit_radio" => "start_orbit_radio",
        "dsp.apply_profile" => "apply_gear_profile",
        _ => return None,
    })
}

/// Maps a validated catalog call onto the headless core protocol.
pub fn core_command(cmd: &str, args: &Value) -> Result<OrbisCommand, String> {
    let tag = core_tag(cmd).ok_or(format!("{cmd} needs a running Orbis window"))?;
    let mut obj = args.as_object().cloned().unwrap_or_default();
    obj.insert("cmd".into(), json!(tag));
    serde_json::from_value(Value::Object(obj)).map_err(|e| format!("{cmd}: {e}"))
}

pub(crate) fn cmd_do(args: &[String]) -> ExitCode {
    let Some(cmd) = args.first() else {
        eprintln!("Usage: orbis do <command> [json-args]   (see `orbis commands`)");
        return ExitCode::FAILURE;
    };
    let raw = args[1..].join(" ");
    let call_args: Value = if raw.trim().is_empty() {
        json!({})
    } else {
        match serde_json::from_str(&raw) {
            Ok(v @ Value::Object(_)) => v,
            _ => {
                eprintln!("orbis do: args must be a JSON object, got {raw:?}");
                return ExitCode::FAILURE;
            }
        }
    };
    if let Err(e) = orbis_deck::validate_command_call(cmd, &call_args) {
        eprintln!("orbis do: {e}");
        return ExitCode::FAILURE;
    }
    match ui_sock_request(&ui_sock(), cmd, &call_args) {
        Ok(reply) => exit_for(&reply),
        // The GUI may already have run it (slow reply): sending it again to the daemon would toggle twice.
        Err(e) if !gui_not_running(&e) => {
            eprintln!("orbis do: Orbis window did not answer ({e}); not retrying");
            ExitCode::FAILURE
        }
        Err(_) => match core_command(cmd, &call_args) {
            Ok(core) => match UdsClient::new(&default_socket_path()).send(&core) {
                Ok(resp) => exit_for(&json!({ "ok": true, "result": resp, "via": "orbis.sock" })),
                Err(e) => {
                    eprintln!("orbis do: no Orbis window or daemon is running ({e})");
                    ExitCode::FAILURE
                }
            },
            Err(e) => {
                eprintln!("orbis do: no Orbis window is running; {e}");
                ExitCode::FAILURE
            }
        },
    }
}

/// True only when no GUI is listening on `ui.sock`, so the command certainly never reached it.
fn gui_not_running(e: &orbis_control::Error) -> bool {
    matches!(e, orbis_control::Error::Io(e) if matches!(e.kind(), std::io::ErrorKind::NotFound | std::io::ErrorKind::ConnectionRefused))
}

pub(crate) fn cmd_check(args: &[String]) -> ExitCode {
    let Some(target) = args.first() else {
        eprintln!("Usage: orbis check <mod-dir | theme.json | layout.json>");
        return ExitCode::FAILURE;
    };
    let home = match OrbisHome::open(resolve_home_dir()) {
        Ok(h) => h,
        Err(e) => {
            eprintln!("orbis check: {e:#}");
            return ExitCode::FAILURE;
        }
    };
    let report = orbis_shell::check_path(&home, Path::new(target));
    print_json(&serde_json::to_value(&report).unwrap_or_default());
    for e in &report.errors {
        eprintln!("error: {e}");
    }
    if report.ok { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}

fn core_status() -> Value {
    match OrbisStore::open_default() {
        Ok(store) => {
            let (seed, mixes) = store.load_seed();
            let ids: Vec<String> = seed.iter().map(|t| t.id.clone()).collect();
            let s = store.load_session(&ids).unwrap_or_else(|_| orbis_types::PersistedSession::default_for(&ids));
            json!({
                "version": orbis_types::APP_VERSION,
                "tracks": store.library_facets().map_or(0, |f| f.total),
                "mixes": mixes.len(),
                "theme": s.theme.name(),
                "dsp_preset": s.dsp.preset_name,
                "volume": s.volume,
            })
        }
        Err(e) => json!({ "error": format!("failed to open store: {e}") }),
    }
}

/// `*.error` diagnostics under the config home (works with or without a GUI).
fn error_files(root: &Path) -> Value {
    let mut out = serde_json::Map::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for e in fs::read_dir(&dir).into_iter().flatten().flatten() {
            let p = e.path();
            // DirEntry::file_type doesn't follow symlinks, so a link loop can't make this walk forever.
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                stack.push(p);
            } else if p.extension().is_some_and(|x| x == "error") {
                let rel = p.strip_prefix(root).unwrap_or(&p).display().to_string();
                out.insert(rel, json!(fs::read_to_string(&p).unwrap_or_default()));
            }
        }
    }
    Value::Object(out)
}

pub(crate) fn cmd_status() -> ExitCode {
    let paths = HomePaths::from_root(resolve_home_dir());
    let ui = match ui_sock_request(&paths.ui_sock, "status", &json!({})) {
        Ok(reply) if reply["ok"] == true => reply["result"].clone(),
        Ok(reply) => json!({ "error": reply["error"] }),
        Err(_) => Value::Null,
    };
    let mut core = core_status();
    if let Some(obj) = core.as_object_mut() {
        obj.insert("app".into(), json!("Orbis Music"));
        obj.insert("gui_running".into(), json!(!ui.is_null()));
        obj.insert("ui".into(), ui);
        obj.insert("errors".into(), error_files(&paths.root));
    }
    print_json(&core);
    ExitCode::SUCCESS
}

pub(crate) fn cmd_commands() -> ExitCode {
    for c in COMMAND_CATALOG {
        println!("{:<22} {:<9} {}  args: {}", c.name, c.group, c.description, c.args_schema);
    }
    ExitCode::SUCCESS
}

pub(crate) fn cmd_shot(args: &[String]) -> ExitCode {
    let name = args.first().cloned().unwrap_or_else(|| {
        let ts = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        format!("orbis-shot-{ts}.png")
    });
    let path = std::env::current_dir().unwrap_or_default().join(name);
    match ui_sock_request(&ui_sock(), "shot", &json!({ "path": path })) {
        Ok(reply) => exit_for(&reply),
        Err(e) => {
            eprintln!("orbis shot: no Orbis window is running ({e})");
            ExitCode::FAILURE
        }
    }
}

pub(crate) fn cmd_skill() -> ExitCode {
    print!("{}", render_agents_md());
    ExitCode::SUCCESS
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn retries_on_daemon_only_when_gui_was_never_reached() {
        let dir = std::env::temp_dir().join(format!("orbis-uisock-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let sock = dir.join("ui.sock");
        assert!(gui_not_running(&ui_sock_request(&sock, "status", &json!({})).unwrap_err()));
        // GUI accepts the command but hangs up without a reply: it may have run, so no retry.
        let listener = std::os::unix::net::UnixListener::bind(&sock).unwrap();
        let t = std::thread::spawn(move || drop(listener.accept()));
        assert!(!gui_not_running(&ui_sock_request(&sock, "toggle", &json!({})).unwrap_err()));
        t.join().unwrap();
        let _ = fs::remove_dir_all(&dir);
    }
}
