#![allow(clippy::unwrap_used)]

use orbis_deck::ModManifest;
use orbis_shell::{
    ModActionRequest, ModModuleResolver, ModVmInstance, OrbisHostSnapshot, SHELL_HEAP_LIMIT_BYTES, SHELL_RENDER_BUDGET_MS, UiNodeKind, UiNodeSpec,
};
use rquickjs::{Context, Runtime, loader::Resolver};
use serde_json::json;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

static SEQ: AtomicU64 = AtomicU64::new(0);

fn temp_mod(tag: &str, files: &[(&str, &str)]) -> PathBuf {
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let root = std::env::temp_dir().join(format!("orbis-vm-{tag}-{}-{n}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let mod_dir = root.join("mod");
    fs::create_dir_all(&mod_dir).unwrap();
    for (rel, body) in files {
        let p = mod_dir.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, body).unwrap();
    }
    mod_dir
}

fn mount_js(tag: &str, main_js: &str, snap: &OrbisHostSnapshot) -> (PathBuf, ModVmInstance) {
    let dir = temp_mod(tag, &[("main.js", main_js)]);
    let m = ModManifest { name: tag.into(), ..Default::default() };
    let vm = ModVmInstance::mount(&dir, m, json!({}), false, snap).expect("mount");
    (dir, vm)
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
fn multifile_es_mod_mounts_once_preserves_state_and_renders_lazily() {
    assert_eq!((SHELL_HEAP_LIMIT_BYTES, SHELL_RENDER_BUDGET_MS), (32 * 1024 * 1024, 16));
    let main_js = r#"
import { View, v_flex, text, button } from "orbis-ui";
import { currentTrack, props, run, checking } from "orbis";
import { formatBadge } from "./sub/helper.js";
export default class CounterPanel extends View {
  init(p) { this.count = p.start || 0; this.renders = 0; }
  render() {
    this.renders += 1;
    const trk = currentTrack();
    const btn = button("Inc").on_click((ev, cx) => { this.count += ev.step || 1; run("playback.toggle"); cx.notify(); });
    return v_flex().children([
      text(`renders:${this.renders}`),
      text(`badge:${formatBadge(trk ? trk.title : "None", this.count)}`),
      text(`check:${checking()}|role:${props().role || ""}`),
      btn,
    ]);
  }
}
"#;
    let mod_dir = temp_mod("dsl", &[("sub/helper.js", "export const formatBadge = (t, c) => `${t}:${c}`;"), ("main.js", main_js)]);
    let mut snap = OrbisHostSnapshot { revision: 1, current_track: Some(json!({ "id": "t1", "title": "Blue Note" })), ..Default::default() };
    let m = ModManifest { name: "counter".into(), ..Default::default() };
    let mut vm = ModVmInstance::mount(&mod_dir, m, json!({ "start": 5, "role": "panel" }), false, &snap).expect("mount");
    assert!(!vm.is_tripped(), "mount error: {:?}", vm.error_message());

    let t1 = vm.render_if_dirty(&snap).clone();
    assert!(!vm.is_tripped(), "render error: {:?}", vm.error_message());
    assert_eq!(find_text(&t1, "renders:"), Some("renders:1"));
    assert_eq!(find_text(&t1, "badge:"), Some("badge:Blue Note:5"));
    assert_eq!(find_text(&t1, "check:"), Some("check:false|role:panel"));
    // Unchanged revision and no cx.notify() MUST skip JS render().
    assert_eq!(find_text(vm.render_if_dirty(&snap), "renders:"), Some("renders:1"));

    let acts = vm.dispatch_event(t1.children[3].events.click.unwrap(), json!({ "step": 3 }));
    assert!(acts.contains(&ModActionRequest::RunCommand { name: "playback.toggle".into(), args: json!({}) }));
    assert!(acts.contains(&ModActionRequest::NotifyRedraw));

    let t3 = vm.render_if_dirty(&snap).clone();
    assert_eq!((find_text(&t3, "renders:"), find_text(&t3, "badge:")), (Some("renders:2"), Some("badge:Blue Note:8")));

    snap.revision = 2;
    snap.current_track = Some(json!({ "id": "t2", "title": "Kind of Blue" }));
    let t4 = vm.render_if_dirty(&snap).clone();
    assert_eq!((find_text(&t4, "renders:"), find_text(&t4, "badge:")), (Some("renders:3"), Some("badge:Kind of Blue:8")));
    vm.shutdown();
    let _ = fs::remove_dir_all(mod_dir.parent().unwrap());
}

#[test]
fn endless_microtasks_trip_and_a_thrown_one_is_named() {
    let snap = OrbisHostSnapshot::default();
    for (name, js, why) in [
        ("chain", "const f = () => { Promise.resolve().then(f); }; f();", "execution budget"),
        ("again", "const f = () => Promise.resolve().then(f).catch(f).finally(f); f();", "execution budget"),
        ("async", "const f = async () => { try { for (;;) await null; } finally { f(); } }; f(); f().catch(f);", "execution budget"),
        (
            "native",
            "const t = { then: Function.prototype.call.bind(Promise.prototype.then, Promise.resolve()) }; const f = async () => { for (;;) await t; }; f();",
            "execution budget",
        ),
        ("throw", "queueMicrotask(() => { throw new Error('boom'); });", "boom"),
    ] {
        let js = format!("import {{ View, div }} from 'orbis-ui'; export default class M extends View {{ render() {{ {js} return div(); }} }}");
        let (dir, mut vm) = mount_js(name, &js, &snap);
        vm.render_if_dirty(&snap);
        assert!(vm.error_message().is_some_and(|e| e.contains(why)), "{name}: {:?}", vm.error_message());
        vm.shutdown();
        let _ = fs::remove_dir_all(dir.parent().unwrap());
    }
}

#[test]
fn infinite_loop_and_oom_trip_cleanly_into_error_card() {
    let snap = OrbisHostSnapshot::default();
    let (spin_dir, mut spin_vm) =
        mount_js("spin", "import { View } from 'orbis-ui'; export default class S extends View { render() { while (true) {} } }", &snap);
    assert!(matches!(spin_vm.render_if_dirty(&snap).kind, UiNodeKind::ErrorCard { .. }));
    spin_vm.shutdown();

    let (oom_dir, mut oom_vm) = mount_js(
        "oom",
        "import { View, div } from 'orbis-ui'; export default class O extends View { render() { this.b = new Uint8Array(40_000_000); return div(); } }",
        &snap,
    );
    assert!(matches!(oom_vm.render_if_dirty(&snap).kind, UiNodeKind::ErrorCard { .. }));
    oom_vm.shutdown();

    // A mod overriding the input hook with a spin loop must trip, not hang the UI thread on a keystroke.
    let (input_dir, mut input_vm) = mount_js(
        "input-spin",
        "import { View, div } from 'orbis-ui'; globalThis.__orbis_set_input = () => { while (true) {} }; export default class I extends View { render() { return div(); } }",
        &snap,
    );
    assert!(!input_vm.is_tripped(), "mount error: {:?}", input_vm.error_message());
    input_vm.set_input_value("s1", "a");
    assert!(input_vm.is_tripped());
    input_vm.shutdown();
    for d in [spin_dir, oom_dir, input_dir] {
        let _ = fs::remove_dir_all(d.parent().unwrap());
    }
}

#[test]
fn module_loader_rejects_outside_relative_symlink_and_bare_imports() {
    let snap = OrbisHostSnapshot::default();
    let (mod_dir, mut vm) = mount_js(
        "escape",
        "import { View, div } from 'orbis-ui'; import { s } from '../../outside.js'; export default class E extends View { render() { return div().id(s); } }",
        &snap,
    );
    let outside = mod_dir.parent().unwrap().parent().unwrap().join("outside.js");
    fs::write(&outside, "export const s = 'pwn';").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(&outside, mod_dir.join("link.js")).unwrap();

    let rt = Runtime::new().unwrap();
    let ctx = Context::full(&rt).unwrap();
    let mut resolver = ModModuleResolver::new(&mod_dir).unwrap();
    ctx.with(|ctx| {
        let base = mod_dir.canonicalize().unwrap().join("main.js").to_string_lossy().to_string();
        assert!(resolver.resolve(&ctx, &base, "orbis-ui", None).is_ok());
        assert!(resolver.resolve(&ctx, &base, "orbis", None).is_ok());
        assert!(resolver.resolve(&ctx, &base, "../../outside.js", None).is_err());
        assert!(resolver.resolve(&ctx, &base, "node:fs", None).is_err());
        #[cfg(unix)]
        assert!(resolver.resolve(&ctx, &base, "./link.js", None).is_err());
    });

    assert!(matches!(vm.render_if_dirty(&snap).kind, UiNodeKind::ErrorCard { .. }));
    let _ = fs::remove_file(&outside);
    let _ = fs::remove_dir_all(mod_dir.parent().unwrap());
}

#[test]
fn close_hook_runs_on_shutdown_and_caps_at_250ms() {
    let snap = OrbisHostSnapshot::default();
    let (ok_dir, mut ok_vm) = mount_js(
        "close-ok",
        "import { View, div } from 'orbis-ui'; import { setShared } from 'orbis'; export default class C extends View { render() { return div(); } close() { setShared('closed_cleanly', true); } }",
        &snap,
    );
    let _ = ok_vm.render_if_dirty(&snap);
    ok_vm.shutdown();
    assert!(ok_vm.drain_actions().contains(&ModActionRequest::SetShared { key: "closed_cleanly".into(), value: json!(true) }));

    let (hang_dir, mut hang_vm) = mount_js(
        "close-hang",
        "import { View, div } from 'orbis-ui'; export default class H extends View { render() { return div(); } close() { while (true) {} } }",
        &snap,
    );
    let _ = hang_vm.render_if_dirty(&snap);
    hang_vm.shutdown();
    let _ = fs::remove_dir_all(ok_dir.parent().unwrap());
    let _ = fs::remove_dir_all(hang_dir.parent().unwrap());
}
