#![allow(clippy::unwrap_used)]

use super::*;
use super::{helpers::*, state::*};
use std::time::{Duration, Instant};

/// No drawer open: these tests only need jobs to finish.
const VISIBLE: Option<&str> = None;

const CLAIMS: Claims = Claims { sample_rate: 44_100, bit_depth: 16, is_lossy: false, is_dsd: false };

fn write_wav(name: &str) -> PathBuf {
    write_wav_secs(name, 1)
}

fn write_wav_secs(name: &str, secs: u32) -> PathBuf {
    let (sr, frames) = (44_100_u32, 44_100_u32 * secs);
    let wav = std::env::temp_dir().join(format!("orbis-spectro-ui-{name}-{}.wav", std::process::id()));
    let mut b = Vec::new();
    for chunk in [
        &b"RIFF"[..],
        &(36 + frames * 4).to_le_bytes(),
        b"WAVEfmt ",
        &16_u32.to_le_bytes(),
        &1_u16.to_le_bytes(),
        &2_u16.to_le_bytes(),
        &sr.to_le_bytes(),
        &(sr * 4).to_le_bytes(),
        &4_u16.to_le_bytes(),
        &16_u16.to_le_bytes(),
        b"data",
        &(frames * 4).to_le_bytes(),
    ] {
        b.extend_from_slice(chunk);
    }
    b.resize(b.len() + frames as usize * 4, 0);
    std::fs::write(&wav, b).unwrap();
    wav
}

/// Local work as the app serves it, with no catalog behind it.
fn work() -> QueryHandle {
    orbis_control::serve_local_work(QueryHandle(async_channel::bounded(1).0))
}

