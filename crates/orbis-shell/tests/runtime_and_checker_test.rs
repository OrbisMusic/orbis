use orbis_deck::{CapabilitySpec, FsAccess, OrbisHome, SharedStore};
use orbis_shell::{
    CapabilityEnforcer, ModActionRequest, ModMountSpec, OrbisHostSnapshot, ShellRuntime,
    UiNodeKind, UiNodeSpec, check_path,
};
use serde_json::json;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

static SEQ: AtomicU64 = AtomicU64::new(0);

fn fresh_home(tag: &str) -> (PathBuf, OrbisHome) {
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let root = std::env::temp_dir().join(format!("orbis-rt-{tag}-{}-{n}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    (root.clone(), OrbisHome::open(root).expect("open home"))
}

fn write_mod(home: &OrbisHome, name: &str, manifest: &str, files: &[(&str, &str)]) {
    let dir = home.paths().mods.join(name);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("mod.json"), manifest).unwrap();
    for (rel, body) in files {
        let p = dir.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, body).unwrap();
    }
}

fn find_text<'a>(node: &'a UiNodeSpec, prefix: &str) -> Option<&'a str> {
    if let UiNodeKind::Text { value } = &node.kind
        && value.starts_with(prefix)
    {
        return Some(value);
    }
    node.children.iter().find_map(|c| find_text(c, prefix))
}

fn spec(mount_key: &str, mod_name: &str, props: serde_json::Value) -> ModMountSpec {
    ModMountSpec {
        mount_key: mount_key.into(),
        mod_name: mod_name.into(),
        props,
    }
}

