#![allow(clippy::unwrap_used)]

use orbis_deck::{OrbisHome, UserSettings};
use orbis_shell::{MAX_LIVE_VMS, ModMountSpec, ShellReply, ShellRequest, ShellThread, UiNodeKind, UiNodeSpec};
use serde_json::json;
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

static SEQ: AtomicU64 = AtomicU64::new(0);

fn home_with_mod(tag: &str, main_js: &str) -> (PathBuf, OrbisHome) {
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let root = std::env::temp_dir().join(format!("orbis-budget-{tag}-{}-{n}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let home = OrbisHome::open(root.clone()).unwrap();
    let dir = home.paths().mods.join("m");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("mod.json"), r#"{"name":"m"}"#).unwrap();
    fs::write(dir.join("main.js"), main_js).unwrap();
    (root, home)
}

fn mount_n(t: &ShellThread, n: usize) {
    let specs = (0..n).map(|i| ModMountSpec { mount_key: format!("k{i}"), mod_name: "m".into(), props: json!({}) }).collect();
    t.send(ShellRequest::Mounts(specs));
}

fn text_of(node: &UiNodeSpec) -> Option<&str> {
    if let UiNodeKind::Text { value } = &node.kind {
        return Some(value);
    }
    node.children.iter().find_map(text_of)
}

/// Collects the latest `(tree, error)` per mount until `done` accepts the map or 5 s pass.
fn collect(t: &ShellThread, done: impl Fn(&HashMap<String, (Arc<UiNodeSpec>, Option<String>)>) -> bool) -> HashMap<String, (Arc<UiNodeSpec>, Option<String>)> {
    let mut latest = HashMap::new();
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline && !done(&latest) {
        for reply in t.drain() {
            if let ShellReply::Tree { mount_key, tree, error } = reply {
                latest.insert(mount_key, (tree, error));
            }
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    latest
}

const PLAIN: &str = "import { View, text } from 'orbis-ui'; export default class P extends View { render() { return text('ok'); } }";

#[test]
fn a_ninth_live_mod_is_refused_with_an_error_card() {
    let (root, home) = home_with_mod("count", PLAIN);
    let t = ShellThread::spawn(home, UserSettings::default(), || {}).unwrap();
    mount_n(&t, MAX_LIVE_VMS + 1);
    let all = collect(&t, |m| m.len() == MAX_LIVE_VMS + 1);
    let refused: Vec<_> = all.values().filter(|(_, e)| e.as_deref().is_some_and(|e| e.contains("too many mods"))).collect();
    assert_eq!(refused.len(), 1);
    assert!(matches!(refused[0].0.kind, UiNodeKind::ErrorCard { .. }));
    assert_eq!(all.values().filter(|(tree, e)| e.is_none() && text_of(tree) == Some("ok")).count(), MAX_LIVE_VMS);
    drop(t);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn the_total_heap_budget_trips_the_largest_vm() {
    // Five VMs of ~30 MiB each (under the 32 MiB per-VM cap) exceed 128 MiB together.
    let fat = "import { View, text } from 'orbis-ui'; export default class F extends View { init() { this.buf = new Uint8Array(30 * 1024 * 1024).fill(1); } render() { return text('fat'); } }";
    let (root, home) = home_with_mod("heap", fat);
    let t = ShellThread::spawn(home, UserSettings::default(), || {}).unwrap();
    mount_n(&t, 5);
    let all = collect(&t, |m| m.values().any(|(_, e)| e.as_deref().is_some_and(|e| e.contains("memory budget") || e.contains("too many mods"))));
    assert!(all.values().any(|(_, e)| e.is_some()), "no VM was stopped for exceeding the total heap");
    drop(t);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_timer_fires_at_its_deadline_without_polling() {
    let timer = "import { View, text } from 'orbis-ui'; export default class T extends View { \
        init(p, cx) { this.done = false; cx.timer.after(150, () => { this.done = true; cx.notify(); }); } \
        render() { return text(this.done ? 'fired' : 'waiting'); } }";
    let (root, home) = home_with_mod("deadline", timer);
    let t = ShellThread::spawn(home, UserSettings::default(), || {}).unwrap();
    mount_n(&t, 1);
    let first = collect(&t, |m| m.contains_key("k0"));
    assert_eq!(text_of(&first["k0"].0), Some("waiting"));
    let started = Instant::now();
    let fired = collect(&t, |m| m.get("k0").is_some_and(|(tree, _)| text_of(tree) == Some("fired")));
    let waited = started.elapsed();
    assert_eq!(text_of(&fired["k0"].0), Some("fired"));
    assert!(waited < Duration::from_millis(600), "timer fired {waited:?} after mount, expected near 150 ms");
    drop(t);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn an_idle_shell_thread_sends_nothing_after_the_last_timer() {
    let timer = "import { View, text } from 'orbis-ui'; export default class T extends View { \
        init(p, cx) { cx.timer.after(20, () => cx.notify()); } render() { return text('t'); } }";
    let (root, home) = home_with_mod("idle", timer);
    let wakes = Arc::new(AtomicU64::new(0));
    let counted = Arc::clone(&wakes);
    let t = ShellThread::spawn(home, UserSettings::default(), move || {
        counted.fetch_add(1, Ordering::Relaxed);
    })
    .unwrap();
    mount_n(&t, 1);
    std::thread::sleep(Duration::from_millis(200));
    let settled = wakes.load(Ordering::Relaxed);
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(wakes.load(Ordering::Relaxed), settled);
    drop(t);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_busy_mod_cannot_exceed_the_shell_cpu_cap() {
    // Each render burns ~10 ms; 25 snapshots in a row would need 250+ ms, so the window must defer later renders
    // while the UI side keeps sending without waiting.
    let burn = "import { View, text } from 'orbis-ui'; export default class B extends View { render() { const e = Date.now() + 10; while (Date.now() < e) {} return text('b'); } }";
    let (root, home) = home_with_mod("cpu", burn);
    let t = ShellThread::spawn(home, UserSettings::default(), || {}).unwrap();
    mount_n(&t, 1);
    let started = Instant::now();
    for rev in 1..=50_u64 {
        t.send(ShellRequest::Snapshot(Arc::new(orbis_shell::OrbisHostSnapshot { revision: rev, ..Default::default() })));
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(started.elapsed() < Duration::from_secs(3), "the UI side was blocked by the CPU cap");
    drop(t);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn two_timer_burning_mods_cannot_exceed_the_shell_cpu_cap() {
    let burn = "import { View, text } from 'orbis-ui'; import { setShared } from 'orbis'; \
        export default class T extends View { \
        init(p, cx) { cx.timer.every(30, () => { const e = Date.now() + 14; while (Date.now() < e) {} setShared('tick', 1); }); } \
        render() { return text('t'); } }";
    let (root, home) = home_with_mod("timer_cpu", burn);
    let t = ShellThread::spawn(home, UserSettings::default(), || {}).unwrap();
    mount_n(&t, 2);
    let _ = collect(&t, |m| m.len() == 2);
    let until = Instant::now() + Duration::from_millis(900);
    let mut fires = 0_usize;
    while Instant::now() < until {
        for reply in t.drain() {
            if let ShellReply::Actions(a) = reply {
                fires += a.len();
            }
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(fires <= 32, "throttled 25% CPU cap should allow ~18 fires/s, got {fires}");
    drop(t);
    let _ = fs::remove_dir_all(&root);
}
