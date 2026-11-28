use orbis_control::TokioRuntimeHost;
use orbis_deck::{CapabilityGrant, OrbisHome, SharedStore, UserSettings};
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

fn mspec(mount_key: &str, mod_name: &str, props: serde_json::Value) -> ModMountSpec {
    ModMountSpec {
        mount_key: mount_key.into(),
        mod_name: mod_name.into(),
        props,
    }
}

fn poll_until(rt: &mut ShellRuntime, key: &str, snap: &OrbisHostSnapshot, want: &str) -> String {
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_secs(1) {
        let _ = rt.poll_async();
        let _ = rt.tick_timers(Instant::now() + Duration::from_millis(20));
        if find_text(rt.render_block(key, snap), "val:") == Some(want) {
            return want.to_string();
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    find_text(rt.render_block(key, snap), "val:")
        .unwrap_or("")
        .to_string()
}

#[test]
fn runtime_drives_async_io_timers_input_motion_and_trip_isolation() {
    let (root, home) = fresh_home("async");
    let tokio_rt = Arc::new(TokioRuntimeHost::start().unwrap());
    let data_file = root.join("data/hello.txt");
    fs::write(&data_file, "world").unwrap();
    let reader_js = "import { View, v_flex, text, input, InputState, div } from 'orbis-ui'; import { readTextFile } from 'orbis'; export default class R extends View { init(p, cx) { this.text = 'pending'; this.inp = new InputState('init'); cx.timer.after(10, () => { this.ticked = true; cx.notify(); }); cx.spawn(async () => { try { this.text = await readTextFile(p.file); } catch (e) { this.text = 'denied'; } cx.notify(); }); } render() { return v_flex().children([text(`val:${this.text}|t:${Boolean(this.ticked)}|in:${this.inp.value()}`), input(this.inp), div().spin(800)]); } }";
    write_mod(
        &home,
        "reader",
        r#"{"name":"reader","capabilities":{"fs":"app_home"}}"#,
        reader_js,
    );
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
            mspec("r", "reader", p_json),
            mspec("l", "looper", json!({})),
        ],
        &snap,
    );
    assert!(rt.has_live_motion());
    assert_eq!(
        poll_until(&mut rt, "r", &snap, "val:denied|t:true|in:init"),
        "val:denied|t:true|in:init"
    );

    let digest = orbis_deck::load_mod_manifest(&home.paths().mods.join("reader"))
        .unwrap()
        .capability_digest();
    rt.update_settings(UserSettings {
        capability_grants: BTreeMap::from([(
            "reader".into(),
            CapabilityGrant {
                digest,
                granted: true,
            },
        )]),
        ..Default::default()
    });
    rt.sync_mounts(
        &[
            mspec(
                "r",
                "reader",
                json!({ "file": data_file.to_string_lossy(), "n": 2 }),
            ),
            mspec("l", "looper", json!({})),
        ],
        &snap,
    );

    let r_tree = rt.render_block("r", &snap).clone();
    let UiNodeKind::Input { state_id, .. } = &r_tree.children[1].kind else {
        panic!("expected input");
    };
    rt.set_input_value("r", state_id, "typed");

    let click_id = rt.render_block("l", &snap).events.click.unwrap();
    let _ = rt.dispatch_event("l", click_id, json!({}));
    assert!(matches!(
        rt.render_block("l", &snap).kind,
        UiNodeKind::ErrorCard { .. }
    ));
    assert!(root.join("mods/looper.error").is_file());
    assert_eq!(
        poll_until(&mut rt, "r", &snap, "val:world|t:true|in:typed"),
        "val:world|t:true|in:typed"
    );

    rt.shutdown_all();
    assert_eq!(rt.mounted_count(), 0);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn drop_flushes_close_shared_and_multimount_preserves_error_file() {
    let (root, home) = fresh_home("reg");
    let js = "import { View, text } from 'orbis-ui'; import { props, setShared } from 'orbis'; export default class M extends View { init() { if (props().fail) throw new Error('bad props'); } render() { return text('ok'); } close() { setShared('on_drop', true); } }";
    write_mod(&home, "mod_x", r#"{"name":"mod_x"}"#, js);

    let snap = OrbisHostSnapshot::default();
    let mut rt = ShellRuntime::new(
        home.clone(),
        Arc::new(CapabilityEnforcer::new(home.clone())),
    );
    rt.set_shared_store(SharedStore::load(&home.paths().shared));

    rt.sync_mounts(&[mspec("a", "mod_x", json!({ "fail": true }))], &snap);
    assert!(root.join("mods/mod_x.error").is_file());

    rt.sync_mounts(
        &[
            mspec("a", "mod_x", json!({ "fail": true })),
            mspec("b", "mod_x", json!({ "fail": false })),
        ],
        &snap,
    );
    assert!(
        root.join("mods/mod_x.error").is_file(),
        "mount A still failed so .error must remain"
    );

    drop(rt);
    assert_eq!(
        SharedStore::load(&home.paths().shared).get("on_drop"),
        Some(&json!(true))
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn check_path_handles_external_json_inline_themes_and_invalid_targets() {
    let (root, home) = fresh_home("edges");
    let cases = [
        (
            "portable-theme.json",
            r#"{"id":"ext","name":"Ext","layout":{"id":"ext","name":"Ext","root":{"kind":"block","content":{"native":"stage"}}}}"#,
            true,
            "theme",
        ),
        (
            "bad-inline-theme.json",
            r#"{"id":"ext-bad","layout":{"root":{"kind":"block","content":{"native":"bogus_slot"}}}}"#,
            false,
            "theme",
        ),
        (
            "custom.json",
            r#"{"id":"custom","root":{"kind":"block","content":{"native":"empty"}}}"#,
            true,
            "layout",
        ),
        (
            "bad-custom.json",
            r#"{"id":"bad","root":{"kind":"block","content":{"native":"nope"}}}"#,
            false,
            "layout",
        ),
    ];
    for (file, body, want_ok, want_kind) in cases {
        let p = root.join(file);
        fs::write(&p, body).unwrap();
        let rep = check_path(&home, &p);
        assert_eq!(
            (rep.ok, rep.kind.as_str(), rep.errors.is_empty()),
            (want_ok, want_kind, want_ok),
            "{file}: {rep:?}"
        );
    }

    let missing = check_path(&home, &root.join("does-not-exist"));
    assert!(!missing.ok && missing.kind == "unknown" && !missing.errors.is_empty());

    let empty_mod = home.paths().mods.join("empty-mod");
    fs::create_dir_all(&empty_mod).unwrap();
    let m_bad = check_path(&home, &empty_mod);
    assert!(!m_bad.ok && m_bad.kind == "mod" && !m_bad.errors.is_empty());

    let _ = fs::remove_dir_all(&root);
}
