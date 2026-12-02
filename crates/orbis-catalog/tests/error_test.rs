#![allow(clippy::unwrap_used)]
use axum::Router;
use axum::body::Body;
use axum::http::StatusCode;
use axum::routing::get;
use orbis_catalog::cache::{fetch_preview_with_client, fetch_thumb_with_client};
use orbis_catalog::providers::archive;
use orbis_catalog::{Error, ensure_tls_provider, read_body_bounded, validate_allowed_url};
use std::fs;
use std::io;
use tokio::io::AsyncWriteExt;
use tokio::net::TcpListener;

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

#[test]
fn corrupt_provider_json_is_a_json_error() {
    let err = archive::parse_search_json("{not json", false).unwrap_err();
    assert!(matches!(err, Error::Json(_)));
}

#[tokio::test]
async fn cache_and_body_error_variants_are_produced_by_public_api() {
    let app = Router::new()
        .route("/empty", get(|| async { (StatusCode::OK, Vec::<u8>::new()) }))
        .route("/not-found", get(|| async { StatusCode::NOT_FOUND }))
        .route("/sized", get(|| async { (StatusCode::OK, b"hello world".to_vec()) }))
        .route(
            "/stream",
            get(|| async {
                let s = futures_util::stream::iter([Ok::<_, io::Error>(b"hello world".to_vec())]);
                (StatusCode::OK, Body::from_stream(s))
            }),
        );
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    // Raw TCP server that sends Content-Length: 100 then drops the socket mid-body.
    let drop_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let drop_addr = drop_listener.local_addr().unwrap();
    tokio::spawn(async move {
        if let Ok((mut sock, _)) = drop_listener.accept().await {
            let _ = sock.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\n\r\nhi").await;
        }
    });

    let tmp = std::env::temp_dir().join(format!("orbis-cat-err-{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).unwrap();
    let not_a_dir = tmp.join("not-a-dir");
    fs::write(&not_a_dir, b"x").unwrap();

    ensure_tls_provider();
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let url = |path: &str| reqwest::Url::parse(&format!("http://{addr}{path}")).unwrap();

    let io_err = fetch_thumb_with_client(&client, url("/sized"), &not_a_dir.join("cache"), 1024, 4096).await.unwrap_err();
    assert!(matches!(io_err, Error::Io(_)), "expected Io, got {io_err:?}");

    let http_err = fetch_thumb_with_client(&client, url("/not-found"), &tmp.join("t1"), 1024, 4096).await.unwrap_err();
    assert!(matches!(http_err, Error::Http(ref e) if e.status() == Some(reqwest::StatusCode::NOT_FOUND)), "expected 404 Http, got {http_err:?}");

    let empty_prev = fetch_preview_with_client(&client, url("/empty"), "wav", &tmp.join("p1"), 1024, 4096).await.unwrap_err();
    assert!(matches!(empty_prev, Error::EmptyPreview), "expected EmptyPreview, got {empty_prev:?}");

    let empty_thumb = fetch_thumb_with_client(&client, url("/empty"), &tmp.join("t2"), 1024, 4096).await.unwrap_err();
    assert!(matches!(empty_thumb, Error::EmptyThumb), "expected EmptyThumb, got {empty_thumb:?}");

    let thumb_large = fetch_thumb_with_client(&client, url("/sized"), &tmp.join("t3"), 4, 4096).await.unwrap_err();
    assert!(matches!(thumb_large, Error::ThumbTooLarge), "expected ThumbTooLarge, got {thumb_large:?}");

    let thumb_grew = fetch_thumb_with_client(&client, url("/stream"), &tmp.join("t4"), 4, 4096).await.unwrap_err();
    assert!(matches!(thumb_grew, Error::ThumbGrewTooLarge), "expected ThumbGrewTooLarge, got {thumb_grew:?}");

    let resp_sized = client.get(url("/sized")).send().await.unwrap();
    let body_large = read_body_bounded(resp_sized, 4).await.unwrap_err();
    assert!(matches!(body_large, Error::ResponseTooLarge(4)), "expected ResponseTooLarge(4), got {body_large:?}");

    let resp_drop = client.get(format!("http://{drop_addr}/drop")).send().await.unwrap();
    let net_err = read_body_bounded(resp_drop, 1024).await.unwrap_err();
    assert!(matches!(net_err, Error::NetworkRead(_)), "expected NetworkRead, got {net_err:?}");

    let _ = fs::remove_dir_all(&tmp);
}
