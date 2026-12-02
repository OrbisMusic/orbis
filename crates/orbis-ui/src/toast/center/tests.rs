use super::*;

#[test]
fn ago_buckets() {
    assert_eq!(ago(LocaleId::En, 5), "Just now");
    assert_eq!(ago(LocaleId::En, 125), "2m ago");
    assert_eq!(ago(LocaleId::En, 7200), "2h ago");
    assert_eq!(ago(LocaleId::En, 200_000), "2d ago");
}
