use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Bounds, Context, Corners, FontWeight, IntoElement, ParentElement, RenderImage, Rgba, Styled, Window, canvas,
    div, fill, point, prelude::FluentBuilder, px, size,
};
use orbis_analysis::spectrogram::{Spectrogram, compute_spectrogram};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};

const CACHE_CAP: usize = 8;
const COLS: usize = 1200;
const ROWS: usize = 512;

pub enum SpectroStatus {
    Missing,
    Pending,
    Ready(Arc<Spectrogram>),
    Failed(String),
}

struct Job {
    id: String,
    cancel: Arc<AtomicBool>,
    rx: Receiver<Result<Spectrogram, String>>,
}

/// One background spectrogram job at a time plus the last few results; polled from the UI tick.
#[derive(Default)]
pub struct SpectroState {
    cache: VecDeque<(String, Arc<Spectrogram>)>,
    pending: Option<Job>,
    failed: Option<(String, String)>,
}

impl SpectroState {
    /// Starts computing `track_id` unless it is cached or already running; any other running job is cancelled.
    /// `wake` runs on the worker after the result is sent: an idle UI loop only polls when woken.
    pub fn request(&mut self, track_id: &str, path: PathBuf, duration_s: f64, wake: impl FnOnce() + Send + 'static) {
        if self.cache.iter().any(|(id, _)| id == track_id) || self.pending.as_ref().is_some_and(|j| j.id == track_id) {
            return;
        }
        self.cancel();
        self.failed = None;
        let cancel = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel();
        let flag = cancel.clone();
        std::thread::spawn(move || {
            orbis_analysis::set_utility_qos();
            let _ = tx.send(compute_spectrogram(&path, duration_s, COLS, ROWS, &flag, |_, _| {}).map_err(|e| e.to_string()));
            wake();
        });
        self.pending = Some(Job { id: track_id.to_string(), cancel, rx });
    }

    pub fn cancel(&mut self) {
        if let Some(job) = self.pending.take() {
            job.cancel.store(true, Ordering::Relaxed);
        }
    }

    /// True when a pending job finished (ready or failed).
    pub fn poll(&mut self) -> bool {
        let Some(job) = &self.pending else { return false };
        let result = match job.rx.try_recv() {
            Ok(r) => r,
            Err(TryRecvError::Empty) => return false,
            Err(TryRecvError::Disconnected) => Err("analysis thread stopped".into()),
        };
        let Some(job) = self.pending.take() else { return false };
        match result {
            Ok(s) => {
                if self.cache.len() == CACHE_CAP {
                    self.cache.pop_front();
                }
                self.cache.push_back((job.id, Arc::new(s)));
            }
            Err(e) => self.failed = Some((job.id, e)),
        }
        true
    }

    pub fn status(&self, track_id: &str) -> SpectroStatus {
        if let Some((_, s)) = self.cache.iter().find(|(id, _)| id == track_id) {
            return SpectroStatus::Ready(s.clone());
        }
        if self.pending.as_ref().is_some_and(|j| j.id == track_id) {
            return SpectroStatus::Pending;
        }
        match &self.failed {
            Some((id, e)) if id == track_id => SpectroStatus::Failed(e.clone()),
            _ => SpectroStatus::Missing,
        }
    }

    pub fn is_pending(&self) -> bool {
        self.pending.is_some()
    }
}

/// The 22.05 kHz "upsampled CD" edge only means something for PCM above 44.1 kHz (DSD tops out at 44.1 kHz here).
pub(crate) fn show_cd_edge(sample_rate: u32, is_dsd: bool) -> bool {
    sample_rate > 44_100 && !is_dsd
}

pub(crate) fn freq_ticks_khz(nyquist_hz: u32) -> Vec<u32> {
    let step = match nyquist_hz {
        0..=24_000 => 5,
        24_001..=48_000 => 10,
        _ => 20,
    };
    (0..).step_by(step).take_while(|k| k * 1000 < nyquist_hz).collect()
}

/// Inferno-like stops (dark purple → orange → pale yellow), linearly interpolated.
const STOPS: [[u8; 3]; 8] = [[0, 0, 4], [40, 11, 84], [101, 21, 110], [159, 42, 99], [212, 72, 66], [245, 125, 21], [250, 193, 39], [252, 255, 164]];

fn lut(v: u8) -> [u8; 3] {
    let x = f32::from(v) / 255.0 * (STOPS.len() - 1) as f32;
    let i = (x as usize).min(STOPS.len() - 2);
    let f = x - i as f32;
    std::array::from_fn(|c| (f32::from(STOPS[i][c]) * (1.0 - f) + f32::from(STOPS[i + 1][c]) * f).round() as u8)
}

/// RGBA, width = cols, height = rows, highest frequency on the top row.
pub(crate) fn colorize(s: &Spectrogram) -> image::RgbaImage {
    image::RgbaImage::from_fn(s.cols as u32, s.rows as u32, |x, y| {
        let [r, g, b] = lut(s.at(x as usize, s.rows - 1 - y as usize));
        image::Rgba([r, g, b, 255])
    })
}

