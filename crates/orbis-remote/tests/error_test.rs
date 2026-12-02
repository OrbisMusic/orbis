#![allow(clippy::unwrap_used)]
use orbis_control::TokioRuntimeHost;
use orbis_remote::{Error, RemoteCoreClient, generate_self_signed_tls_with_fp, load_or_create_persistent_tls};

#[test]
fn a_non_websocket_url_is_refused_with_its_text() {
    let rt = TokioRuntimeHost::start().unwrap();
    let err = RemoteCoreClient::connect(&rt, "https://host:47675/ws", "tok").err().unwrap();
    assert!(matches!(err, Error::BadWsUrl));
    assert_eq!(err.to_string(), "remote WebSocket URL must start with wss:// or ws://");
}

#[test]
fn a_tls_dir_that_is_a_file_is_an_io_error() {
    let file = std::env::temp_dir().join(format!("orbis-remote-err-{}", std::process::id()));
    std::fs::write(&file, b"x").unwrap();
    assert!(matches!(load_or_create_persistent_tls(&file, vec!["localhost".into()]), Err(Error::Io(_))));
    let _ = std::fs::remove_file(&file);
}

#[test]
fn a_non_ascii_san_is_a_certificate_error() {
    assert!(matches!(generate_self_signed_tls_with_fp(vec!["ü.local".into()]), Err(Error::Cert(_))));
}
