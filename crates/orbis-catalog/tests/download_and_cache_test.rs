#![allow(clippy::unwrap_used)]
use axum::Router;
use axum::body::Body;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::IntoResponse;
use axum::routing::get;
use orbis_catalog::cache::{fetch_preview_with_client, prune_cache_dir};
use orbis_catalog::downloader::{CatalogDownloader, DownloadRequest, TransferTarget};
use orbis_catalog::security::shared_client;
use orbis_catalog::{AudioFormat, OnlineLicense, TransferEvent};
use std::fs;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tokio::net::TcpListener;

fn build_silent_wav(frames: usize) -> Vec<u8> {
    let sr: u32 = 44_100;
    let data_bytes = (frames * 4) as u32;
    let mut b = Vec::with_capacity(44 + data_bytes as usize);
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + data_bytes).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16_u32.to_le_bytes());
    b.extend_from_slice(&1_u16.to_le_bytes());
    b.extend_from_slice(&2_u16.to_le_bytes());
    b.extend_from_slice(&sr.to_le_bytes());
    b.extend_from_slice(&(sr * 4).to_le_bytes());
    b.extend_from_slice(&4_u16.to_le_bytes());
    b.extend_from_slice(&16_u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&data_bytes.to_le_bytes());
    b.resize(44 + data_bytes as usize, 0);
    b
}

async fn spawn_mock_server(wav: Vec<u8>) -> std::net::SocketAddr {
    let wav_arc = Arc::new(wav);
    let wav_dl = Arc::clone(&wav_arc);
    let wav_prev = Arc::clone(&wav_arc);
    let app = Router::new()
        .route(
            "/audio.wav",
            get(move || {
                let bytes = (*wav_dl).clone();
                async move { ([(header::CONTENT_TYPE, "audio/wav")], bytes) }
            }),
        )
        .route(
            "/slow.wav",
            get(|| async {
                let stream = async_stream_body();
                (StatusCode::OK, Body::from_stream(stream))
            }),
        )
        .route(
            "/preview.wav",
            get(move |headers: HeaderMap| {
                let bytes = (*wav_prev).clone();
                async move {
                    if let Some(range) = headers.get(header::RANGE).and_then(|v| v.to_str().ok())
                        && let Some(end_s) = range.strip_prefix("bytes=0-")
                        && let Ok(end) = end_s.parse::<usize>()
                    {
                        let slice = bytes[..bytes.len().min(end + 1)].to_vec();
                        return (StatusCode::PARTIAL_CONTENT, slice).into_response();
                    }
                    (StatusCode::OK, bytes).into_response()
                }
            }),
        )
        .route("/redirect-local", get(|| async { (StatusCode::FOUND, [(header::LOCATION, "http://127.0.0.1:9/evil")]) }));

    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    addr
}

fn async_stream_body() -> impl futures_util::Stream<Item = Result<Vec<u8>, std::io::Error>> {
    futures_util::stream::unfold(0_u8, |n| async move {
        if n >= 10 {
            return None;
        }
        tokio::time::sleep(Duration::from_millis(45)).await;
        Some((Ok(vec![0_u8; 4096]), n + 1))
    })
}

