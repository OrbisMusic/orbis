use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Bounds, Context, Corners, FontWeight, InteractiveElement, IntoElement, ParentElement, RenderImage, Rgba,
    StatefulInteractiveElement, Styled, Window, canvas,
    div, fill, point, prelude::FluentBuilder, px, size,
};
use crate::output_picker::reveal_eval;
use crate::tooltip::IconTip;
use orbis_analysis::spectro_verdict::{Claims, Finding, Verdict, assess};
use orbis_analysis::spectrogram::{Spectrogram, analysis_rate, compute_spectrogram};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const CACHE_CAP: usize = 8;
const COLS: usize = 1200;
const ROWS: usize = 512;
/// Live columns are re-snapshotted at most this often (each snapshot is a 600 KB copy + a new sprite).
const SNAPSHOT_EVERY: Duration = Duration::from_millis(100);

pub enum SpectroStatus {
    Missing,
    /// Columns finished so far (unfinished ones are black) and the fraction done.
    Pending(Option<(Arc<Spectrogram>, f32)>),
    Ready(Arc<Spectrogram>, Arc<Verdict>),
    Failed(String),
}

type Outcome = Result<(Spectrogram, Verdict), String>;

struct Live {
    db: Vec<u8>,
    done: usize,
}

struct Job {
    id: String,
    cancel: Arc<AtomicBool>,
    rx: Receiver<Outcome>,
    live: Arc<Mutex<Live>>,
    sample_rate: u32,
    duration_s: f32,
    snapshot: Option<(Arc<Spectrogram>, usize, Instant)>,
}

/// One background spectrogram job at a time plus the last few results; polled from the UI tick.
#[derive(Default)]
pub struct SpectroState {
    cache: VecDeque<(String, Arc<Spectrogram>, Arc<Verdict>)>,
    pending: Option<Job>,
    failed: Option<(String, String)>,
}

impl SpectroState {
    /// Starts computing `track_id` unless it is cached or already running; any other running job is cancelled.
    /// `wake` runs on the worker after the result is sent: an idle UI loop only polls when woken.
    pub fn request(&mut self, track_id: &str, path: PathBuf, duration_s: f64, claims: Claims, wake: impl FnOnce() + Send + 'static) {
        if let Some(i) = self.cache.iter().position(|(id, ..)| id == track_id) {
            // Reopened: now the most recent, so a prefetch can't evict the spectrogram on screen.
            if let Some(hit) = self.cache.remove(i) {
                self.cache.push_back(hit);
            }
            return;
        }
        if self.pending.as_ref().is_some_and(|j| j.id == track_id) {
            return;
        }
        self.cancel();
        self.failed = None;
        let cancel = Arc::new(AtomicBool::new(false));
        let live = Arc::new(Mutex::new(Live { db: vec![0; COLS * ROWS], done: 0 }));
        let (tx, rx) = mpsc::channel();
        let (flag, sink) = (cancel.clone(), live.clone());
        std::thread::spawn(move || {
            orbis_analysis::set_utility_qos();
            let on_column = |c: usize, rows: &[u8]| {
                if let Ok(mut l) = sink.lock() {
                    l.db[c * ROWS..(c + 1) * ROWS].copy_from_slice(rows);
                    l.done = c + 1;
                }
            };
            let out = compute_spectrogram(&path, duration_s, COLS, ROWS, &flag, on_column)
                .map(|s| { let v = assess(&s, &claims); (s, v) })
                .map_err(|e| e.to_string());
            let _ = tx.send(out);
            wake();
        });
        self.pending = Some(Job {
            id: track_id.to_string(),
            cancel,
            rx,
            live,
            sample_rate: analysis_rate(claims.sample_rate, claims.is_dsd),
            duration_s: duration_s as f32,
            snapshot: None,
        });
    }

    pub fn cancel(&mut self) {
        if let Some(job) = self.pending.take() {
            job.cancel.store(true, Ordering::Relaxed);
        }
    }