thread_local! {
    /// Painted sprites by spectrogram identity; tiny cap because each is ~2.4 MB in RAM and in the atlas.
    static IMAGES: RefCell<Vec<(Arc<Spectrogram>, Arc<RenderImage>)>> = const { RefCell::new(Vec::new()) };
}

fn sprite(s: &Arc<Spectrogram>, window: &mut Window) -> Arc<RenderImage> {
    IMAGES.with(|c| {
        let mut c = c.borrow_mut();
        // Holding the Arc keeps its address from being reused by a later spectrogram.
        if let Some((_, img)) = c.iter().find(|(k, _)| Arc::ptr_eq(k, s)) {
            return img.clone();
        }
        let mut px = colorize(s);
        // GPUI sprites are BGRA (see cover.rs).
        for p in px.pixels_mut() {
            p.0.swap(0, 2);
        }
        let img = Arc::new(RenderImage::new([image::Frame::new(px)]));
        if c.len() >= 2 {
            let (_, old) = c.remove(0);
            let _ = window.drop_image(old);
        }
        c.push((s.clone(), img.clone()));
        img
    })
}

fn mmss(secs: f32) -> String {
    let s = secs.max(0.0) as u32;
    format!("{}:{:02}", s / 60, s % 60)
}

impl OrbisApp {
    /// Opens the spectrogram modal and starts (or reuses) its analysis.
    pub fn open_spectrogram(&mut self, track_id: &str) {
        let Some(tr) = self.track_by_id(track_id) else { return };
        let (path, dur) = (tr.audio_path.clone(), tr.duration);
        let wake_tx = self.wake_tx.clone();
        self.spectro.request(track_id, path, dur, move || { let _ = wake_tx.try_send(()); });
        self.modal = Some(crate::state::ModalKind::Spectrogram(track_id.to_string()));
    }
}