#[tokio::test]
async fn downloader_streams_tags_imports_and_cleans_cancelled_parts() {
    let wav = build_silent_wav(44_100);
    let addr = spawn_mock_server(wav).await;
    let tmp = std::env::temp_dir().join(format!("orbis-cat-dl-{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).unwrap();

    let _ = rustls::crypto::ring::default_provider().install_default();
    let downloader = CatalogDownloader::new(2);
    let raw_client = reqwest::Client::new();

    // 1. Successful download produces a real scanned Track inside ~/.../Artist/Album/.
    let req = DownloadRequest {
        title: "Nocturne Test".into(),
        artist: "Chopin Mock".into(),
        album: "Open Masters".into(),
        genre: "Classical".into(),
        track_num: Some(1),
        format: AudioFormat::Wav,
        download_url: format!("http://{addr}/audio.wav"),
        cover_url: None,
        license: OnlineLicense { label: "Public Domain".into(), url: None, attribution: None },
        source_label: "Internet Archive".into(),
    };
    let (tx, rx) = async_channel::unbounded();
    let cancel = Arc::new(AtomicBool::new(false));
    let target1 = TransferTarget { client: raw_client.clone(), url: reqwest::Url::parse(&req.download_url).unwrap(), cover_url: None };
    downloader.download_with_target(target1, req.clone(), tmp.clone(), cancel, tx).await;

    let mut completed_track = None;
    let mut saw_progress = false;
    while let Ok(ev) = rx.try_recv() {
        match ev {
            TransferEvent::Progress { .. } => saw_progress = true,
            TransferEvent::Completed { track } => completed_track = Some(*track),
            TransferEvent::Failed(e) => panic!("unexpected failure: {e}"),
            _ => {}
        }
    }
    assert!(saw_progress);
    let track = completed_track.expect("track completed");
    assert!(track.audio_path.is_file());
    assert_eq!(track.format, "WAV");
    assert_eq!(track.title, "Nocturne Test");
    assert_eq!(track.artist, "Chopin Mock");
    assert_eq!(track.album, "Open Masters");
    let tagged = lofty::probe::Probe::open(&track.audio_path).unwrap().read().unwrap();
    let comment = lofty::file::TaggedFileExt::primary_tag(&tagged).and_then(|t| lofty::tag::Accessor::comment(t).map(|c| c.into_owned()));
    assert_eq!(comment.as_deref(), Some("Internet Archive · Public Domain"));

    // 1b. Re-download reuses the identical file; a different file already at that name gets a numbered sibling.
    let again = download_completed(&downloader, &raw_client, req.clone(), &tmp).await;
    assert_eq!(again.audio_path, track.audio_path, "identical re-download must reuse the file");
    let clash_req = DownloadRequest { title: "Clash".into(), ..req.clone() };
    let clash_dest = orbis_catalog::security::build_download_path(&tmp, &clash_req.artist, &clash_req.album, "Clash", Some(1), "wav").unwrap();
    fs::write(&clash_dest, b"someone else's file").unwrap();
    let clash = download_completed(&downloader, &raw_client, clash_req, &tmp).await;
    assert_ne!(clash.audio_path, clash_dest);
    assert!(clash.audio_path.to_string_lossy().ends_with("01 - Clash (2).wav"), "{}", clash.audio_path.display());
    assert_eq!(fs::read(&clash_dest).unwrap(), b"someone else's file", "existing file must not be overwritten");

    // 2. Mid-stream cancel deletes the .orbis-dl-part file cleanly.
    let cancel_req = DownloadRequest { title: "Cancelled Track".into(), ..req };
    let (tx2, rx2) = async_channel::unbounded();
    let cancel2 = Arc::new(AtomicBool::new(false));
    let c_trig = Arc::clone(&cancel2);
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(75)).await;
        c_trig.store(true, Ordering::Relaxed);
    });
    let slow_url = reqwest::Url::parse(&format!("http://{addr}/slow.wav")).unwrap();
    let target2 = TransferTarget { client: raw_client.clone(), url: slow_url, cover_url: None };
    downloader.download_with_target(target2, cancel_req, tmp.clone(), cancel2, tx2).await;

    let mut saw_cancel = false;
    while let Ok(ev) = rx2.try_recv() {
        if matches!(ev, TransferEvent::Cancelled) {
            saw_cancel = true;
        }
    }
    assert!(saw_cancel, "expected Cancelled event");
    let album_dir = tmp.join("Chopin Mock/Open Masters");
    let leftover_parts = fs::read_dir(&album_dir).unwrap().flatten().any(|e| e.file_name().to_string_lossy().contains(".orbis-dl-part"));
    assert!(!leftover_parts, ".orbis-dl-part must be removed on cancel");

    // 3. Preview range fetch caps bytes and prune_cache_dir enforces LRU byte cap.
    let prev_dir = tmp.join("preview-cache");
    let prev_url = reqwest::Url::parse(&format!("http://{addr}/preview.wav")).unwrap();
    let clip = fetch_preview_with_client(&raw_client, prev_url, "wav", &prev_dir, 2048, 4096).await.expect("preview");
    assert_eq!(fs::metadata(&clip).unwrap().len(), 2048);

    fs::write(prev_dir.join("older.wav"), vec![1_u8; 3000]).unwrap();
    let evicted = prune_cache_dir(&prev_dir, 2500).unwrap();
    assert!(evicted >= 1);

    // 4. Hardened production client rejects redirect hops to 127.0.0.1.
    let hardened = shared_client().unwrap();
    let redir = hardened.get(format!("http://{addr}/redirect-local")).send().await;
    assert!(redir.is_err(), "redirect to unlisted localhost must be rejected");

    let _ = fs::remove_dir_all(&tmp);
}

async fn download_completed(dl: &CatalogDownloader, client: &reqwest::Client, req: DownloadRequest, tmp: &std::path::Path) -> orbis_types::Track {
    let (tx, rx) = async_channel::unbounded();
    let target = TransferTarget { client: client.clone(), url: reqwest::Url::parse(&req.download_url).unwrap(), cover_url: None };
    dl.download_with_target(target, req, tmp.to_path_buf(), Arc::new(AtomicBool::new(false)), tx).await;
    while let Ok(ev) = rx.try_recv() {
        match ev {
            TransferEvent::Completed { track } => return *track,
            TransferEvent::Failed(e) => panic!("unexpected failure: {e}"),
            _ => {}
        }
    }
    panic!("download did not complete")
}