#[test]
fn sync_mounts_retains_unchanged_isolates_failures_and_unmounts() {
    let (root, home) = fresh_home("sync");
    let alpha_js = "import { View, v_flex, text, button } from 'orbis-ui'; import { setShared } from 'orbis'; export default class A extends View { init(p) { this.c = p.start || 0; } render() { return v_flex().children([text(`c:${this.c}`), button('Inc').on_click((_, cx) => { this.c += 1; cx.notify(); })]); } close() { setShared('alpha_closed', true); } }";
    write_mod(
        &home,
        "alpha",
        r#"{"name":"alpha","version":"1.0.0"}"#,
        &[("main.js", alpha_js)],
    );
    write_mod(
        &home,
        "broken",
        r#"{"name":"broken"}"#,
        &[("main.js", "export default class {{{")],
    );

    let snap = OrbisHostSnapshot {
        revision: 1,
        ..Default::default()
    };
    let mut rt = ShellRuntime::new(
        home.clone(),
        Arc::new(CapabilityEnforcer::new(home.clone())),
    );
    rt.set_shared_store(SharedStore::load(&home.paths().shared));
    rt.sync_mounts(
        &[
            spec("a", "alpha", json!({ "start": 1 })),
            spec("b", "broken", json!({})),
            spec("c", "missing", json!({})),
        ],
        &snap,
    );

    let ta = rt.render_block("a", &snap).clone();
    assert_eq!(find_text(&ta, "c:"), Some("c:1"));
    assert!(!root.join("mods/alpha.error").exists());
    assert!(matches!(
        rt.render_block("b", &snap).kind,
        UiNodeKind::ErrorCard { .. }
    ));
    assert!(matches!(
        rt.render_block("c", &snap).kind,
        UiNodeKind::ErrorCard { .. }
    ));
    assert!(root.join("mods/broken.error").is_file() && root.join("mods/missing.error").is_file());

    let _ = rt.dispatch_event("a", ta.children[1].events.click.unwrap(), json!({}));
    rt.sync_mounts(
        &[
            spec("a", "alpha", json!({ "start": 1 })),
            spec("d", "alpha", json!({ "start": 10 })),
        ],
        &snap,
    );
    assert_eq!(find_text(rt.render_block("a", &snap), "c:"), Some("c:2"));
    assert_eq!(find_text(rt.render_block("d", &snap), "c:"), Some("c:10"));

    rt.sync_mounts(&[spec("d", "alpha", json!({ "start": 10 }))], &snap);
    assert!(rt.drain_actions().contains(&ModActionRequest::SetShared {
        key: "alpha_closed".into(),
        value: json!(true)
    }));
    rt.shutdown_all();
    drop(rt); // shared.json is written on a background thread; dropping waits for it.
    assert_eq!(
        SharedStore::load(&home.paths().shared).get("alpha_closed"),
        Some(&json!(true))
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn reload_mod_keeps_last_good_tree_on_error_and_recovers_on_fix() {
    let (root, home) = fresh_home("reload");
    let main_js = "import { View, v_flex, text, button } from 'orbis-ui'; import { tag } from './helper.js'; export default class P extends View { init() { this.n = 0; } render() { return v_flex().children([text(`${tag()}:${this.n}`), button('Up').on_click((_, cx) => { this.n += 1; cx.notify(); })]); } }";
    write_mod(
        &home,
        "panel",
        r#"{"name":"panel","version":"1.0.0"}"#,
        &[
            ("helper.js", "export const tag = () => 'v1';"),
            ("main.js", main_js),
        ],
    );
    let snap = OrbisHostSnapshot {
        revision: 1,
        ..Default::default()
    };
    let mut rt = ShellRuntime::new(
        home.clone(),
        Arc::new(CapabilityEnforcer::new(home.clone())),
    );
    rt.sync_mounts(&[spec("p", "panel", json!({}))], &snap);
    let t0 = rt.render_block("p", &snap).clone();
    let _ = rt.dispatch_event("p", t0.children[1].events.click.unwrap(), json!({}));
    assert_eq!(find_text(rt.render_block("p", &snap), "v1:"), Some("v1:1"));

    let dir = home.paths().mods.join("panel");
    fs::write(dir.join("main.js"), "export default class Bad {{{{").unwrap();
    assert!(rt.reload_mod("panel", &snap).is_err() && root.join("mods/panel.error").is_file());
    assert_eq!(find_text(rt.render_block("p", &snap), "v1:"), Some("v1:1"));

    fs::write(dir.join("main.js"), "import { View } from 'orbis-ui'; export default class L extends View { render() { while (true) {} } }").unwrap();
    assert!(rt.reload_mod("panel", &snap).is_err());
    assert_eq!(find_text(rt.render_block("p", &snap), "v1:"), Some("v1:1"));

    fs::write(dir.join("helper.js"), "export const tag = () => 'v2';").unwrap();
    fs::write(dir.join("main.js"), main_js).unwrap();
    assert!(rt.reload_mod("panel", &snap).is_ok() && !root.join("mods/panel.error").exists());
    assert_eq!(find_text(rt.render_block("p", &snap), "v2:"), Some("v2:0"));

    rt.shutdown_all();
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn check_path_validates_mods_themes_and_layouts_without_mutating_home() {
    let (root, home) = fresh_home("check");
    let good_js = "import { View, text } from 'orbis-ui'; import { checking, fetch, localStorage } from 'orbis'; import { label } from './sub/helper.js'; export default class G extends View { init() { if (!checking()) throw new Error('expected checking() === true'); localStorage.setItem('probe', '1'); fetch('https://example.com/data').catch(() => {}); } render() { return text(label); } }";
    write_mod(
        &home,
        "good-mod",
        r#"{"name":"good-mod","capabilities":{"net":["example.com"],"fs":"app_home"}}"#,
        &[
            ("sub/helper.js", "export const label = 'ok';"),
            ("main.js", good_js),
        ],
    );
    let rep = check_path(&home, &home.paths().mods.join("good-mod"));
    assert!(
        rep.ok && rep.kind == "mod" && rep.errors.is_empty(),
        "{rep:?}"
    );
    assert!(
        rep.warnings
            .iter()
            .any(|w| w.contains("skipped async 'fetch'"))
    );
    assert_eq!(
        rep.capabilities,
        Some(CapabilitySpec {
            net: vec!["example.com".into()],
            fs: Some(FsAccess::AppHome),
            exec: vec![]
        })
    );
    assert!(
        !home.paths().data.join("good-mod.json").exists()
            && !root.join("mods/good-mod.error").exists()
    );

    for (name, js) in [
        ("bad-syntax", "export default class {{{{"),
        (
            "no-render",
            "import { View } from 'orbis-ui'; export default class N extends View {}",
        ),
    ] {
        write_mod(
            &home,
            name,
            &format!(r#"{{"name":"{name}"}}"#),
            &[("main.js", js)],
        );
        let bad = check_path(&home, &home.paths().mods.join(name));
        assert!(!bad.ok && bad.kind == "mod" && !bad.errors.is_empty());
    }

    let ok_layout = home.paths().layouts.join("deck.json");
    fs::write(&ok_layout, r#"{"id":"deck","name":"Deck","root":{"kind":"block","id":"main","content":{"native":"stage"}}}"#).unwrap();
    let bad_layout = home.paths().layouts.join("bad.json");
    fs::write(
        &bad_layout,
        r#"{"id":"bad","root":{"kind":"block","content":{"native":"unknown_slot"}}}"#,
    )
    .unwrap();
    let ok_theme = home.paths().themes.join("custom.json");
    fs::write(
        &ok_theme,
        r#"{"id":"custom","name":"Custom","layout":"deck"}"#,
    )
    .unwrap();
    let bad_theme = home.paths().themes.join("missing-lay.json");
    fs::write(&bad_theme, r#"{"id":"missing-lay","layout":"nonexistent"}"#).unwrap();

    for (path, want_ok, want_kind) in [
        (&ok_layout, true, "layout"),
        (&bad_layout, false, "layout"),
        (&ok_theme, true, "theme"),
        (&bad_theme, false, "theme"),
    ] {
        let r = check_path(&home, path);
        assert_eq!(
            (r.ok, r.kind.as_str(), r.errors.is_empty()),
            (want_ok, want_kind, want_ok),
            "{r:?}"
        );
    }
    assert!(!home.paths().settings.exists() && !home.paths().shared.exists());
    let _ = fs::remove_dir_all(&root);
}
