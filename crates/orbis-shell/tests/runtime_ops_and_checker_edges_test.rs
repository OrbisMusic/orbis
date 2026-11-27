use orbis_control::TokioRuntimeHost;
use orbis_deck::{CapabilityGrant, CapabilitySpec, FsAccess, OrbisHome, UserSettings};
use orbis_shell::{
    CapabilityEnforcer, ModMountSpec, OrbisHostSnapshot, ShellRuntime, UiNodeKind, UiNodeSpec,
    check_path,
};
use serde_json::json;
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

static SEQ: AtomicU64 = AtomicU64::new(0);

fn fresh_home(tag: &str) -> (PathBuf, OrbisHome) {
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let root = std::env::temp_dir().join(format!("orbis-rte-{tag}-{}-{n}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    (root.clone(), OrbisHome::open(root).expect("open home"))
}

fn write_mod(home: &OrbisHome, name: &str, manifest: &str, main_js: &str) {
    let dir = home.paths().mods.join(name);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("mod.json"), manifest).unwrap();
    fs::write(dir.join("main.js"), main_js).unwrap();
}

fn find_text<'a>(node: &'a UiNodeSpec, prefix: &str) -> Option<&'a str> {
    if let UiNodeKind::Text { value } = &node.kind
        && value.starts_with(prefix)
    {
        return Some(value);
    }
    node.children.iter().find_map(|c| find_text(c, prefix))
}

