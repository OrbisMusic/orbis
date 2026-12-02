//! Only the writer actor opens SQLite for writing; every other connection is a read-only one from `readers.rs`.
#![allow(clippy::unwrap_used)]

use std::path::{Path, PathBuf};

fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            sources(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// The file's code before its first test module; test-only files count as empty.
fn non_test_code(path: &Path) -> String {
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or_default();
    let in_tests_dir = path.components().any(|c| c.as_os_str() == "tests");
    if in_tests_dir || name == "tests.rs" || name == "testing.rs" || name.ends_with("_test.rs") || name.ends_with("_tests.rs") {
        return String::new();
    }
    let text = std::fs::read_to_string(path).unwrap();
    text.split("#[cfg(test)]").next().unwrap_or_default().to_owned()
}

#[test]
fn only_the_writer_opens_read_write() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut files = Vec::new();
    for krate in std::fs::read_dir(crates).unwrap().flatten() {
        let src = krate.path().join("src");
        if src.is_dir() {
            sources(&src, &mut files);
        }
    }
    assert!(files.len() > 100, "found the workspace sources");
    let mut offenders = Vec::new();
    for path in &files {
        let rel = path.strip_prefix(crates).unwrap().to_string_lossy().into_owned();
        let code = non_test_code(path);
        if code.contains("open_rw_connection(") && !matches!(rel.as_str(), "orbis-db/src/writer.rs" | "orbis-db/src/writer_ops.rs") {
            offenders.push(format!("{rel}: open_rw_connection"));
        }
        if code.contains("Connection::open") && !matches!(rel.as_str(), "orbis-db/src/writer_ops.rs" | "orbis-db/src/readers.rs") {
            offenders.push(format!("{rel}: Connection::open"));
        }
    }
    assert!(offenders.is_empty(), "SQLite opened outside the writer and the readers: {offenders:?}");
}
