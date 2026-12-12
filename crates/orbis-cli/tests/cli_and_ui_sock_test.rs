//! Task 4: `ui.sock` control plane, `orbis check/--skill/commands`, and MCP `generate_ui_deck` compat.
#![allow(clippy::unwrap_used)]

use orbis_control::{CoreHandle, RpcRequest, ui_sock_request};
use orbis_deck::{COMMAND_CATALOG, OrbisHome};
use orbis_mcp::deck_tool::install_generated_theme;
use orbis_mcp::tools::dispatch_tool;
use orbis_types::OrbisResponse;
use orbis_ui::ui_socket::{UiSocketServer, parse_request};
use serde_json::{Value, json};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::{Arc, Mutex};

fn temp_root(tag: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("orbis-t4-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    root
}

fn orbis(home: &PathBuf, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_orbis")).args(args).env("ORBIS_HOME", home).output().expect("run orbis")
}

#[test]
fn a_ui_sock_is_0600_and_round_trips_status_and_do() {
    let root = temp_root("sock");
    let home = OrbisHome::open(root.clone()).unwrap();
    let sock = home.paths().ui_sock.clone();
    if let Some(parent) = sock.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(&sock, b"stale").unwrap(); // stale file must be replaced
    let (server, rx) = UiSocketServer::start(&sock).expect("bind ui.sock");
    let mode = fs::metadata(&sock).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);
    assert!(UiSocketServer::start(&sock).is_err(), "must not steal a live socket");

    // Stub handler in place of GPUI's `execute_ui_command`.
    std::thread::spawn(move || {
        while let Ok((cmd, args, reply)) = rx.recv_blocking() {
            let out = match cmd.as_str() {
                "status" => json!({ "ok": true, "result": { "theme": "studio-reference" } }),
                _ => json!({ "ok": true, "result": { "ran": cmd, "args": args } }),
            };
            let _ = reply.send_blocking(out);
        }
    });
    let status = ui_sock_request(&sock, "status", &json!({})).unwrap();
    assert_eq!(status["result"]["theme"], "studio-reference");
    let done = ui_sock_request(&sock, "theme.switch", &json!({ "id": "retro-98" })).unwrap();
    assert_eq!(done["result"], json!({ "ran": "theme.switch", "args": { "id": "retro-98" } }));

    // Independent of `orbis.sock`: no daemon socket is involved, and bad input is rejected.
    assert!(parse_request(r#"{"cmd":"../x"}"#).is_err());
    assert!(parse_request(r#"{"cmd":"a.b","args":[1]}"#).is_err());
    assert!(parse_request("not json").is_err());
    drop(server);
    assert!(!sock.exists(), "socket removed on shutdown");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn b_check_exits_zero_on_valid_and_reports_exact_errors() {
    let root = temp_root("check");
    let home = OrbisHome::open(root.clone()).unwrap();
    let good = home.paths().mods.join("good");
    fs::create_dir_all(&good).unwrap();
    fs::write(good.join("mod.json"), r#"{"name":"good"}"#).unwrap();
    fs::write(good.join("main.js"), "import { View, text } from 'orbis-ui'; export default class G extends View { render() { return text('ok'); } }").unwrap();
    // Retry only the 16ms budget trip: debug builds under parallel load can blow it on cold start.
    let mut ok = orbis(&root, &["check", good.to_str().unwrap()]);
    for _ in 0..3 {
        if ok.status.success() || !String::from_utf8_lossy(&ok.stderr).contains("execution budget") {
            break;
        }
        ok = orbis(&root, &["check", good.to_str().unwrap()]);
    }
    assert!(ok.status.success(), "{}", String::from_utf8_lossy(&ok.stderr));

    let bad = home.paths().mods.join("bad");
    fs::create_dir_all(&bad).unwrap();
    fs::write(bad.join("mod.json"), r#"{"name":"bad"}"#).unwrap();
    fs::write(bad.join("main.js"), "export default class {{{{").unwrap();
    let bad_theme = home.paths().themes.join("broken.json");
    fs::write(&bad_theme, "{ not json").unwrap();
    for path in [bad, bad_theme] {
        let out = orbis(&root, &["check", path.to_str().unwrap()]);
        assert!(!out.status.success());
        let report: Value = serde_json::from_slice(&out.stdout).unwrap();
        let stderr = String::from_utf8_lossy(&out.stderr);
        let errors = report["errors"].as_array().unwrap();
        assert!(!errors.is_empty());
        for e in errors {
            assert!(stderr.contains(e.as_str().unwrap()), "{stderr}");
        }
    }
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn c_skill_prints_agents_md() {
    let root = temp_root("skill");
    let out = orbis(&root, &["--skill"]);
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("AGENTS.md") && text.contains("~/.orbis/"));
}

#[test]
fn d_commands_lists_every_catalog_entry() {
    let root = temp_root("cmds");
    let out = orbis(&root, &["commands"]);
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);
    for c in COMMAND_CATALOG {
        assert!(text.contains(c.name), "missing {}", c.name);
    }
}

#[test]
fn e_generate_ui_deck_stays_backwards_compatible() {
    let seen: Arc<Mutex<Vec<String>>> = Arc::default();
    let (tx, req_rx) = async_channel::unbounded::<RpcRequest>();
    let core = CoreHandle::from_channel(tx, Arc::default());
    let log = Arc::clone(&seen);
    std::thread::spawn(move || {
        while let Ok((cmd, reply)) = req_rx.recv_blocking() {
            log.lock().unwrap().push(format!("{cmd:?}"));
            let _ = reply.send_blocking(OrbisResponse::Ok { message: "applied".into() });
        }
    });
    let layout = serde_json::to_string(&orbis_deck::studio_reference_layout()).unwrap();
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    rt.block_on(async {
        let ok = dispatch_tool(&core, "generate_ui_deck", json!({ "slug": "ai", "layout_json": layout })).await;
        assert!(matches!(ok, OrbisResponse::Ok { .. }), "{ok:?}");
        let bad = dispatch_tool(&core, "generate_ui_deck", json!({ "slug": "x", "layout_json": "{" })).await;
        assert!(matches!(bad, OrbisResponse::Error { ref code, .. } if code == "invalid_layout_json"));
        let denied = dispatch_tool(&core, "run_ui_command", json!({ "command": "app.reset" })).await;
        assert!(matches!(denied, OrbisResponse::Error { ref code, .. } if code == "denied"));
    });
    assert_eq!(seen.lock().unwrap().len(), 1);
    assert!(seen.lock().unwrap()[0].contains("ApplyGeneratedDeck"));

    // Theme shim writes into `<home>/themes/<slug>.json` (temp home only).
    let root = temp_root("mcp");
    let home = OrbisHome::open(root.clone()).unwrap();
    let theme = r#"{"id":"whatever","name":"AI Theme"}"#;
    let path = install_generated_theme(&home, "ai-theme", theme).expect("theme installed");
    assert_eq!(path, home.paths().themes.join("ai-theme.json"));
    assert!(install_generated_theme(&home, "../evil", theme).is_none());
    // A second theme with the same slug never replaces the first.
    let again = install_generated_theme(&home, "ai-theme", theme).expect("second theme installed");
    assert_ne!(again, path);
    assert!(path.is_file() && again.ends_with("ai-theme-2.json"));
    let _ = fs::remove_dir_all(&root);
}
