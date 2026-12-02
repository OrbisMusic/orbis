use super::is_mbid;

#[test]
fn mbid_shape_is_checked() {
    assert!(is_mbid("f5093c06-23e3-404f-aeaa-40f72885ee3a"));
    assert!(!is_mbid("abc"));
    assert!(!is_mbid("f5093c06-23e3-404f-aeaa/40f72885ee3a"));
    assert!(!is_mbid("f5093c0623e3-404f-aeaa-40f72885-ee3a"), "dashes in the wrong places");
    assert!(!is_mbid("F5093C06-23E3-404F-AEAA-40F72885EE3A"), "callers lowercase first");
}
