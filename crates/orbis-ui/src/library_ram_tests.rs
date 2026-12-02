//! Guards the step that made the UI's RAM independent of the library's size: no copy of the whole library, no index
//! over it and no whole-catalog read may come back. Std only: it reads the crate's sources.

use std::path::{Path, PathBuf};

/// Every non-test source file under `dir`: `*_tests.rs`, `tests.rs` and files under a `tests` folder are skipped.
fn crate_sources(dir: &Path, out: &mut Vec<(PathBuf, String)>) {
    for entry in std::fs::read_dir(dir).expect("read the source dir").flatten() {
        let path = entry.path();
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or_default().to_owned();
        if path.is_dir() {
            if name != "tests" {
                crate_sources(&path, out);
            }
        } else if name.ends_with(".rs") && !name.ends_with("_tests.rs") && name != "tests.rs" {
            out.push((path.clone(), std::fs::read_to_string(&path).expect("read a source file")));
        }
    }
}

/// `word` appears with no identifier character right after it (`app.tracks` but not `app.tracks_view`).
fn has_word(src: &str, word: &str) -> bool {
    src.match_indices(word).any(|(at, _)| src[at + word.len()..].chars().next().is_none_or(|c| !(c.is_alphanumeric() || c == '_')))
}

#[test]
fn no_whole_library_structures() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    crate_sources(&root, &mut files);
    assert!(files.len() > 100, "the walk found the sources");
    for (path, src) in &files {
        let path = path.display();
        // C15b: the display columns are the writer's, and no per-track map of the whole catalog is read.
        let banned = ["app.tracks", "track_index", "load_catalog", "Arc<Vec<Track>>", "display_candidates", "track_added_and_year", "load_measured_tempo_key"];
        for banned in banned {
            assert!(!has_word(src, banned), "{path} still holds the whole library: {banned}");
        }
    }
    // The app's state holds no list of tracks at all.
    for (path, src) in files.iter().filter(|(p, _)| p.starts_with(root.join("state"))) {
        assert!(!src.contains("Vec<Track>"), "{} holds a list of tracks", path.display());
    }
}

#[test]
fn has_word_stops_at_identifier_characters() {
    assert!(has_word("let n = app.tracks.len();", "app.tracks"));
    assert!(has_word("app.tracks", "app.tracks"));
    assert!(!has_word("app.tracks_view.sort_col", "app.tracks"));
}
