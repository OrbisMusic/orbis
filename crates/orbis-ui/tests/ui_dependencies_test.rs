//! Rule R24: `orbis-ui` reaches the engine only through `orbis-control`, `orbis-types` and the deck/shell/protocol crates.
#![allow(clippy::unwrap_used)]

const FORBIDDEN: &[&str] =
    &["orbis-audio", "orbis-audio-mac", "orbis-decoder", "orbis-dsp", "orbis-db", "orbis-library", "orbis-search", "orbis-analysis"];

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
