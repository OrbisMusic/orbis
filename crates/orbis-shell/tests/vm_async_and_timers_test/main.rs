#![allow(clippy::unwrap_used)]

use orbis_deck::{ModManifest, OrbisHome};
use orbis_shell::{ModActionRequest, ModVmInstance, ModVmServices, OrbisHostSnapshot, UiNodeKind, UiNodeSpec};
use serde_json::json;
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

mod async_io;

static SEQ: AtomicU64 = AtomicU64::new(0);

fn fresh_home(tag: &str) -> (PathBuf, OrbisHome) {
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("orbis-vma-{tag}-{}-{n}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    (dir.clone(), OrbisHome::open(dir).expect("open home"))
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
fn timers_spawn_storage_shared_and_overlay_actions_work() {
    let (root, home) = fresh_home("timers");
    let mod_dir = home.paths().mods.join("timer-mod");
    fs::create_dir_all(&mod_dir).unwrap();
    fs::write(
        mod_dir.join("main.js"),
        r#"
import { View, v_flex, text, button } from "orbis-ui";
import { localStorage, shared, setShared, openOverlay, closeOverlay, notify, tracks, albums } from "orbis";
export default class T extends View {
  init(p, cx) {
    this.ticks = Number(localStorage.getItem("saved") || "0");
    this.afterFired = false;
    cx.timer.after(20, () => { this.afterFired = true; cx.notify(); });
    this.tEvery = cx.timer.every(25, () => {
      this.ticks += 1; localStorage.setItem("saved", String(this.ticks));
      if (this.ticks >= 2) cx.timer.cancel(this.tEvery);
      cx.notify();
    });
    cx.spawn(async () => { await Promise.resolve(); setShared("spawned", true); });
  }
  render() {
    const tr = tracks({ query: "kind", likedOnly: true, limit: 1 });
    const al = albums({ artist: "miles", limit: 1 });
    return v_flex().children([
      text(`ticks:${this.ticks}|after:${this.afterFired}`),
      text(`sh:${shared("k") || ""}|t:${tr.length}|a:${al.length}`),
      button("Act").on_click(() => {
        openOverlay("dlg", { id: 1 }); closeOverlay("dlg"); notify({ title: "Hi", level: "success" });
      }),
    ]);
  }
}
"#,
    )
    .unwrap();
    let manifest = ModManifest { name: "timer-mod".into(), ..Default::default() };
    let snap = OrbisHostSnapshot {
        tracks: vec![json!({ "title": "Kind of Blue", "artist": "Miles", "liked": true })],
        albums: vec![json!({ "title": "Blue", "artist": "Miles Davis" })],
        shared: BTreeMap::from([("k".into(), json!("ok"))]),
        ..Default::default()
    };
    let svc = ModVmServices { home: Some(home.clone()), ..Default::default() };
    let mut vm = ModVmInstance::mount_with_services(&mod_dir, manifest.clone(), json!({}), false, &snap, svc.clone()).expect("mount");
    assert!(vm.drain_actions().contains(&ModActionRequest::SetShared { key: "spawned".into(), value: json!(true) }));
    assert_eq!(find_text(vm.render_if_dirty(&snap), "sh:"), Some("sh:ok|t:1|a:1"));
    assert_eq!(vm.active_timer_count(), 2);

    let now = Instant::now() + Duration::from_millis(30);
    let _ = vm.tick_timers(now);
    let _ = vm.tick_timers(now + Duration::from_millis(30));
    assert_eq!(vm.active_timer_count(), 0);
    let t2 = vm.render_if_dirty(&snap).clone();
    assert_eq!(find_text(&t2, "ticks:"), Some("ticks:2|after:true"));

    let acts = vm.dispatch_event(t2.children[2].events.click.unwrap(), json!({}));
    assert!(acts.contains(&ModActionRequest::OpenOverlay { mod_name: "dlg".into(), props: json!({"id": 1}) }));
    assert!(acts.contains(&ModActionRequest::CloseOverlay { id: Some("dlg".into()) }));
    assert!(acts.contains(&ModActionRequest::Notify { title: "Hi".into(), body: None, level: "success".into() }));
    vm.shutdown();

    let mut chk_vm = ModVmInstance::mount_with_services(&mod_dir, manifest, json!({}), true, &snap, svc).expect("mount");
    let _ = chk_vm.tick_timers(Instant::now() + Duration::from_millis(30));
    chk_vm.shutdown();
    drop(vm); // localStorage is saved on a background thread; dropping waits for it.
    let disk = fs::read_to_string(home.paths().data.join("timer-mod.json")).unwrap();
    assert!(disk.contains(r#""saved": "2""#));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn command_floods_and_huge_trees_are_bounded() {
    let (root, home) = fresh_home("flood");
    let mod_dir = home.paths().mods.join("flood-mod");
    fs::create_dir_all(&mod_dir).unwrap();
    fs::write(
        mod_dir.join("main.js"),
        r#"
import { View, v_flex, text } from "orbis-ui";
import { run } from "orbis";
export default class F extends View {
  init() { for (let i = 0; i < 10000; i++) run("app.zoom_in"); }
  render() { return v_flex().children(Array.from({ length: 5000 }, () => text("x"))); }
}
"#,
    )
    .unwrap();
    let manifest = ModManifest { name: "flood-mod".into(), ..Default::default() };
    let snap = OrbisHostSnapshot::default();
    let svc = ModVmServices { home: Some(home.clone()), ..Default::default() };
    let mut vm = ModVmInstance::mount_with_services(&mod_dir, manifest, json!({}), false, &snap, svc).expect("mount");
    let queued = vm.drain_actions().len();
    assert!((1..=64).contains(&queued), "queued {queued} actions");
    let _ = vm.render_if_dirty(&snap);
    assert!(vm.is_tripped(), "a 5000-node tree must be refused");
    vm.shutdown();
    let _ = fs::remove_dir_all(&root);
}

fn mount_js(tag: &str, js: &str) -> (PathBuf, ModVmInstance) {
    let (root, home) = fresh_home(tag);
    let mod_dir = home.paths().mods.join(tag);
    fs::create_dir_all(&mod_dir).unwrap();
    fs::write(mod_dir.join("main.js"), js).unwrap();
    let manifest = ModManifest { name: tag.into(), ..Default::default() };
    let svc = ModVmServices { home: Some(home), ..Default::default() };
    let vm = ModVmInstance::mount_with_services(&mod_dir, manifest, json!({}), false, &OrbisHostSnapshot::default(), svc).expect("mount");
    (root, vm)
}

#[test]
fn sustained_cpu_under_per_entry_budget_still_trips() {
    // Each timer tick burns ~10ms (under the 16ms per-entry budget) but back-to-back ticks are ~100% CPU.
    let (root, mut vm) = mount_js(
        "cpu-hog",
        r#"import { View, text } from "orbis-ui";
export default class H extends View {
  init(_p, cx) { cx.timer.every(1, () => { const t = Date.now(); while (Date.now() - t < 10) {} }); }
  render() { return text("hog"); }
}"#,
    );
    assert!(!vm.is_tripped(), "{:?}", vm.error_message());
    let mut ticks = 0;
    while !vm.is_tripped() && ticks < 200 {
        let _ = vm.tick_timers(Instant::now() + Duration::from_secs(1));
        ticks += 1;
    }
    assert!(vm.is_tripped(), "never tripped after {ticks} ticks");
    assert!(vm.error_message().unwrap().contains("CPU budget"), "{:?}", vm.error_message());
    assert!(ticks > 10, "tripped too early ({ticks} ticks)");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn set_shared_drops_oversized_values() {
    let (root, mut vm) = mount_js(
        "big-shared",
        r#"import { View, text } from "orbis-ui";
import { setShared } from "orbis";
export default class B extends View {
  init() { setShared("small", 1); setShared("big", "x".repeat(70000)); }
  render() { return text("b"); }
}"#,
    );
    let acts = vm.drain_actions();
    assert!(acts.contains(&ModActionRequest::SetShared { key: "small".into(), value: json!(1) }));
    assert!(!acts.iter().any(|a| matches!(a, ModActionRequest::SetShared { key, .. } if key == "big")));
    let _ = fs::remove_dir_all(&root);
}