pub fn render_spectrogram_body(app: &OrbisApp, track_id: &str, p: Palette, _cx: &mut Context<OrbisApp>) -> (String, AnyElement) {
    let loc = app.session.locale;
    let title = t(loc, "modal.spectrogram_title").to_string();
    let Some(tr) = app.track_by_id(track_id) else { return (title, div().into_any_element()) };
    let note = |text: String| div().py(p.px(40.0)).text_size(p.text(13.0)).text_color(p.muted).child(text).into_any_element();
    let s = match app.spectro.status(track_id) {
        SpectroStatus::Ready(s) => s,
        SpectroStatus::Failed(reason) => return (title, note(tf(loc, "spectrogram.failed", &[("reason", &reason)]))),
        SpectroStatus::Pending | SpectroStatus::Missing => return (title, note(t(loc, "spectrogram.analysing").to_string())),
    };

    let nyquist = s.sample_rate / 2;
    let plot_h = 320.0;
    let y_of = |hz: f32| (1.0 - hz / nyquist as f32) * plot_h;
    let cd_edge = show_cd_edge(s.sample_rate, tr.is_dsd);
    let playhead = app.current_track().filter(|c| c.id == tr.id).map(|_| (app.session.elapsed as f32 / s.duration_s.max(0.1)).clamp(0.0, 1.0));

    let mut header = format!("{} · {:.1} kHz · {}-bit", tr.format, f64::from(tr.sample_rate) / 1000.0, tr.bit_depth);
    if tr.is_dsd {
        header = format!("{header} · {}", t(loc, "spectrogram.dsd_note"));
    }
    let legend = div()
        .flex().items_center().gap(p.px(6.0)).text_size(p.text(10.6)).text_color(p.muted)
        .child("-120 dB")
        .child(div().flex().children((0..16).map(|i| {
            let [r, g, b] = lut((i * 17) as u8);
            div().w(p.px(8.0)).h(p.px(8.0)).bg(Rgba { r: f32::from(r) / 255.0, g: f32::from(g) / 255.0, b: f32::from(b) / 255.0, a: 1.0 })
        })))
        .child("0 dB");

    let labels = div().relative().w(p.px(44.0)).h(p.px(plot_h)).flex_shrink_0().text_size(p.text(10.4)).text_color(p.muted)
        .children(freq_ticks_khz(nyquist).into_iter().map(|k| {
            div().absolute().right(p.px(6.0)).top(p.px((y_of(k as f32 * 1000.0) - 12.0).max(0.0))).child(format!("{k}k"))
        }))
        .child(div().absolute().right(p.px(6.0)).top(p.px(0.0)).text_color(p.ink).child(format!("{:.1}k", nyquist as f32 / 1000.0)));

    let plot_s = s.clone();
    let plot = div().relative().flex_1().h(p.px(plot_h)).rounded(p.r(6.0)).overflow_hidden().bg(p.canvas)
        .child(canvas(|_, _, _| {}, move |bounds: Bounds<gpui::Pixels>, _, window, _| {
            let img = sprite(&plot_s, window);
            let _ = window.paint_image(bounds, Corners::default(), img, 0, false);
            let (x0, y0, w, h) = (f32::from(bounds.origin.x), f32::from(bounds.origin.y), f32::from(bounds.size.width), f32::from(bounds.size.height));
            if cd_edge {
                let y = y0 + (1.0 - 22_050.0 / nyquist as f32) * h;
                let mut x = x0;
                while x < x0 + w {
                    window.paint_quad(fill(Bounds { origin: point(px(x), px(y)), size: size(px(6.0), px(1.0)) }, Rgba { r: 1.0, g: 1.0, b: 1.0, a: 0.7 }));
                    x += 10.0;
                }
            }
            if let Some(f) = playhead {
                window.paint_quad(fill(Bounds { origin: point(px(x0 + f * w), px(y0)), size: size(px(1.5), px(h)) }, Rgba { r: 1.0, g: 1.0, b: 1.0, a: 0.9 }));
            }
        }).size_full())
        .when(cd_edge, |el| el.child(
            div().absolute().left(p.px(8.0)).top(p.px((y_of(22_050.0) - 16.0).max(0.0)))
                .text_size(p.text(10.4)).text_color(gpui::rgb(0xffffff)).child(t(loc, "spectrogram.cd_edge")),
        ));

    let times = div().flex().justify_between().ml(p.px(44.0)).text_size(p.text(10.4)).text_color(p.muted)
        .children((0..5).map(|i| div().child(mmss(s.duration_s * i as f32 / 4.0))));

    let body = div().flex().flex_col().gap(p.px(8.0))
        .child(div().flex().justify_between().items_center()
            .child(div().text_size(p.text(12.4)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(header))
            .child(legend))
        .child(div().flex().child(labels).child(plot))
        .child(times);
    (title, body.into_any_element())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn write_wav(name: &str) -> PathBuf {
        let (sr, frames) = (44_100_u32, 44_100_u32);
        let wav = std::env::temp_dir().join(format!("orbis-spectro-ui-{name}-{}.wav", std::process::id()));
        let mut b = Vec::new();
        for chunk in [&b"RIFF"[..], &(36 + frames * 4).to_le_bytes(), b"WAVEfmt ", &16_u32.to_le_bytes(), &1_u16.to_le_bytes(),
            &2_u16.to_le_bytes(), &sr.to_le_bytes(), &(sr * 4).to_le_bytes(), &4_u16.to_le_bytes(),
            &16_u16.to_le_bytes(), b"data", &(frames * 4).to_le_bytes()] { b.extend_from_slice(chunk); }
        b.resize(b.len() + frames as usize * 4, 0);
        std::fs::write(&wav, b).unwrap();
        wav
    }

    fn settle(st: &mut SpectroState) {
        let t = Instant::now();
        while st.is_pending() && t.elapsed() < Duration::from_secs(10) {
            st.poll();
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn request_then_poll_becomes_ready() {
        let wav = write_wav("ready");
        let mut st = SpectroState::default();
        st.request("a", wav.clone(), 1.0, || {});
        assert!(matches!(st.status("a"), SpectroStatus::Pending));
        settle(&mut st);
        let _ = std::fs::remove_file(&wav);
        assert!(matches!(st.status("a"), SpectroStatus::Ready(_)));
    }

    #[test]
    fn worker_wakes_the_ui_after_finishing() {
        let woke = Arc::new(AtomicBool::new(false));
        let flag = woke.clone();
        let mut st = SpectroState::default();
        st.request("x", "/nope/missing.flac".into(), 1.0, move || flag.store(true, Ordering::SeqCst));
        settle(&mut st);
        assert!(woke.load(Ordering::SeqCst), "the paused UI loop only polls when woken");
    }

    #[test]
    fn missing_file_fails_not_hangs() {
        let mut st = SpectroState::default();
        st.request("x", "/nope/missing.flac".into(), 1.0, || {});
        settle(&mut st);
        assert!(!st.is_pending());
        assert!(matches!(st.status("x"), SpectroStatus::Failed(_)));
    }

    #[test]
    fn switching_track_discards_stale_job() {
        let wav = write_wav("switch");
        let mut st = SpectroState::default();
        st.request("a", wav.clone(), 1.0, || {});
        st.request("b", wav.clone(), 1.0, || {});
        settle(&mut st);
        let _ = std::fs::remove_file(&wav);
        assert!(matches!(st.status("a"), SpectroStatus::Missing));
        assert!(matches!(st.status("b"), SpectroStatus::Ready(_)));
    }

    #[test]
    fn cache_keeps_last_eight() {
        let wav = write_wav("lru");
        let mut st = SpectroState::default();
        for i in 0..9 {
            st.request(&format!("t{i}"), wav.clone(), 1.0, || {});
            settle(&mut st);
        }
        let _ = std::fs::remove_file(&wav);
        assert!(matches!(st.status("t0"), SpectroStatus::Missing));
        assert!(matches!(st.status("t1"), SpectroStatus::Ready(_)));
        assert!(matches!(st.status("t8"), SpectroStatus::Ready(_)));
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
}
