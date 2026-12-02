#![allow(clippy::unwrap_used)]
//! The core keeps no copy of the library: it reads tracks from the catalog on demand (C6a).

#[test]
fn core_struct_has_no_library_vec() {
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/core_bus.rs")).unwrap();
    let start = src.find("pub struct OrbisCore {").unwrap();
    let fields = &src[start..start + src[start..].find("\n}\n").unwrap()];
    for held in ["Vec<Track>", "HashMap<String, usize>"] {
        assert!(!fields.contains(held), "OrbisCore holds `{held}`");
    }
    assert!(!src.contains("track_index"), "core_bus.rs indexes a library copy");
}
