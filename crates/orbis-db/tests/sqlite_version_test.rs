#[test]
fn bundled_sqlite_has_rustsec_2026_0459_fix() {
    assert!(rusqlite::version_number() >= 3_054_000, "{}", rusqlite::version());
}
