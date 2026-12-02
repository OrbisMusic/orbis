//! Rule R24: `orbis-ui` reaches the engine only through `orbis-control`, `orbis-types` and the deck/shell/protocol crates.
#![allow(clippy::unwrap_used)]

use std::path::Path;

const FORBIDDEN: &[&str] = &["orbis-audio", "orbis-audio-mac", "orbis-decoder", "orbis-dsp", "orbis-db", "orbis-library", "orbis-search", "orbis-analysis"];

#[test]
fn ui_never_depends_on_audio_or_library_crates() {
    let manifest = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml")).unwrap();
    // Only `[dependencies]` and its target-specific variants; dev-dependencies are not shipped.
    let mut in_deps = false;
    for line in manifest.lines().map(str::trim) {
        if line.starts_with('[') {
            in_deps = line == "[dependencies]" || (line.starts_with("[target.") && line.ends_with(".dependencies]"));
            continue;
        }
        let name = line.split(['=', ' ']).next().unwrap_or_default();
        assert!(!(in_deps && FORBIDDEN.contains(&name)), "orbis-ui must not depend on {name}");
    }
}

/// Nor through `orbis-control`: it re-exports none of them.
#[test]
fn ui_never_reaches_engine_crates_through_control() {
    let banned: Vec<String> = ["db", "audio", "library", "dsp", "analysis"].iter().map(|m| format!("orbis_control::{m}::")).collect();
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut offenders = Vec::new();
    for dir in ["src", "tests"] {
        scan(&root.join(dir), &banned, &mut offenders);
    }
    assert!(offenders.is_empty(), "engine crates reached through orbis-control in: {offenders:?}");
}

fn scan(dir: &Path, banned: &[String], offenders: &mut Vec<String>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            scan(&path, banned, offenders);
        } else if path.extension().is_some_and(|e| e == "rs") && path.file_name().is_some_and(|n| n != "ui_dependencies_test.rs") {
            let text = std::fs::read_to_string(&path).unwrap();
            if banned.iter().any(|b| text.contains(b.as_str())) {
                offenders.push(path.display().to_string());
            }
        }
    }
}
