//! The UI thread never waits on the core (AGENTS.md, Threads): every blocking call in `src/` is listed here, with the
//! reason it may block. Commands go through `CoreAudioFacade::dispatch` / `request` instead.
#![allow(clippy::unwrap_used)]

use std::collections::BTreeMap;
use std::path::Path;

const PATTERNS: [&str; 3] = ["send_blocking(", "recv_blocking(", "block_on("];

/// (file under `src/`, pattern, count).
const ALLOWED: &[(&str, &str, usize)] = &[
    // The first snapshot, taken before the window exists.
    ("core_facade.rs", "send_blocking(", 1),
    // Quitting: plugin state and the queue must reach disk before the process ends.
    ("nav_state/session_ops.rs", "send_blocking(", 2),
    // Store writes wait for the writer (the UI's own SQLite path; moves off the UI thread with the store work).
    ("state/store_sink.rs", "send_blocking(", 1),
    // Worker threads, not the UI thread.
    ("remote_bridge.rs", "block_on(", 1),
    ("remote_bridge.rs", "send_blocking(", 1),
    ("remote_bridge/server.rs", "send_blocking(", 3),
    ("ui_socket.rs", "recv_blocking(", 1),
    ("ui_socket.rs", "send_blocking(", 1),
    ("update_actions.rs", "block_on(", 2),
    ("visualizer/presets.rs", "block_on(", 1),
    ("voice_actions.rs", "block_on(", 1),
    ("voice_actions.rs", "send_blocking(", 1),
];

fn scan(dir: &Path, root: &Path, found: &mut BTreeMap<(String, &'static str), usize>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            scan(&path, root, found);
        } else if path.extension().is_some_and(|e| e == "rs") {
            let text = std::fs::read_to_string(&path).unwrap();
            let rel = path.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/");
            for pat in PATTERNS {
                let n = text.matches(pat).count();
                if n > 0 {
                    found.insert((rel.clone(), pat), n);
                }
            }
        }
    }
}

#[test]
fn no_blocking_core_calls_outside_allowed_files() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut found = BTreeMap::new();
    scan(&root, &root, &mut found);
    let allowed: BTreeMap<(String, &str), usize> = ALLOWED.iter().map(|&(file, pat, n)| ((file.to_string(), pat), n)).collect();
    assert_eq!(found, allowed, "a blocking call changed in orbis-ui/src: the UI thread must not wait on the core");
}
