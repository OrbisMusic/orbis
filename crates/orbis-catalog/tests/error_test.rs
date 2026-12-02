#![allow(clippy::unwrap_used)]
use orbis_catalog::{Error, validate_allowed_url};

#[test]
fn rejected_urls_say_why_in_the_old_words() {
    let err = |raw: &str| validate_allowed_url(raw).unwrap_err();
    assert!(matches!(err("not a url"), Error::InvalidUrl(_)));
    assert!(err("not a url").to_string().starts_with("invalid URL: "));
    assert!(matches!(err("http://archive.org/x.flac"), Error::DisallowedScheme(s) if s == "http"));
    assert!(matches!(err("https://user:pass@archive.org/x.flac"), Error::UrlCredentials));
    let host = err("https://evil.example.com/x.mp3");
    assert!(matches!(host, Error::DisallowedHost(_)));
    assert_eq!(host.to_string(), "disallowed catalog host: evil.example.com");
}