fn settle(st: &mut SpectroState) {
    let t = Instant::now();
    while st.is_pending() && t.elapsed() < Duration::from_secs(10) {
        st.poll(VISIBLE);
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn request_then_poll_becomes_ready() {
    let wav = write_wav("ready");
    let mut st = SpectroState::default();
    st.request(&work(), "a", wav.clone(), 1.0, CLAIMS, || {});
    assert!(matches!(st.status("a"), SpectroStatus::Pending(_)));
    settle(&mut st);
    let _ = std::fs::remove_file(&wav);
    assert!(matches!(st.status("a"), SpectroStatus::Ready(..)));
}

#[test]
fn worker_wakes_the_ui_after_finishing() {
    let woke = Arc::new(AtomicBool::new(false));
    let flag = woke.clone();
    let mut st = SpectroState::default();
    st.request(&work(), "x", "/nope/missing.flac".into(), 1.0, CLAIMS, move || flag.store(true, Ordering::SeqCst));
    settle(&mut st);
    assert!(woke.load(Ordering::SeqCst), "the paused UI loop only polls when woken");
}

#[test]
fn pending_exposes_partial_columns() {
    let wav = write_wav_secs("live", 20);
    let mut st = SpectroState::default();
    st.request(&work(), "l", wav.clone(), 20.0, CLAIMS, || {});
    let mut partials = Vec::new();
    let t = Instant::now();
    while st.is_pending() && t.elapsed() < Duration::from_secs(30) {
        st.poll(Some("l"));
        if let SpectroStatus::Pending(Some((s, f))) = st.status("l") {
            assert_eq!((s.cols, s.rows, s.sample_rate), (COLS, ROWS, 44_100));
            partials.push(f);
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let _ = std::fs::remove_file(&wav);
    assert!(!partials.is_empty(), "a 20 s file must show at least one live snapshot");
    assert!(partials.windows(2).all(|w| w[0] <= w[1]) && partials.iter().all(|f| *f > 0.0 && *f <= 1.0));
}

#[test]
fn ready_carries_verdict() {
    let wav = write_wav("verdict");
    let mut st = SpectroState::default();
    st.request(&work(), "v", wav.clone(), 1.0, CLAIMS, || {});
    settle(&mut st);
    let _ = std::fs::remove_file(&wav);
    let SpectroStatus::Ready(_, v) = st.status("v") else { panic!("not ready") };
    assert_eq!(v.findings, vec![orbis_types::spectro_verdict::Finding::Consistent], "silence: nothing to flag");
}

#[test]
fn drawer_opens_to_one_and_closes_to_zero() {
    let mut d = SpectroDrawer::default();
    d.set_open(true);
    assert!(d.step().1, "animating right after opening");
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(d.step(), (1.0, false));
    d.set_open(false);
    std::thread::sleep(Duration::from_millis(250));
    assert_eq!(d.step(), (0.0, false));
}

#[test]
fn missing_file_fails_not_hangs() {
    let mut st = SpectroState::default();
    st.request(&work(), "x", "/nope/missing.flac".into(), 1.0, CLAIMS, || {});
    settle(&mut st);
    assert!(!st.is_pending());
    assert!(matches!(st.status("x"), SpectroStatus::Failed(_)));
}

#[test]
fn switching_track_discards_stale_job() {
    let wav = write_wav("switch");
    let mut st = SpectroState::default();
    st.request(&work(), "a", wav.clone(), 1.0, CLAIMS, || {});
    st.request(&work(), "b", wav.clone(), 1.0, CLAIMS, || {});
    settle(&mut st);
    let _ = std::fs::remove_file(&wav);
    assert!(matches!(st.status("a"), SpectroStatus::Missing));
    assert!(matches!(st.status("b"), SpectroStatus::Ready(..)));
}

#[test]
fn cache_keeps_last_eight() {
    let wav = write_wav("lru");
    let mut st = SpectroState::default();
    for i in 0..9 {
        st.request(&work(), &format!("t{i}"), wav.clone(), 1.0, CLAIMS, || {});
        settle(&mut st);
    }
    let _ = std::fs::remove_file(&wav);
    assert!(matches!(st.status("t0"), SpectroStatus::Missing));
    assert!(matches!(st.status("t1"), SpectroStatus::Ready(..)));
    assert!(matches!(st.status("t8"), SpectroStatus::Ready(..)));
}

#[test]
fn cd_edge_only_for_true_hires_pcm() {
    assert!(show_cd_edge(96_000, false));
    assert!(!show_cd_edge(44_100, false));
    assert!(!show_cd_edge(88_200, true));
}

#[test]
fn ticks() {
    assert_eq!(freq_ticks_khz(22_050), vec![0, 5, 10, 15, 20]);
    assert_eq!(freq_ticks_khz(48_000), vec![0, 10, 20, 30, 40]);
    assert_eq!(freq_ticks_khz(96_000), vec![0, 20, 40, 60, 80]);
}

#[test]
fn colorize_flips_and_sizes() {
    let mut db = vec![0_u8; 8];
    db[3] = 255; // col 0, row 3 (highest frequency)
    db[7] = 255; // col 1, row 3
    let s = Spectrogram { sample_rate: 48_000, duration_s: 1.0, cols: 2, rows: 4, db, fits_16bit: false };
    let img = colorize(&s);
    assert_eq!((img.width(), img.height()), (2, 4));
    assert!(img.get_pixel(0, 0)[0] > img.get_pixel(0, 3)[0], "top pixel = highest row, bright");
}

#[test]
fn finding_label_keys() {
    assert_eq!(finding_key(&Finding::Upsampled { from_hz: 44_100 }), "spectrogram.verdict.upsampled");
    assert_eq!(finding_key(&Finding::LossyOrigin { kbps_hint: "~128" }), "spectrogram.verdict.lossy");
    assert_eq!(finding_key(&Finding::Padded16Bit), "spectrogram.verdict.padded16");
    assert_eq!(finding_key(&Finding::Consistent), "spectrogram.verdict.consistent");
}

#[test]
fn hidden_job_takes_no_snapshots() {
    let wav = write_wav_secs("bg", 20);
    let mut st = SpectroState::default();
    st.request(&work(), "bg", wav.clone(), 20.0, CLAIMS, || {});
    let t = Instant::now();
    let mut saw = false;
    while st.is_pending() && t.elapsed() < Duration::from_secs(30) {
        st.poll(Some("other"));
        saw |= matches!(st.status("bg"), SpectroStatus::Pending(Some(_)));
        std::thread::sleep(Duration::from_millis(5));
    }
    let _ = std::fs::remove_file(&wav);
    assert!(!saw, "no 600 KB snapshots for a job nobody is looking at");
}

#[test]
fn reopening_a_cached_track_protects_it_from_eviction() {
    let wav = write_wav("lru-touch");
    let mut st = SpectroState::default();
    for i in 0..8 {
        st.request(&work(), &format!("t{i}"), wav.clone(), 1.0, CLAIMS, || {});
        settle(&mut st);
    }
    st.request(&work(), "t0", wav.clone(), 1.0, CLAIMS, || {}); // the drawer shows t0 again
    st.request(&work(), "n", wav.clone(), 1.0, CLAIMS, || {});
    settle(&mut st);
    let _ = std::fs::remove_file(&wav);
    assert!(matches!(st.status("t0"), SpectroStatus::Ready(..)), "the shown track must not be evicted by the next analysis");
    assert!(matches!(st.status("t1"), SpectroStatus::Missing));
}
