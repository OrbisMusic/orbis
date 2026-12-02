//! Ratchet for AGENTS.md "files are at most 250 lines": the list of oversize files may only shrink.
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

fn files_over_limit() -> BTreeSet<String> {
    let root = repo_root();
    let mut files = Vec::new();
    rust_files(&root.join("crates"), &mut files);
    files
        .into_iter()
        .filter(|f| fs::read_to_string(f).is_ok_and(|s| s.lines().count() > MAX_LINES))
        .filter_map(|f| f.strip_prefix(&root).ok().map(|p| p.components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/")))
        .collect()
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