#[test]
fn runtime_drives_async_io_timers_input_motion_and_trip_isolation() {
    let (root, home) = fresh_home("async");
    let tokio_rt = Arc::new(TokioRuntimeHost::start().unwrap());
    let data_file = root.join("data/hello.txt");
    fs::write(&data_file, "world").unwrap();

    let reader_js = r#"
import { View, v_flex, text, input, InputState, div } from "orbis-ui";
import { readTextFile } from "orbis";
export default class R extends View {
  init(p, cx) {
    this.text = "pending";
    this.inp = new InputState("init");
    cx.timer.after(10, () => { this.ticked = true; cx.notify(); });
    cx.spawn(async () => {
      try { this.text = await readTextFile(p.file); } catch (e) { this.text = "denied"; }
      cx.notify();
    });
  }
  render() {
    return v_flex().children([
      text(`val:${this.text}|t:${Boolean(this.ticked)}|in:${this.inp.value()}`),
      input(this.inp),
      div().spin(800),
    ]);
  }
}"#;
    let manifest_json = r#"{"name":"reader","capabilities":{"fs":"app_home"}}"#;
    write_mod(&home, "reader", manifest_json, reader_js);
    write_mod(
        &home,
        "looper",
        r#"{"name":"looper"}"#,
        "import { View, button } from 'orbis-ui'; export default class L extends View { render() { return button('x').on_click(() => { while (true) {} }); } }",
    );

    let snap = OrbisHostSnapshot::default();
    let mut rt = ShellRuntime::with_tokio(
        home.clone(),
        Arc::new(CapabilityEnforcer::new(home.clone())),
        Some(tokio_rt),
        UserSettings::default(),
    );
    let p_json = json!({ "file": data_file.to_string_lossy() });
    rt.sync_mounts(
        &[
            ModMountSpec {
                mount_key: "r".into(),
                mod_name: "reader".into(),
                props: p_json.clone(),
            },
            ModMountSpec {
                mount_key: "l".into(),
                mod_name: "looper".into(),
                props: json!({}),
            },
        ],
        &snap,
    );
    assert!(rt.has_live_motion());

    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_secs(1) {
        let _ = rt.poll_async();
        let _ = rt.tick_timers(Instant::now() + Duration::from_millis(20));
        let txt = find_text(rt.render_block("r", &snap), "val:").unwrap_or("");
        if !txt.starts_with("val:pending") && txt.contains("|t:true|") {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(
        find_text(rt.render_block("r", &snap), "val:"),
        Some("val:denied|t:true|in:init")
    );

    let digest = orbis_deck::load_mod_manifest(&home.paths().mods.join("reader"))
        .unwrap()
        .capability_digest();
    let granted = UserSettings {
        capability_grants: BTreeMap::from([(
            "reader".into(),
            CapabilityGrant {
                digest,
                granted: true,
            },
        )]),
        ..Default::default()
    };
    rt.update_settings(granted);
    rt.sync_mounts(
        &[
            ModMountSpec {
                mount_key: "r".into(),
                mod_name: "reader".into(),
                props: json!({ "file": data_file.to_string_lossy(), "n": 2 }),
            },
            ModMountSpec {
                mount_key: "l".into(),
                mod_name: "looper".into(),
                props: json!({}),
            },
        ],
        &snap,
    );

    let r_tree = rt.render_block("r", &snap).clone();
    let input_id = match &r_tree.children[1].kind {
        UiNodeKind::Input { state_id, .. } => state_id.clone(),
        other => panic!("expected input, got {other:?}"),
    };
    rt.set_input_value("r", &input_id, "typed");

    let click_id = rt.render_block("l", &snap).events.click.unwrap();
    let _ = rt.dispatch_event("l", click_id, json!({}));
    assert!(matches!(
        rt.render_block("l", &snap).kind,
        UiNodeKind::ErrorCard { .. }
    ));
    assert!(root.join("mods/looper.error").is_file());

    let t1 = Instant::now();
    while t1.elapsed() < Duration::from_secs(1) {
        let _ = rt.poll_async();
        let _ = rt.tick_timers(Instant::now() + Duration::from_millis(20));
        if find_text(rt.render_block("r", &snap), "val:") == Some("val:world|t:true|in:typed") {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(
        find_text(rt.render_block("r", &snap), "val:"),
        Some("val:world|t:true|in:typed")
    );

    rt.shutdown_all();
    assert_eq!(rt.mounted_count(), 0);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn check_path_handles_external_json_inline_themes_and_invalid_targets() {
    let (root, home) = fresh_home("edges");
    let ext_theme = root.join("portable-theme.json");
    fs::write(
        &ext_theme,
        r#"{"id":"ext","name":"Ext","layout":{"id":"ext","name":"Ext","root":{"kind":"block","content":{"native":"stage"}}}}"#,
    )
    .unwrap();
    let t_ok = check_path(&home, &ext_theme);
    assert!(t_ok.ok && t_ok.kind == "theme", "{t_ok:?}");

    let ext_bad_theme = root.join("bad-inline-theme.json");
    fs::write(
        &ext_bad_theme,
        r#"{"id":"ext-bad","layout":{"root":{"kind":"block","content":{"native":"bogus_slot"}}}}"#,
    )
    .unwrap();
    let t_bad = check_path(&home, &ext_bad_theme);
    assert!(!t_bad.ok && t_bad.kind == "theme" && !t_bad.errors.is_empty());

    let ext_layout = root.join("custom.json");
    fs::write(
        &ext_layout,
        r#"{"id":"custom","root":{"kind":"block","content":{"native":"empty"}}}"#,
    )
    .unwrap();
    let l_ok = check_path(&home, &ext_layout);
    assert!(l_ok.ok && l_ok.kind == "layout", "{l_ok:?}");

    let ext_bad_layout = root.join("bad-custom.json");
    fs::write(
        &ext_bad_layout,
        r#"{"id":"bad","root":{"kind":"block","content":{"native":"nope"}}}"#,
    )
    .unwrap();
    let l_bad = check_path(&home, &ext_bad_layout);
    assert!(!l_bad.ok && l_bad.kind == "layout" && !l_bad.errors.is_empty());

    let missing = check_path(&home, &root.join("does-not-exist"));
    assert!(!missing.ok && missing.kind == "unknown" && !missing.errors.is_empty());

    let empty_mod = home.paths().mods.join("empty-mod");
    fs::create_dir_all(&empty_mod).unwrap();
    let m_bad = check_path(&home, &empty_mod);
    assert!(!m_bad.ok && m_bad.kind == "mod" && !m_bad.errors.is_empty());

    let _ = CapabilitySpec::default();
    let _ = FsAccess::AppHome;
    let _ = fs::remove_dir_all(&root);
}
