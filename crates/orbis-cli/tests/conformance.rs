//! Ratchet for AGENTS.md "files are at most 250 lines": the list of oversize files may only shrink.
//! Ratchet for targeted rendering (D6): raw app notifies, which redraw every view, may only shrink.
//!
//! Regenerate with `ORBIS_WRITE_OVERSIZE=1 cargo test -p orbis-cli --test conformance`.
#![allow(clippy::unwrap_used)]

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

const MAX_LINES: usize = 250;
const LIST: &str = ".github/conformance/oversize.txt";

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if path.file_name().is_some_and(|n| n == "target") {
                continue;
            }
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// `path` relative to the repo root, with `/` separators.
fn rel(root: &Path, path: &Path) -> Option<String> {
    path.strip_prefix(root).ok().map(|p| p.components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/"))
}

fn files_over_limit() -> BTreeSet<String> {
    let root = repo_root();
    let mut files = Vec::new();
    rust_files(&root.join("crates"), &mut files);
    files.into_iter().filter(|f| fs::read_to_string(f).is_ok_and(|s| s.lines().count() > MAX_LINES)).filter_map(|f| rel(&root, &f)).collect()
}

fn listed() -> BTreeSet<String> {
    fs::read_to_string(repo_root().join(LIST)).unwrap_or_default().lines().filter(|l| !l.trim().is_empty()).map(str::to_owned).collect()
}

#[test]
fn oversize_files_only_shrink() {
    let over = files_over_limit();
    if std::env::var_os("ORBIS_WRITE_OVERSIZE").is_some() {
        let text: String = over.iter().map(|f| format!("{f}\n")).collect();
        fs::write(repo_root().join(LIST), text).expect("write the oversize list");
        return;
    }
    let listed = listed();
    let new: Vec<_> = over.difference(&listed).collect();
    let stale: Vec<_> = listed.difference(&over).collect();
    assert!(new.is_empty(), "files over {MAX_LINES} lines not in {LIST}: {new:?}");
    assert!(stale.is_empty(), "remove from {LIST} (now <= {MAX_LINES} lines or gone): {stale:?}");
}

/// Raw `cx.notify()` calls on the app root: each redraws every view (D6-R2). Only lowers; D6.9 ends at `allow_all.txt`.
/// Recounted 2026-12-02: exact count is 317 (6993bd5 landed before b40aa7d).
const MAX_RAW_APP_NOTIFY: usize = 317;
/// Code whose `cx.notify()` notifies another entity than the app root.
const OTHER_ENTITIES: [&str; 4] =
    ["crates/orbis-ui/src/desktop_widgets/", "crates/orbis-ui/src/spotlight/view", "crates/orbis-ui/src/region_views/", "crates/orbis-ui/src/tooltip.rs"];

/// `(path, source)` of every orbis-ui source file.
fn ui_sources() -> Vec<(String, String)> {
    let root = repo_root();
    let mut files = Vec::new();
    rust_files(&root.join("crates/orbis-ui/src"), &mut files);
    files.iter().filter_map(|f| Some((rel(&root, f)?, fs::read_to_string(f).ok()?))).collect()
}

/// The non-comment lines before a file's inline `#[cfg(test)] mod … {` block.
fn code_lines(src: &str) -> impl Iterator<Item = &str> {
    let lines: Vec<&str> = src.lines().collect();
    let opens_test_mod = |i: usize| {
        lines[i].trim() == "#[cfg(test)]"
            && lines[i + 1..].iter().map(|l| l.trim()).find(|l| !l.starts_with("#[")).is_some_and(|l| l.starts_with("mod ") && l.ends_with('{'))
    };
    let end = (0..lines.len()).find(|&i| opens_test_mod(i)).unwrap_or(lines.len());
    lines.into_iter().take(end).filter(|l| !l.trim_start().starts_with("//"))
}

fn is_test_file(path: &str) -> bool {
    path.split('/').any(|c| {
        let stem = c.trim_end_matches(".rs");
        stem.ends_with("tests") || stem == "test_boot"
    })
}

#[test]
fn raw_app_notify_count_only_shrinks() {
    let count: usize = ui_sources()
        .iter()
        .filter(|(path, _)| !is_test_file(path) && !OTHER_ENTITIES.iter().any(|p| path.starts_with(p)))
        .map(|(_, src)| code_lines(src).map(|l| l.matches("cx.notify()").count()).sum::<usize>())
        .sum();
    assert!(count <= MAX_RAW_APP_NOTIFY, "{count} raw app notifies (max {MAX_RAW_APP_NOTIFY}): name what changed with `invalidate(Dirty::…)`");
}

#[test]
fn no_window_refresh_in_ui() {
    // `cover/cache.rs` forces one uncached frame before dropping evicted GPU textures from the atlas.
    let hits: Vec<_> = ui_sources()
        .into_iter()
        .filter(|(path, src)| path != "crates/orbis-ui/src/cover/cache.rs" && code_lines(src).any(|l| l.contains("window.refresh()")))
        .map(|(path, _)| path)
        .collect();
    assert!(hits.is_empty(), "`window.refresh()` redraws every cached view; notify the owner view instead: {hits:?}");
}
