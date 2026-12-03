//! A full `OrbisApp` in a headless test window, on a fake core (no audio, CoreAudio or user files).

use super::OrbisApp;
use super::boot::Boot;
use crate::remote_bridge::RemoteBridge;
use crate::toast::ToastQueue;
use gpui::{TestAppContext, WindowHandle};
use orbis_control::{CoreFake, CoreHandle, LocalCatalog};
use orbis_db::OrbisDb;
use orbis_types::{PersistedSession, StoreWrite, Track};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

const TRACKS: usize = 200;

/// Opens the app on a temporary database and deck folder, 200 synthetic tracks and the default
/// studio-reference layout, and returns once the first frame is drawn and every core reply has landed.
pub(crate) fn headless(cx: &mut TestAppContext) -> (WindowHandle<OrbisApp>, CoreFake) {
    let (core, fake) = orbis_control::detached();
    let boot = test_boot(core);
    let window = cx.add_window(|_, cx| OrbisApp::new(cx, boot));
    settle(cx, &fake);
    (window, fake)
}

/// Runs the UI until it is parked with no core request in flight (replies come from the fake's thread).
pub(crate) fn settle(cx: &mut TestAppContext, fake: &CoreFake) {
    for _ in 0..2_000 {
        let before = fake.answered();
        cx.run_until_parked();
        if before.is_some() && fake.answered() == before {
            for _ in 0..5 {
                std::thread::sleep(Duration::from_millis(5));
                cx.run_until_parked();
            }
            return;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    panic!("the UI kept asking the core for more than 2 s");
}

fn test_boot(core: CoreHandle) -> Boot {
    static RUN: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!("orbis-headless-{}-{}", std::process::id(), RUN.fetch_add(1, Ordering::Relaxed)));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create the test dir");
    let path = dir.join("orbis.sqlite");
    let db = OrbisDb::open(&path).expect("open the test db");
    // The library lives in the catalog: its rows, and a fixture display order ("#" = t000 first).
    let tracks: Vec<_> = (0..TRACKS).map(synthetic_track).collect();
    db.store(StoreWrite::UserTracks(tracks.clone())).expect("save the test tracks");
    db.sync_display(Arc::new(tracks)).expect("mirror the test tracks");
    let catalog = LocalCatalog::from_writer(db, dir.clone()).expect("open the test catalog");
    let core = catalog.attach(core, false);
    Boot {
        toasts: ToastQueue::new(),
        catalog,
        decks_dir: orbis_types::OrbisPaths::from_root(&dir).decks,
        mixes: Vec::new(),
        mirrored: async_channel::unbounded().1,
        session: PersistedSession::default(),
        user_profile: orbis_types::UserProfile { onboarding_completed: true, ..Default::default() },
        is_remote: false,
        remote_bridge: RemoteBridge::local(core),
    }
}

pub(crate) fn synthetic_track(i: usize) -> Track {
    Track {
        id: format!("t{i:03}"),
        title: format!("Track {i:03}"),
        album: format!("Album {}", i / 10),
        artist: format!("Artist {}", i % 20),
        genre: "Jazz".into(),
        duration: 180.0 + i as f64,
        sample_rate: 44_100,
        bit_depth: 16,
        format: "FLAC".into(),
        is_lossy: false,
        is_dsd: false,
        wave: Vec::new(),
        cover_path: None,
        audio_path: PathBuf::from(format!("/synthetic/{i:03}.flac")),
    }
}