    /// Analyses `next` in the background once `shown` is ready and nothing else runs; never retries a failed file.
    pub fn prefetch(&mut self, shown: &str, next: Option<(String, PathBuf, f64, Claims)>, wake: impl FnOnce() + Send + 'static) {
        let Some((id, path, dur, claims)) = next else { return };
        if self.pending.is_some() || !matches!(self.status(shown), SpectroStatus::Ready(..)) || matches!(self.status(&id), SpectroStatus::Failed(_)) {
            return;
        }
        self.request(&id, path, dur, claims, wake);
    }

    /// True when something visible changed: the job finished, or a fresher live snapshot was taken.
    /// Live snapshots are only taken for `visible` (a prefetch job runs without them).
    pub fn poll(&mut self, visible: Option<&str>) -> bool {
        let Some(job) = &mut self.pending else { return false };
        let result = match job.rx.try_recv() {
            Ok(r) => r,
            Err(TryRecvError::Empty) => return visible == Some(job.id.as_str()) && job.refresh_snapshot(),
            Err(TryRecvError::Disconnected) => Err("analysis thread stopped".into()),
        };
        let Some(job) = self.pending.take() else { return false };
        match result {
            Ok((s, v)) => {
                if self.cache.len() == CACHE_CAP {
                    self.cache.pop_front();
                }
                self.cache.push_back((job.id, Arc::new(s), Arc::new(v)));
            }
            Err(e) => self.failed = Some((job.id, e)),
        }
        true
    }

