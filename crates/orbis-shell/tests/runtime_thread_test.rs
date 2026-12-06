#![allow(clippy::unwrap_used)]

use orbis_deck::{OrbisHome, UserSettings};
use orbis_shell::{ModMountSpec, OrbisHostSnapshot, ShellReply, ShellRequest, ShellThread, UiNodeKind, UiNodeSpec};
use serde_json::json;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::ThreadId;
use std::time::{Duration, Instant};

static SEQ: AtomicU64 = AtomicU64::new(0);

fn home_with_mod(tag: &str, main_js: &str) -> (PathBuf, OrbisHome) {
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let root = std::env::temp_dir().join(format!("orbis-thread-{tag}-{}-{n}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let home = OrbisHome::open(root.clone()).unwrap();
    let dir = home.paths().mods.join("m");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("mod.json"), r#"{"name":"m"}"#).unwrap();
    fs::write(dir.join("main.js"), main_js).unwrap();
    (root, home)
}

fn mount(t: &ShellThread) {
    t.send(ShellRequest::Mounts(vec![ModMountSpec { mount_key: "k".into(), mod_name: "m".into(), props: json!({}) }]));
}

fn text_of(node: &UiNodeSpec) -> Option<&str> {
    if let UiNodeKind::Text { value } = &node.kind {
        return Some(value);
    }
    node.children.iter().find_map(text_of)
}

/// Drains replies until a tree of mount `k` matches `pred`.
fn wait_tree(t: &ShellThread, pred: impl Fn(&UiNodeSpec, Option<&str>) -> bool) -> (Arc<UiNodeSpec>, Option<String>) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        for reply in t.drain() {
            if let ShellReply::Tree { mount_key, tree, error } = reply
                && mount_key == "k"
                && pred(&tree, error.as_deref())
            {
                return (tree, error);
            }
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    panic!("no matching tree");
}

const COUNTER: &str = "import { View, text } from 'orbis-ui'; import { playback } from 'orbis'; \
    export default class C extends View { init() { this.renders = 0; } \
    render() { this.renders += 1; return text(`r:${this.renders}:${playback()?.elapsed ?? -1}`); } }";

#[test]
#[allow(clippy::type_complexity)]
fn render_runs_off_the_caller_thread() {
    let (root, home) = home_with_mod("off", COUNTER);
    let woke_on: Arc<Mutex<Option<(ThreadId, Option<String>)>>> = Arc::default();
    let seen = Arc::clone(&woke_on);
    let t = ShellThread::spawn(home, UserSettings::default(), move || {
        let me = std::thread::current();
        *seen.lock().unwrap() = Some((me.id(), me.name().map(str::to_owned)));
    })
    .unwrap();
    mount(&t);
    let (tree, _) = wait_tree(&t, |_, _| true);
    assert!(text_of(&tree).unwrap().starts_with("r:1"));
    let (id, name) = woke_on.lock().unwrap().clone().unwrap();
    assert_ne!(id, std::thread::current().id());
    assert_eq!(name.as_deref(), Some("orbis-shell"));
    drop(t);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn render_requests_coalesce_and_the_latest_snapshot_wins() {
    let (root, home) = home_with_mod("coalesce", COUNTER);
    let t = ShellThread::spawn(home, UserSettings::default(), || {}).unwrap();
    mount(&t);
    for n in 1..=100_u64 {
        t.send(ShellRequest::Snapshot(Arc::new(OrbisHostSnapshot { revision: n, playback: json!({ "elapsed": n }), ..OrbisHostSnapshot::default() })));
    }
    let (tree, _) = wait_tree(&t, |tree, _| text_of(tree).is_some_and(|s| s.ends_with(":100")));
    let renders: u32 = text_of(&tree).unwrap().split(':').nth(1).unwrap().parse().unwrap();
    assert!(renders < 50, "100 queued snapshots rendered {renders} times");
    drop(t);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_stuck_render_never_blocks_the_ui_side_and_becomes_an_error_card() {
    let stuck = "import { View } from 'orbis-ui'; export default class S extends View { render() { while (true) {} } }";
    let (root, home) = home_with_mod("stuck", stuck);
    let t = ShellThread::spawn(home, UserSettings::default(), || {}).unwrap();
    let started = Instant::now();
    mount(&t);
    for _ in 0..10 {
        t.send(ShellRequest::Event { mount_key: "k".into(), handler: 1, payload: json!({}) });
        let _ = t.drain().count();
    }
    assert!(started.elapsed() < Duration::from_millis(500), "the UI side waited on QuickJS");
    let (tree, error) = wait_tree(&t, |_, _| true);
    assert!(matches!(tree.kind, UiNodeKind::ErrorCard { .. }));
    assert!(error.is_some());
    drop(t);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn the_thread_exits_when_the_channel_closes() {
    let (root, home) = home_with_mod("exit", COUNTER);
    let wakes = Arc::new(AtomicU64::new(0));
    let counted = Arc::clone(&wakes);
    let t = ShellThread::spawn(home, UserSettings::default(), move || {
        counted.fetch_add(1, Ordering::Relaxed);
    })
    .unwrap();
    mount(&t);
    let _ = wait_tree(&t, |_, _| true);
    let started = Instant::now();
    // Drop closes the request channel and joins the thread: returning at all proves it exited.
    drop(t);
    assert!(started.elapsed() < Duration::from_secs(1));
    let after = wakes.load(Ordering::Relaxed);
    std::thread::sleep(Duration::from_millis(50));
    assert_eq!(wakes.load(Ordering::Relaxed), after);
    let _ = fs::remove_dir_all(&root);
}