    pub fn status(&self, track_id: &str) -> SpectroStatus {
        if let Some((_, s, v)) = self.cache.iter().find(|(id, ..)| id == track_id) {
            return SpectroStatus::Ready(s.clone(), v.clone());
        }
        if let Some(job) = self.pending.as_ref().filter(|j| j.id == track_id) {
            return SpectroStatus::Pending(job.snapshot.as_ref().map(|(s, done, _)| (s.clone(), *done as f32 / COLS as f32)));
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

impl Job {
    fn refresh_snapshot(&mut self) -> bool {
        if self.snapshot.as_ref().is_some_and(|(_, _, at)| at.elapsed() < SNAPSHOT_EVERY) {
            return false;
        }
        let Ok(live) = self.live.lock() else { return false };
        let done = live.done;
        if done == 0 || self.snapshot.as_ref().is_some_and(|(_, d, _)| *d == done) {
            return false;
        }
        let s = Spectrogram { sample_rate: self.sample_rate, duration_s: self.duration_s, cols: COLS, rows: ROWS, db: live.db.clone(), fits_16bit: false };
        drop(live);
        self.snapshot = Some((Arc::new(s), done, Instant::now()));
        true
    }
}

/// Bottom drawer motion, same curve as the output picker.
pub struct SpectroDrawer {
    pub track_id: Option<String>,
    /// Track ids ‹ › walk, fixed when the drawer opens on a track outside the current list.
    pub browse: Vec<String>,
    pub open: bool,
    pub progress: f32,
    from: f32,
    started_at: Instant,
}

impl Default for SpectroDrawer {
    fn default() -> Self {
        Self { track_id: None, browse: Vec::new(), open: false, progress: 0.0, from: 0.0, started_at: Instant::now() }
    }
}

impl SpectroDrawer {
    pub fn set_open(&mut self, open: bool) {
        if self.open == open {
            return;
        }
        let now = Instant::now();
        self.from = reveal_eval(self.open, self.from, self.started_at, now).0;
        self.open = open;
        self.started_at = now;
    }

    /// (progress, still animating); call once per frame.
    pub fn step(&mut self) -> (f32, bool) {
        let (v, animating) = reveal_eval(self.open, self.from, self.started_at, Instant::now());
        self.progress = v;
        (v, animating)
    }
}

fn claims_of(t: &orbis_types::Track) -> Claims {
    Claims { sample_rate: t.sample_rate, bit_depth: t.bit_depth, is_lossy: t.is_lossy, is_dsd: t.is_dsd }
}

/// What ‹ › walks for `id`: the play queue when the track is in it, else its album (by `cluster_key`).
pub(crate) fn browse_list(queue: &[String], tracks: &[orbis_types::Track], id: &str) -> Vec<String> {
    if queue.iter().any(|q| q == id) {
        return queue.to_vec();
    }
    crate::library_logic::tracks_in_album(tracks, id).into_iter().map(|t| t.id.clone()).collect()
}

/// (previous, next) around `id` in `list`; first occurrence wins.
pub(crate) fn neighbors(list: &[String], id: &str) -> (Option<String>, Option<String>) {
    let Some(i) = list.iter().position(|x| x == id) else { return (None, None) };
    (i.checked_sub(1).map(|j| list[j].clone()), list.get(i + 1).cloned())
}

/// Locale key for a finding's badge.
pub(crate) fn finding_key(f: &Finding) -> &'static str {
    match f {
        Finding::Upsampled { .. } => "spectrogram.verdict.upsampled",
        Finding::LossyOrigin { .. } => "spectrogram.verdict.lossy",
        Finding::Padded16Bit => "spectrogram.verdict.padded16",
        Finding::Consistent => "spectrogram.verdict.consistent",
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
    let table: [[u8; 3]; 256] = std::array::from_fn(|v| lut(v as u8));
    image::RgbaImage::from_fn(s.cols as u32, s.rows as u32, |x, y| {
        let [r, g, b] = table[usize::from(s.at(x as usize, s.rows - 1 - y as usize))];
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
    /// Opens the drawer for `track_id` and starts (or reuses) its analysis; the same track again closes it.
    pub fn open_spectrogram(&mut self, track_id: &str) {
        if self.spectro_drawer.open && self.spectro_drawer.track_id.as_deref() == Some(track_id) {
            self.close_spectrogram();
            return;
        }
        let Some(tr) = self.track_by_id(track_id) else { return };
        let (path, dur, claims) = (tr.audio_path.clone(), tr.duration, claims_of(tr));
        let wake_tx = self.wake_tx.clone();
        self.spectro.request(track_id, path, dur, claims, move || { let _ = wake_tx.try_send(()); });
        self.modal = None;
        // Built once per open, not per frame: the album fallback scans the whole library.
        if !self.spectro_drawer.browse.iter().any(|b| b == track_id) {
            self.spectro_drawer.browse = browse_list(&self.session.queue, &self.tracks, track_id);
        }
        self.spectro_drawer.track_id = Some(track_id.to_string());
        self.spectro_drawer.set_open(true);
    }

    /// Called every tick: while the drawer is open, analyse the next track once the shown one is done.
    pub(crate) fn prefetch_spectrogram(&mut self) {
        let Some(shown) = self.spectro_drawer.track_id.clone().filter(|_| self.spectro_drawer.open) else { return };
        if self.spectro.is_pending() {
            return;
        }
        let next = neighbors(&self.spectro_drawer.browse, &shown).1.and_then(|n| self.track_by_id(&n)).map(|t| (t.id.clone(), t.audio_path.clone(), t.duration, claims_of(t)));
        let wake_tx = self.wake_tx.clone();
        self.spectro.prefetch(&shown, next, move || { let _ = wake_tx.try_send(()); });
    }

    /// Hides the drawer; the analysis keeps going (utility QoS) so reopening the same track resumes it.
    pub fn close_spectrogram(&mut self) {
        self.spectro_drawer.set_open(false);
    }
}

const DRAWER_H: f32 = 400.0;
const PLOT_H: f32 = 252.0;
const AMBER: u32 = 0xf59e0b;

fn hline(window: &mut Window, x0: f32, w: f32, y: f32, color: Rgba) {
    let mut x = x0;
    while x < x0 + w {
        window.paint_quad(fill(Bounds { origin: point(px(x), px(y)), size: size(px(6.0), px(1.0)) }, color));
        x += 10.0;
    }
}

/// ‹ / › in the drawer header; dimmed and inert at the ends of the list.
fn nav_btn(id: &'static str, icon: &'static str, tip: String, target: Option<String>, p: Palette, cx: &mut Context<OrbisApp>) -> gpui::Stateful<gpui::Div> {
    let enabled = target.is_some();
    div().id(id).size(p.px(26.0)).rounded(p.r(999.0)).flex().items_center().justify_center()
        .icon_tip(tip, p)
        .when(enabled, |el| el.cursor_pointer().hover(|s| s.bg(p.active_bg)))
        .child(crate::assets::icon_svg(icon, 14.0 * p.m.zoom, if enabled { p.ink } else { p.subtle }))
        .when_some(target, |el, to: String| el.on_click(cx.listener(move |this, _, _, cx| { this.open_spectrogram(&to); cx.notify(); })))
}

fn badge(text: String, color: Rgba, p: Palette) -> gpui::Div {
    div()
        .h(p.px(24.0)).px(p.px(10.0)).rounded(p.r(999.0)).flex().items_center().flex_shrink_0()
        .bg(Rgba { a: 0.14, ..color }).border(p.bw()).border_color(Rgba { a: 0.55, ..color })
        .text_size(p.text(11.2)).font_weight(FontWeight::SEMIBOLD).text_color(color)
        .child(text)
}

/// Sheet that slides up from the player bar (same curve as the output picker); fills in live while analysing.
pub fn render_spectro_drawer(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> Option<AnyElement> {
    let t_anim = app.spectro_drawer.progress;
    if t_anim < 0.002 {
        return None;
    }
    let tr = app.track_by_id(app.spectro_drawer.track_id.as_deref()?)?;
    let loc = app.session.locale;
    let layout = app.layout;
    let left = if layout.sidebar_shown() && !layout.sidebar_overlay() { layout.sidebar_w } else { 0.0 };
    let content_alpha = ((t_anim - 0.14) / 0.86).clamp(0.0, 1.0);
    let amber = gpui::rgb(AMBER);

    let (image, fraction, verdict, failed) = match app.spectro.status(&tr.id) {
        SpectroStatus::Ready(s, v) => (Some(s), 1.0, Some(v), None),
        SpectroStatus::Pending(snap) => (snap.as_ref().map(|(s, _)| s.clone()), snap.map_or(0.0, |(_, f)| f), None, None),
        SpectroStatus::Failed(e) => (None, 0.0, None, Some(e)),
        SpectroStatus::Missing => (None, 0.0, None, None),
    };
    let analysing = verdict.is_none() && failed.is_none();
    let sample_rate = image.as_ref().map_or(orbis_analysis::spectrogram::analysis_rate(tr.sample_rate, tr.is_dsd), |s| s.sample_rate);
    let nyquist = sample_rate / 2;
    let duration = image.as_ref().map_or(tr.duration as f32, |s| s.duration_s);
    let y_of = |hz: f32| (1.0 - hz / nyquist as f32) * PLOT_H;
    let cd_edge = show_cd_edge(sample_rate, tr.is_dsd);
    let cutoff = verdict.as_ref().filter(|v| v.sharp && !v.findings.contains(&Finding::Consistent)).and_then(|v| v.cutoff_hz);
    let playhead = app.current_track().filter(|c| c.id == tr.id).map(|_| (app.session.elapsed as f32 / duration.max(0.1)).clamp(0.0, 1.0));

    let (prev, next) = neighbors(&app.spectro_drawer.browse, &tr.id);
    let mut meta = format!("{} · {:.1} kHz · {}-bit", tr.format, f64::from(tr.sample_rate) / 1000.0, tr.bit_depth);
    if tr.is_dsd {
        meta = format!("{meta} · {}", t(loc, "spectrogram.dsd_note"));
    }
    let header = div().flex().items_center().gap(p.px(10.0))
        .child(crate::assets::icon_svg("audio-lines", 16.0 * p.m.zoom, p.accent))
        .child(div().text_size(p.text(14.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t(loc, "modal.spectrogram_title")))
        .child(div().flex_1().min_w_0().truncate().text_size(p.text(12.0)).text_color(p.muted).child(format!("{} — {meta}", tr.title)))
        .child(nav_btn("spectro-prev", "chevron-left", t(loc, "tip.previous").to_string(), prev, p, cx))
        .child(nav_btn("spectro-next", "chevron-right", t(loc, "tip.next").to_string(), next, p, cx))
        .child(
            div().id("spectro-close").size(p.px(26.0)).rounded(p.r(999.0)).flex().items_center().justify_center().cursor_pointer()
                .hover(|s| s.bg(p.active_bg))
                .child(crate::assets::icon_svg("x", 14.0 * p.m.zoom, p.muted))
                .on_click(cx.listener(|this, _, _, cx| { this.close_spectrogram(); cx.notify(); })),
        );

    let mut badges = div().flex().flex_wrap().items_center().gap(p.px(8.0));
    if let Some(e) = &failed {
        badges = badges.child(badge(tf(loc, "spectrogram.failed", &[("reason", e)]), gpui::rgb(0xf87171), p));
    } else if analysing {
        let pct = format!("{}", (fraction * 100.0).round() as u32);
        badges = badges.child(badge(tf(loc, "spectrogram.analysing_pct", &[("pct", &pct)]), p.accent, p));
    }
    for f in verdict.as_ref().map(|v| v.findings.as_slice()).unwrap_or_default() {
        let text = match f {
            Finding::Upsampled { from_hz } => tf(loc, finding_key(f), &[("from", &format!("{:.1}", *from_hz as f32 / 1000.0))]),
            Finding::LossyOrigin { kbps_hint } => tf(loc, finding_key(f), &[("kbps", kbps_hint)]),
            _ => t(loc, finding_key(f)).to_string(),
        };
        badges = badges.child(badge(text, if *f == Finding::Consistent { p.accent } else { amber }, p));
    }

    let labels = div().relative().w(p.px(44.0)).h(p.px(PLOT_H)).flex_shrink_0().text_size(p.text(10.4)).text_color(p.muted)
        .children(freq_ticks_khz(nyquist).into_iter().map(|k| {
            div().absolute().right(p.px(6.0)).top(p.px((y_of(k as f32 * 1000.0) - 12.0).max(0.0))).child(format!("{k}k"))
        }))
        .child(div().absolute().right(p.px(6.0)).top(p.px(0.0)).text_color(p.ink).child(format!("{:.1}k", nyquist as f32 / 1000.0)));

    let accent = p.accent;
    let scan = analysing.then_some(fraction);
    let plot = div().relative().flex_1().h(p.px(PLOT_H)).rounded(p.r(6.0)).overflow_hidden().bg(gpui::rgb(0x000004))
        .child(canvas(|_, _, _| {}, move |bounds: Bounds<gpui::Pixels>, _, window, _| {
            if let Some(s) = &image {
                let img = sprite(s, window);
                let _ = window.paint_image(bounds, Corners::default(), img, 0, false);
            }
            let (x0, y0, w, h) = (f32::from(bounds.origin.x), f32::from(bounds.origin.y), f32::from(bounds.size.width), f32::from(bounds.size.height));
            let y_at = |hz: f32| y0 + (1.0 - hz / nyquist as f32) * h;
            if cd_edge {
                hline(window, x0, w, y_at(22_050.0), Rgba { r: 1.0, g: 1.0, b: 1.0, a: 0.45 });
            }
            if let Some(hz) = cutoff {
                hline(window, x0, w, y_at(hz as f32), Rgba { a: 0.95, ..gpui::rgb(AMBER) });
            }
            if let Some(f) = scan {
                // Glowing scan line at the analysis front: two soft halos and a bright core.
                let x = x0 + f * w;
                for (half, a) in [(14.0, 0.10), (5.0, 0.28), (1.0, 1.0)] {
                    window.paint_quad(fill(Bounds { origin: point(px(x - half), px(y0)), size: size(px(half * 2.0), px(h)) }, Rgba { a, ..accent }));
                }
            }
            if let Some(f) = playhead {
                window.paint_quad(fill(Bounds { origin: point(px(x0 + f * w), px(y0)), size: size(px(1.5), px(h)) }, Rgba { r: 1.0, g: 1.0, b: 1.0, a: 0.9 }));
            }
        }).size_full())
        .when(cd_edge, |el| el.child(
            div().absolute().left(p.px(8.0)).top(p.px((y_of(22_050.0) - 16.0).max(0.0)))
                .text_size(p.text(10.4)).text_color(gpui::rgb(0xffffff)).child(t(loc, "spectrogram.cd_edge")),
        ))
        .when_some(cutoff, |el, hz| el.child(
            div().absolute().right(p.px(8.0)).top(p.px((y_of(hz as f32) - 16.0).max(0.0)))
                .text_size(p.text(10.4)).font_weight(FontWeight::SEMIBOLD).text_color(amber)
                .child(tf(loc, "spectrogram.cutoff", &[("khz", &format!("{:.1}", hz as f32 / 1000.0))])),
        ));

    let times = div().flex().justify_between().ml(p.px(44.0)).text_size(p.text(10.4)).text_color(p.muted)
        .children((0..5).map(|i| div().child(mmss(duration * i as f32 / 4.0))));

    let shadow: gpui::Hsla = Rgba { r: 0.0, g: 0.0, b: 0.0, a: 0.34 * t_anim }.into();
    Some(
        div()
            .id("spectro-drawer")
            .absolute().left(p.px(left)).right_0().bottom(p.px(layout.player_h)).h(p.px(DRAWER_H * t_anim))
            .overflow_hidden().rounded_t(p.r(14.0)).bg(p.modal).border_t(p.bw()).border_color(p.badge_border)
            .shadow(vec![gpui::BoxShadow { color: shadow, offset: point(px(0.0), px(-8.0 * t_anim)), blur_radius: px(24.0 * t_anim), spread_radius: px(-2.0) }])
            // Like the modal/karaoke overlays: nothing under the sheet scrolls or opens a context menu.
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(gpui::MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
            .child(
                div().absolute().left_0().right_0().top_0().h(p.px(DRAWER_H)).px(p.px(18.0)).pt(p.px(14.0 + (1.0 - t_anim) * 8.0))
                    .opacity(content_alpha).flex().flex_col().gap(p.px(10.0))
                    .child(header)
                    .child(badges)
                    .child(div().flex().child(labels).child(plot))
                    .child(times),
            )
            .into_any_element(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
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
            st.poll(VISIBLE);
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn request_then_poll_becomes_ready() {
        let wav = write_wav("ready");
        let mut st = SpectroState::default();
        st.request("a", wav.clone(), 1.0, CLAIMS, || {});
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
        st.request("x", "/nope/missing.flac".into(), 1.0, CLAIMS, move || flag.store(true, Ordering::SeqCst));
        settle(&mut st);
        assert!(woke.load(Ordering::SeqCst), "the paused UI loop only polls when woken");
    }

    #[test]
    fn pending_exposes_partial_columns() {
        let wav = write_wav_secs("live", 20);
        let mut st = SpectroState::default();
        st.request("l", wav.clone(), 20.0, CLAIMS, || {});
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
        st.request("v", wav.clone(), 1.0, CLAIMS, || {});
        settle(&mut st);
        let _ = std::fs::remove_file(&wav);
        let SpectroStatus::Ready(_, v) = st.status("v") else { panic!("not ready") };
        assert_eq!(v.findings, vec![orbis_analysis::spectro_verdict::Finding::Consistent], "silence: nothing to flag");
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
        st.request("x", "/nope/missing.flac".into(), 1.0, CLAIMS, || {});
        settle(&mut st);
        assert!(!st.is_pending());
        assert!(matches!(st.status("x"), SpectroStatus::Failed(_)));
    }

    #[test]
    fn switching_track_discards_stale_job() {
        let wav = write_wav("switch");
        let mut st = SpectroState::default();
        st.request("a", wav.clone(), 1.0, CLAIMS, || {});
        st.request("b", wav.clone(), 1.0, CLAIMS, || {});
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
            st.request(&format!("t{i}"), wav.clone(), 1.0, CLAIMS, || {});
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

    fn ids(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn neighbors_in_list() {
        let l = ids(&["a", "b", "c"]);
        assert_eq!(neighbors(&l, "b"), (Some("a".into()), Some("c".into())));
        assert_eq!(neighbors(&l, "a"), (None, Some("b".into())));
        assert_eq!(neighbors(&l, "c"), (Some("b".into()), None));
        assert_eq!(neighbors(&l, "x"), (None, None));
        assert_eq!(neighbors(&ids(&["a", "b", "a", "c"]), "a"), (None, Some("b".into())));
    }

    #[test]
    fn prefetch_job_takes_no_snapshots() {
        let wav = write_wav_secs("bg", 20);
        let mut st = SpectroState::default();
        st.request("bg", wav.clone(), 20.0, CLAIMS, || {});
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
    fn prefetch_waits_for_shown_then_runs_once() {
        let wav = write_wav("pf");
        let mut st = SpectroState::default();
        st.request("a", wav.clone(), 1.0, CLAIMS, || {});
        st.prefetch("a", Some(("b".into(), wav.clone(), 1.0, CLAIMS)), || {});
        assert!(matches!(st.status("b"), SpectroStatus::Missing), "shown track still analysing");
        settle(&mut st);
        st.prefetch("a", Some(("b".into(), wav.clone(), 1.0, CLAIMS)), || {});
        assert!(matches!(st.status("b"), SpectroStatus::Pending(_)));
        settle(&mut st);
        let _ = std::fs::remove_file(&wav);
        assert!(matches!(st.status("b"), SpectroStatus::Ready(..)));
        assert!(matches!(st.status("a"), SpectroStatus::Ready(..)));
    }

    #[test]
    fn prefetch_does_not_retry_a_failed_file() {
        let wav = write_wav("pf-fail");
        let mut st = SpectroState::default();
        st.request("a", wav.clone(), 1.0, CLAIMS, || {});
        settle(&mut st);
        st.prefetch("a", Some(("bad".into(), "/nope/x.flac".into(), 1.0, CLAIMS)), || {});
        settle(&mut st);
        assert!(matches!(st.status("bad"), SpectroStatus::Failed(_)));
        st.prefetch("a", Some(("bad".into(), "/nope/x.flac".into(), 1.0, CLAIMS)), || {});
        let _ = std::fs::remove_file(&wav);
        assert!(!st.is_pending(), "a broken next file must not be re-analysed every tick");
    }

    #[test]
    fn reopening_a_cached_track_protects_it_from_eviction() {
        let wav = write_wav("lru-touch");
        let mut st = SpectroState::default();
        for i in 0..8 {
            st.request(&format!("t{i}"), wav.clone(), 1.0, CLAIMS, || {});
            settle(&mut st);
        }
        st.request("t0", wav.clone(), 1.0, CLAIMS, || {}); // the drawer shows t0 again
        st.prefetch("t0", Some(("n".into(), wav.clone(), 1.0, CLAIMS)), || {});
        settle(&mut st);
        let _ = std::fs::remove_file(&wav);
        assert!(matches!(st.status("t0"), SpectroStatus::Ready(..)), "the shown track must not be evicted by its own prefetch");
        assert!(matches!(st.status("t1"), SpectroStatus::Missing));
    }

    fn trk(id: &str, album: &str, artist: &str) -> orbis_types::Track {
        orbis_types::Track {
            id: id.into(), title: id.into(), album: album.into(), artist: artist.into(), genre: String::new(),
            duration: 1.0, sample_rate: 44_100, bit_depth: 16, format: "FLAC".into(), is_lossy: false, is_dsd: false,
            wave: Vec::new(), cover_path: None, audio_path: PathBuf::from("x.flac"),
        }
    }

    #[test]
    fn browse_prefers_queue_then_real_album() {
        let tracks = vec![
            trk("a1", "Greatest Hits", "Queen"), trk("b1", "Greatest Hits", "ABBA"), trk("a2", "Greatest Hits", "Queen"),
            trk("u1", "Local Library", "X"), trk("u2", "Local Library", "Y"),
        ];
        assert_eq!(browse_list(&ids(&["u2", "a2"]), &tracks, "a2"), ids(&["u2", "a2"]), "queued: walk the queue");
        assert_eq!(browse_list(&[], &tracks, "a1"), ids(&["a1", "a2"]), "same title, other artist is another album");
        assert_eq!(browse_list(&[], &tracks, "u1"), ids(&["u1"]), "untagged files are not one giant album");
    }
}
