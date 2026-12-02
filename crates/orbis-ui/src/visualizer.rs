//! Full-window MilkDrop visualizer: lactea renders on wgpu/Metal into a native `CAMetalLayer` laid over the
//! content area. A 60Hz render thread draws it, so GPUI itself only repaints when the layout moves.

use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{AnyElement, InteractiveElement, IntoElement, MouseButton, ParentElement, Styled, Window, canvas, div, rgb};

#[derive(Default)]
pub struct VisualizerState {
    pub open: bool,
    /// Covers the whole window (sidebar and player bar too) and puts it in macOS full screen.
    pub fullscreen: bool,
    /// We put the window into full screen, so leaving the mode restores it.
    native_fs: bool,
    /// Full screen: the pointer reached the bottom edge, so the player bar slides up (0..1 eased in `bar_t`).
    bar_want: bool,
    bar_t: f32,
    bar_at: Option<std::time::Instant>,
    /// `]` / `[` was pressed: flash the next preset's name once it is on screen.
    announce: bool,
    /// Settings preset browser: the group shown (`FAVORITES` for the starred list) and its presets.
    pub browse: Option<&'static str>,
    pub browse_list: Vec<String>,
    pub filter: String,
    pub filter_active: bool,
    #[cfg(all(target_os = "macos", feature = "visualizer"))]
    stage: Option<std::rc::Rc<mac::Stage>>,
}

impl VisualizerState {
    pub const AVAILABLE: bool = cfg!(all(target_os = "macos", feature = "visualizer"));
    pub const FAVORITES: &'static str = "\u{2605}";

    pub fn clear_filter(&mut self) {
        self.filter.clear();
        self.filter_active = false;
    }
}

/// Keys that drive the open visualizer (fixed, not rebindable): key glyph, i18n label.
pub const KEYS: [(&str, &str); 6] =
    [("]", "viz.k_next"), ("[", "viz.k_prev"), ("L", "viz.k_lock"), ("H", "viz.k_fav"), ("F", "viz.k_full"), ("Esc", "viz.k_exit")];

/// `Group/Author - Title.milk` → `Author - Title`.
pub fn preset_label(rel: &str) -> &str {
    let file = rel.rsplit('/').next().unwrap_or(rel);
    file.strip_suffix(".milk").or_else(|| file.strip_suffix(".MILK")).unwrap_or(file)
}

impl OrbisApp {
    #[cfg(all(target_os = "macos", feature = "visualizer"))]
    fn viz_stage(&self) -> Option<&mac::Stage> {
        self.visualizer.stage.as_deref()
    }

    /// The preset on screen, as `Group/name.milk`.
    pub fn viz_current(&self) -> Option<String> {
        #[cfg(all(target_os = "macos", feature = "visualizer"))]
        {
            self.viz_stage().and_then(|s| s.current())
        }
        #[cfg(not(all(target_os = "macos", feature = "visualizer")))]
        {
            None
        }
    }

    /// Next/previous preset; stepping away from a locked preset unlocks it.
    pub(crate) fn viz_step(&mut self, forward: bool) {
        if self.session.visualizer_locked.take().is_some() {
            self.persist();
        }
        #[cfg(all(target_os = "macos", feature = "visualizer"))]
        if let Some(s) = self.viz_stage() {
            s.set_prefs(self.session.visualizer_favorites_only, &self.session.visualizer_favorites, None);
            if forward { s.next() } else { s.prev() }
        }
        self.visualizer.announce = true;
        #[cfg(not(all(target_os = "macos", feature = "visualizer")))]
        let _ = forward;
    }

    /// Feedback for a key pressed while the visualizer is open: the native pill on top of it, plus the
    /// regular toast (it lands in the notification history and shows once the visualizer closes).
    fn viz_flash(&mut self, text: String, success: bool) {
        #[cfg(all(target_os = "macos", feature = "visualizer"))]
        if let Some(s) = self.viz_stage() {
            s.flash(&text);
        }
        if success { self.toast_success(text) } else { self.notify_toast(text) }
    }

    pub(crate) fn viz_toggle_fullscreen(&mut self) {
        self.visualizer.fullscreen = !self.visualizer.fullscreen;
    }

    /// Full screen: touching the bottom edge reveals the player bar; leaving its area hides it again.
    pub(crate) fn viz_pointer(&mut self, y: f32, viewport_h: f32) -> bool {
        if !self.visualizer.fullscreen {
            return false;
        }
        let bar_h = self.layout.player_h * self.engine_ui.theme_metrics.zoom;
        let want = if self.visualizer.bar_want { y >= viewport_h - bar_h - 12.0 } else { y >= viewport_h - 15.0 };
        want != std::mem::replace(&mut self.visualizer.bar_want, want)
    }

    /// Eases the player-bar reveal; `true` while it moves (frames keep coming at display rate).
    pub(crate) fn step_viz_bar(&mut self, now: std::time::Instant) -> bool {
        let v = &mut self.visualizer;
        let target = if v.fullscreen && v.bar_want { 1.0 } else { 0.0 };
        if (v.bar_t - target).abs() < 0.001 {
            v.bar_t = target;
            v.bar_at = None;
            return false;
        }
        let dt = v.bar_at.map_or(1.0 / 120.0, |t| now.duration_since(t).as_secs_f32()).min(1.0 / 30.0);
        v.bar_at = Some(now);
        v.bar_t += (target - v.bar_t) * (1.0 - (-14.0 * dt).exp());
        true
    }

    pub(crate) fn viz_toggle_lock(&mut self) {
        self.session.visualizer_locked = match self.session.visualizer_locked.take() {
            Some(_) => None,
            None => self.viz_current(),
        };
        self.persist();
        let loc = self.session.locale;
        let msg = match &self.session.visualizer_locked {
            Some(rel) => format!("\u{1F512} {} · {}", crate::i18n::t(loc, "viz.locked_toast"), preset_label(rel)),
            None => crate::i18n::t(loc, "viz.unlocked_toast").to_string(),
        };
        self.viz_flash(msg, false);
    }

    /// `H`: stars or unstars the preset on screen, with a toast either way.
    pub(crate) fn viz_favorite_current(&mut self) {
        let loc = self.session.locale;
        let Some(rel) = self.viz_current() else {
            self.viz_flash(crate::i18n::t(loc, "viz.fav_none").to_string(), false);
            return;
        };
        let added = !self.session.visualizer_favorites.contains(&rel);
        self.viz_toggle_favorite(&rel);
        let key = if added { "viz.fav_added" } else { "viz.fav_removed" };
        self.viz_flash(format!("{} {} · {}", if added { "\u{2665}" } else { "\u{2661}" }, crate::i18n::t(loc, key), preset_label(&rel)), added);
    }

    /// Opens the visualizer on `rel` and keeps it there.
    pub(crate) fn viz_play(&mut self, rel: String) {
        self.session.visualizer_locked = Some(rel);
        self.persist();
        if !self.visualizer.open {
            self.toggle_visualizer();
        }
    }

    pub(crate) fn viz_toggle_favorite(&mut self, rel: &str) {
        let favs = &mut self.session.visualizer_favorites;
        match favs.iter().position(|f| f == rel) {
            Some(i) => {
                favs.remove(i);
            }
            None => favs.push(rel.to_string()),
        }
        if self.visualizer.browse == Some(VisualizerState::FAVORITES) {
            self.visualizer.browse_list = self.session.visualizer_favorites.clone();
        }
        self.persist();
    }

    /// `true` when the preset on screen changed since the last call (the titlebar label must repaint).
    pub(crate) fn viz_poll(&mut self) -> bool {
        #[cfg(all(target_os = "macos", feature = "visualizer"))]
        {
            let Some(s) = self.viz_stage() else { return false };
            s.tick_hud();
            let changed = s.take_changed();
            // After `]` / `[`, name the preset that actually landed (the render thread picks it).
            if changed
                && std::mem::take(&mut self.visualizer.announce)
                && let Some(rel) = self.viz_current()
                && let Some(s) = self.viz_stage()
            {
                let group = rel.split('/').next().unwrap_or_default().to_uppercase();
                s.flash(&format!("{group} · {}", preset_label(&rel)));
            }
            changed
        }
        #[cfg(not(all(target_os = "macos", feature = "visualizer")))]
        {
            false
        }
    }

    /// Shows a group's presets (or the starred ones) in the Settings browser; the same name again closes it.
    pub(crate) fn viz_browse(&mut self, group: &'static str, cx: &mut gpui::Context<Self>) {
        self.visualizer.clear_filter();
        if self.visualizer.browse == Some(group) {
            self.visualizer.browse = None;
            self.visualizer.browse_list = Vec::new();
            return;
        }
        self.visualizer.browse = Some(group);
        self.visualizer.browse_list = Vec::new();
        if group == VisualizerState::FAVORITES {
            self.visualizer.browse_list = self.session.visualizer_favorites.clone();
            return;
        }
        #[cfg(all(target_os = "macos", feature = "visualizer"))]
        cx.spawn(async move |this, cx| {
            // ~1-2k file names: listed off the UI thread.
            let list = cx.background_executor().spawn(async move { presets::group_presets(group) }).await;
            let _ = this.update(cx, |app, cx| {
                if app.visualizer.browse == Some(group) {
                    app.visualizer.browse_list = list;
                    cx.notify();
                }
            });
        })
        .detach();
        #[cfg(not(all(target_os = "macos", feature = "visualizer")))]
        let _ = cx;
    }

    pub(crate) fn toggle_visualizer(&mut self) {
        if !self.session.visualizer_enabled && !self.visualizer.open {
            return;
        }
        self.visualizer.open = !self.visualizer.open;
        if self.visualizer.open {
            self.karaoke_open = false;
        }
    }

    /// Starts the GPU stage when the overlay opens, drops it (and its layer) when it closes, and hides the
    /// layer while a popover or modal would otherwise sit underneath it.
    pub(crate) fn sync_visualizer(&mut self, window: &Window) {
        if !self.session.visualizer_enabled {
            self.visualizer.open = false;
        }
        if !self.visualizer.open {
            self.visualizer.fullscreen = false;
        }
        if !self.visualizer.fullscreen {
            self.visualizer.bar_want = false;
        }
        if self.visualizer.fullscreen != self.visualizer.native_fs {
            // Only undo a full screen we entered; one the user chose before opening stays.
            if !self.visualizer.fullscreen {
                if window.is_fullscreen() {
                    window.toggle_fullscreen();
                }
                self.visualizer.native_fs = false;
            } else if !window.is_fullscreen() {
                window.toggle_fullscreen();
                self.visualizer.native_fs = true;
            }
        }
        #[cfg(all(target_os = "macos", feature = "visualizer"))]
        {
            if !self.visualizer.open || self.audio.is_remote() {
                self.visualizer.stage = None;
                return;
            }
            if self.visualizer.stage.is_none() {
                self.visualizer.stage = mac::Stage::new(window, self.audio.handle(), self.audio.device_rate).map(std::rc::Rc::new);
            }
            let covered = self.modal.is_some() || self.output_picker.open || self.avatar_menu_open || self.notif_open || self.has_popover_menu();
            if let Some(s) = &self.visualizer.stage {
                s.set_preset_secs(self.session.visualizer_secs);
                s.set_prefs(self.session.visualizer_favorites_only, &self.session.visualizer_favorites, self.session.visualizer_locked.as_ref());
                s.set_hidden(covered);
            }
        }
        #[cfg(not(all(target_os = "macos", feature = "visualizer")))]
        let _ = window;
    }
}

/// Black panel from the window top to the player bar (or the whole window in full screen); its canvas tells the native layer where to sit.
pub fn render_visualizer_overlay(app: &OrbisApp, p: Palette) -> AnyElement {
    let full = app.visualizer.fullscreen;
    // Ease-out: the bar rises quickly and settles.
    let reveal = {
        let t = app.visualizer.bar_t;
        1.0 - (1.0 - t) * (1.0 - t)
    };
    let left = if app.layout.sidebar_pinned() && !full { app.layout.sidebar_w } else { 0.0 };
    #[cfg(all(target_os = "macos", feature = "visualizer"))]
    let stage = app.visualizer.stage.clone();
    div()
        .id("visualizer-overlay")
        .occlude()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
        // Up through the titlebar row in both modes; full screen also covers the sidebar and player bar.
        .absolute()
        .top_0()
        .left(p.px(left))
        .right_0()
        .bottom(p.px(if full { app.layout.player_h * reveal } else { app.layout.player_h }))
        .bg(rgb(0x000000))
        .child(
            canvas(
                |_, _, _| {},
                move |bounds, _, window, _| {
                    #[cfg(all(target_os = "macos", feature = "visualizer"))]
                    if let Some(s) = &stage {
                        s.place(bounds, window.scale_factor());
                    }
                    #[cfg(not(all(target_os = "macos", feature = "visualizer")))]
                    let _ = (bounds, window);
                },
            )
            .size_full(),
        )
        .into_any_element()
}

#[cfg(all(target_os = "macos", feature = "visualizer"))]
pub(crate) mod presets {
    //! Preset groups on disk: one folder per pack group under Application Support. The folders are the only
    //! state; Settings installs or removes whole groups and the visualizer rescans when `generation` moves.

    use std::collections::BTreeSet;
    use std::path::{Path, PathBuf};
    use std::process::Command;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicU64, Ordering};

    /// projectM's curated pack, pinned to a commit so a changed upstream can't swap what we unpack.
    const URL: &str = "https://codeload.github.com/projectM-visualizer/presets-cream-of-the-crop/zip/0180df21f5e0bd39b9060cc5de420ed2f1f9e509";

    pub struct Group {
        pub name: &'static str,
        pub desc_key: &'static str,
        pub count: u16,
        /// Unpacked size in tenths of a MB, measured on the pinned commit.
        pub tenth_mb: u16,
    }

    pub const GROUPS: [Group; 10] = [
        Group { name: "Hypnotic", desc_key: "viz.group.hypnotic", count: 280, tenth_mb: 33 },
        Group { name: "Supernova", desc_key: "viz.group.supernova", count: 380, tenth_mb: 34 },
        Group { name: "Particles", desc_key: "viz.group.particles", count: 389, tenth_mb: 52 },
        Group { name: "Sparkle", desc_key: "viz.group.sparkle", count: 797, tenth_mb: 87 },
        Group { name: "Geometric", desc_key: "viz.group.geometric", count: 1027, tenth_mb: 125 },
        Group { name: "Fractal", desc_key: "viz.group.fractal", count: 1354, tenth_mb: 125 },
        Group { name: "Waveform", desc_key: "viz.group.waveform", count: 1279, tenth_mb: 117 },
        Group { name: "Drawing", desc_key: "viz.group.drawing", count: 1143, tenth_mb: 145 },
        Group { name: "Reaction", desc_key: "viz.group.reaction", count: 1791, tenth_mb: 183 },
        Group { name: "Dancer", desc_key: "viz.group.dancer", count: 1351, tenth_mb: 206 },
    ];
    /// Installed on first open: the four lightest groups (~1.8k presets, ~21 MB of 9.8k / 117 MB).
    const DEFAULT: [&str; 4] = ["Hypnotic", "Supernova", "Particles", "Sparkle"];

    #[derive(Default)]
    struct Job {
        pending: BTreeSet<&'static str>,
        /// Groups the running download is unpacking right now.
        active: BTreeSet<&'static str>,
        running: bool,
        error: Option<String>,
    }

    static JOB: Mutex<Job> = Mutex::new(Job { pending: BTreeSet::new(), active: BTreeSet::new(), running: false, error: None });
    static GENERATION: AtomicU64 = AtomicU64::new(0);

    #[derive(Clone, Copy, PartialEq, Eq)]
    pub enum State {
        Installed,
        Installing,
        Absent,
    }

    fn job() -> std::sync::MutexGuard<'static, Job> {
        JOB.lock().unwrap_or_else(|e| e.into_inner())
    }
    pub fn root() -> PathBuf {
        orbis_db::OrbisStore::app_support_dir().join("visualizer-presets")
    }
    pub fn generation() -> u64 {
        GENERATION.load(Ordering::Relaxed)
    }
    pub fn busy() -> bool {
        job().running
    }
    pub fn last_error() -> Option<String> {
        job().error.clone()
    }

    pub fn state(name: &str) -> State {
        let j = job();
        if j.pending.contains(name) || j.active.contains(name) {
            State::Installing
        } else if root().join(name).is_dir() {
            State::Installed
        } else {
            State::Absent
        }
    }

    /// Queues a group; `true` when the caller must run [`run_pending`] on a background thread.
    pub fn add(name: &'static str) -> bool {
        let mut j = job();
        j.error = None;
        j.pending.insert(name);
        !std::mem::replace(&mut j.running, true)
    }

    /// Removes a group from disk at background priority; the folder is renamed first so it vanishes at once.
    pub fn remove(name: &'static str) {
        job().pending.remove(name);
        let dir = root().join(name);
        let trash = root().join(format!(".trash-{name}-{}", std::process::id()));
        if std::fs::rename(&dir, &trash).is_ok() {
            GENERATION.fetch_add(1, Ordering::Relaxed);
            std::thread::spawn(move || {
                let _ = std::fs::remove_dir_all(trash);
            });
        }
    }

    /// Installs the default groups the first time the visualizer opens; `true` if a job must run.
    /// The root only appears once a download succeeded, so a failed first run seeds again next time.
    pub fn seed_defaults() -> bool {
        if root().exists() {
            return false;
        }
        DEFAULT.iter().fold(false, |run, g| add(g) | run)
    }

    /// Downloads the pack once per batch and unpacks every queued group, until the queue is empty.
    pub fn run_pending() {
        loop {
            let batch = {
                let mut j = job();
                if j.pending.is_empty() {
                    j.running = false;
                    j.active.clear();
                    return;
                }
                j.active = std::mem::take(&mut j.pending);
                j.active.clone()
            };
            if let Err(e) = install(&batch) {
                eprintln!("orbis: visualizer presets: {e}");
                job().error = Some(e.to_string());
            }
            job().active.clear();
            GENERATION.fetch_add(1, Ordering::Relaxed);
        }
    }

    fn install(groups: &BTreeSet<&'static str>) -> std::io::Result<()> {
        let r = root();
        // Scratch folder beside the root (not in it), so a failed download leaves no root behind and a killed
        // one never looks installed; each group then moves in whole.
        let tmp = r.with_extension("part");
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp)?;
        let res = (|| {
            let zip = tmp.join("pack.zip");
            download(&zip)?;
            // `taskpolicy -b`: background CPU/IO tier, so unpacking thousands of files never competes with the UI.
            let mut unzip = Command::new("/usr/sbin/taskpolicy");
            unzip.args(["-b", "/usr/bin/unzip", "-qq"]).arg(&zip);
            unzip.args(groups.iter().map(|g| format!("*/{g}/*"))).arg("-d").arg(&tmp);
            run(&mut unzip)?;
            // The zip's single top folder is `presets-cream-of-the-crop-<sha>`.
            let top = std::fs::read_dir(&tmp)?.flatten().map(|e| e.path()).find(|p| p.is_dir()).ok_or_else(|| std::io::Error::other("empty pack"))?;
            std::fs::create_dir_all(&r)?;
            for g in groups {
                let dest = r.join(g);
                if !dest.exists() {
                    std::fs::rename(top.join(g), dest)?;
                }
            }
            Ok(())
        })();
        let _ = std::fs::remove_dir_all(&tmp);
        res
    }

    /// In-process HTTPS (rustls, like the rest of the app): the system `curl` failed TLS inside the app bundle.
    fn download(zip: &Path) -> std::io::Result<()> {
        orbis_catalog::ensure_tls_provider();
        let rt = orbis_control::TokioRuntimeHost::start().map_err(std::io::Error::other)?;
        let bytes = rt
            .block_on(async {
                let client = reqwest::Client::builder()
                    .connect_timeout(std::time::Duration::from_secs(15))
                    .read_timeout(std::time::Duration::from_secs(60))
                    .user_agent(orbis_catalog::USER_AGENT)
                    .build()
                    .map_err(|e| e.to_string())?;
                let resp = client.get(URL).send().await.map_err(|e| e.to_string())?;
                if !resp.status().is_success() {
                    return Err(format!("HTTP {}", resp.status()));
                }
                // The pinned pack is ~33 MB; refuse anything far larger instead of filling the disk.
                orbis_catalog::read_response_bounded(resp, 96 << 20).await
            })
            .map_err(std::io::Error::other)?;
        std::fs::write(zip, bytes)
    }

    fn run(cmd: &mut Command) -> std::io::Result<()> {
        let st = cmd.status()?;
        if st.success() { Ok(()) } else { Err(std::io::Error::other(format!("{:?} exited with {st}", cmd.get_args().nth(1).unwrap_or_default()))) }
    }

    /// One group's presets as `Group/name.milk`, sorted by name.
    pub fn group_presets(group: &str) -> Vec<String> {
        let mut out = Vec::new();
        walk(&root().join(group), &mut out);
        let r = root();
        let mut rel: Vec<String> = out.iter().filter_map(|p| p.strip_prefix(&r).ok()).map(|p| p.to_string_lossy().into_owned()).collect();
        rel.sort_by_key(|s| s.to_lowercase());
        rel
    }

    /// Every installed `.milk` file (hidden scratch and trash folders skipped).
    pub fn list() -> Vec<PathBuf> {
        let mut out = Vec::new();
        walk(&root(), &mut out);
        out
    }

    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let p = e.path();
            if e.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            if p.is_dir() {
                walk(&p, out);
            } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("milk")) {
                out.push(p);
            }
        }
    }
}

#[cfg(all(target_os = "macos", feature = "visualizer"))]
#[allow(deprecated, unexpected_cfgs)]
mod mac {
    use cocoa::base::{NO, YES, id};
    use cocoa::foundation::{NSPoint, NSRect, NSSize};
    use gpui::{Bounds, Pixels};
    use lactea::{Engine, EngineConfig, FrameClock, Transition};
    use objc::{class, msg_send, sel, sel_impl};
    use orbis_control::CoreHandle;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use std::cell::{Cell, RefCell};
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use std::sync::mpsc::{Receiver, Sender};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    const BLEND_SECS: f64 = 3.0;
    /// shortcut: the drawable is capped at ~720p and stretched to fit (MilkDrop is soft anyway), which keeps the
    /// shared GPU free for the UI; raise it only if a weak GPU still shows no UI frame drops.
    const MAX_PIXELS: f64 = 1280.0 * 720.0;

    const QOS_CLASS_UTILITY: u32 = 0x11;
    unsafe extern "C" {
        fn pthread_set_qos_class_self_np(qos: u32, relpri: i32) -> i32;
    }

    struct Shared {
        /// Drawable size packed as `w << 32 | h`; 0 until the overlay has been laid out.
        size: AtomicU64,
        hidden: AtomicBool,
        stop: AtomicBool,
        preset_secs: AtomicU64,
        /// The preset on screen (`Group/name.milk`), bumped through `current_gen` on every change.
        current: Mutex<Option<String>>,
        current_gen: AtomicU64,
    }

    /// What the user chose in Settings / the titlebar, mirrored to the render thread.
    #[derive(Clone, Default)]
    pub struct Prefs {
        pub favorites_only: bool,
        pub favorites: Vec<String>,
        pub locked: Option<String>,
    }

    enum Cmd {
        Prefs(Prefs),
        Next,
        Prev,
    }
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Pick {
        Locked,
        Next,
        Prev,
    }

    /// Which preset goes on screen next: lock, history (`[` / `]`) and random rotation. Pure, so it is tested
    /// without a GPU; the render loop only reads files and calls lactea.
    #[derive(Default)]
    struct Rotation {
        back: Vec<PathBuf>,
        fwd: Vec<PathBuf>,
        current: Option<PathBuf>,
        /// The lock already attempted: a locked preset that fails to load is not retried every frame.
        lock_tried: Option<String>,
        rng: u64,
    }

    impl Rotation {
        /// New prefs from the UI: load the newly locked preset, unless it is the one already on screen.
        fn on_prefs(&self, old: &Prefs, new: &Prefs, root: &Path) -> Option<Pick> {
            let lock = new.locked.as_ref().filter(|_| new.locked != old.locked)?;
            (self.current.as_ref() != Some(&root.join(lock))).then_some(Pick::Locked)
        }

        /// What the clock asks for when no key or pref did.
        fn due(&self, prefs: &Prefs, time_up: bool, have_list: bool) -> Option<Pick> {
            if prefs.locked.is_some() {
                (self.current.is_none() && prefs.locked != self.lock_tried).then_some(Pick::Locked)
            } else {
                (time_up && have_list).then_some(Pick::Next)
            }
        }

        fn path(&mut self, pick: Pick, prefs: &Prefs, root: &Path, list: &[PathBuf]) -> Option<PathBuf> {
            match pick {
                Pick::Locked => {
                    self.lock_tried.clone_from(&prefs.locked);
                    prefs.locked.as_ref().map(|r| root.join(r))
                }
                Pick::Prev => self.back.last().cloned(),
                Pick::Next => self.fwd.last().cloned().or_else(|| {
                    // Favourites from a removed group are skipped; none left means the whole list.
                    let favs: Vec<PathBuf> =
                        if prefs.favorites_only { prefs.favorites.iter().map(|r| root.join(r)).filter(|p| list.contains(p)).collect() } else { Vec::new() };
                    let pool: &[PathBuf] = if favs.is_empty() { list } else { &favs };
                    if pool.is_empty() {
                        return None;
                    }
                    self.rng ^= self.rng << 13;
                    self.rng ^= self.rng >> 7;
                    self.rng ^= self.rng << 17;
                    let mut i = (self.rng % pool.len() as u64) as usize;
                    if pool.len() > 1 && self.current.as_ref() == Some(&pool[i]) {
                        i = (i + 1) % pool.len();
                    }
                    Some(pool[i].clone())
                }),
            }
        }

        /// `path` is on screen now: move the history the way the pick went.
        fn landed(&mut self, pick: Pick, path: PathBuf) {
            match pick {
                Pick::Prev => {
                    self.back.pop();
                    self.fwd.extend(self.current.take());
                }
                Pick::Next if self.fwd.last() == Some(&path) => {
                    self.fwd.pop();
                    self.back.extend(self.current.take());
                }
                _ => {
                    self.back.extend(self.current.take());
                    if self.back.len() > 64 {
                        self.back.remove(0);
                    }
                }
            }
            self.current = Some(path);
        }
    }

    /// Main-thread handle: owns the native view; the render thread owns every GPU object.
    pub struct Stage {
        view: id,
        parent: id,
        shared: Arc<Shared>,
        core: CoreHandle,
        last_frame: Cell<[f64; 4]>,
        tx: Sender<Cmd>,
        sent: RefCell<Option<Prefs>>,
        seen_gen: Cell<u64>,
        /// Flash pill (container, label), created on first use as subviews of `view`.
        hud: Cell<Option<(id, id)>>,
        hud_until: Cell<Option<Instant>>,
    }

    impl Stage {
        pub fn new(window: &gpui::Window, core: CoreHandle, sample_rate: u32) -> Option<Self> {
            let handle = HasWindowHandle::window_handle(window).ok()?;
            let RawWindowHandle::AppKit(h) = handle.as_raw() else { return None };
            let parent = h.ns_view.as_ptr() as id;
            let (view, layer) = unsafe {
                let layer: id = msg_send![class!(CAMetalLayer), layer];
                let view: id = msg_send![class!(NSView), alloc];
                let view: id = msg_send![view, initWithFrame: NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(1.0, 1.0))];
                let _: () = msg_send![view, setLayer: layer];
                let _: () = msg_send![view, setWantsLayer: YES];
                let _: () = msg_send![parent, addSubview: view];
                (view, layer)
            };
            let shared = Arc::new(Shared {
                size: AtomicU64::new(0),
                hidden: AtomicBool::new(false),
                stop: AtomicBool::new(false),
                preset_secs: AtomicU64::new(20),
                current: Mutex::new(None),
                current_gen: AtomicU64::new(0),
            });
            let (tx, rx) = std::sync::mpsc::channel();
            // The thread owns one retain on the layer, so it outlives the view when the overlay closes first.
            let _: id = unsafe { msg_send![layer, retain] };
            let layer_addr = layer as usize; // raw pointers aren't Send
            let sh = Arc::clone(&shared);
            let capture = core.clone();
            let spawned = std::thread::Builder::new().name("orbis-visualizer".into()).spawn(move || {
                // Utility QoS: the scheduler always prefers the UI and audio threads over this one.
                unsafe {
                    pthread_set_qos_class_self_np(QOS_CLASS_UTILITY, 0);
                }
                if let Err(e) = render_loop(layer_addr, &sh, &rx, core, sample_rate) {
                    eprintln!("orbis: visualizer stopped: {e}");
                }
                let _: () = unsafe { msg_send![layer_addr as id, release] };
            });
            if spawned.is_err() {
                // Nothing will release the layer or ever stop capturing: undo everything set up above.
                unsafe {
                    let _: () = msg_send![layer, release];
                    let _: () = msg_send![view, removeFromSuperview];
                    let _: () = msg_send![view, release];
                }
                return None;
            }
            capture.set_pcm_capture(true);
            Some(Self {
                view,
                parent,
                shared,
                core: capture,
                last_frame: Cell::new([0.0; 4]),
                tx,
                sent: RefCell::new(None),
                seen_gen: Cell::new(0),
                hud: Cell::new(None),
                hud_until: Cell::new(None),
            })
        }

        /// Moves the layer onto the overlay's bounds (GPUI: top-left origin, logical points).
        pub fn place(&self, b: Bounds<Pixels>, scale: f32) {
            let (x, y, w, hgt) =
                (f64::from(f32::from(b.origin.x)), f64::from(f32::from(b.origin.y)), f64::from(f32::from(b.size.width)), f64::from(f32::from(b.size.height)));
            let frame = [x, y, w, hgt];
            if self.last_frame.get() != frame {
                self.last_frame.set(frame);
                unsafe {
                    let flipped: bool = msg_send![self.parent, isFlipped];
                    let pb: NSRect = msg_send![self.parent, bounds];
                    let ny = if flipped { y } else { pb.size.height - y - hgt };
                    let _: () = msg_send![self.view, setFrame: NSRect::new(NSPoint::new(x, ny), NSSize::new(w, hgt))];
                }
            }
            let (mut pw, mut ph) = (w * f64::from(scale), hgt * f64::from(scale));
            let k = (MAX_PIXELS / (pw * ph).max(1.0)).sqrt().min(1.0);
            (pw, ph) = ((pw * k).round().max(1.0), (ph * k).round().max(1.0));
            self.shared.size.store(((pw as u64) << 32) | ph as u64, Ordering::Relaxed);
        }

        pub fn set_preset_secs(&self, secs: u16) {
            self.shared.preset_secs.store(u64::from(secs.max(5)), Ordering::Relaxed);
        }

        /// Sends the prefs when they differ from what the render thread already has (no allocation otherwise).
        pub fn set_prefs(&self, favorites_only: bool, favorites: &[String], locked: Option<&String>) {
            let same =
                self.sent.borrow().as_ref().is_some_and(|s| s.favorites_only == favorites_only && s.favorites == favorites && s.locked.as_ref() == locked);
            if !same {
                let p = Prefs { favorites_only, favorites: favorites.to_vec(), locked: locked.cloned() };
                *self.sent.borrow_mut() = Some(p.clone());
                let _ = self.tx.send(Cmd::Prefs(p));
            }
        }

        pub fn next(&self) {
            let _ = self.tx.send(Cmd::Next);
        }
        pub fn prev(&self) {
            let _ = self.tx.send(Cmd::Prev);
        }
        pub fn current(&self) -> Option<String> {
            self.shared.current.lock().ok()?.clone()
        }

        /// `true` once per change of the preset on screen (the titlebar label then repaints).
        pub fn take_changed(&self) -> bool {
            let g = self.shared.current_gen.load(Ordering::Relaxed);
            g != self.seen_gen.replace(g)
        }

        /// Shows `text` in a pill at the top of the visualizer for ~1.8s. GPUI toasts sit under this
        /// layer, so feedback for keys pressed while it is open has to be drawn natively.
        pub fn flash(&self, text: &str) {
            use cocoa::foundation::NSString;
            unsafe {
                if self.hud.get().is_none() {
                    let pill: id = msg_send![class!(NSView), alloc];
                    let pill: id = msg_send![pill, initWithFrame: NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(10.0, 10.0))];
                    let _: () = msg_send![pill, setWantsLayer: YES];
                    let layer: id = msg_send![pill, layer];
                    let bg: id = msg_send![class!(NSColor), colorWithSRGBRed: 0.0f64 green: 0.0f64 blue: 0.0f64 alpha: 0.62f64];
                    let cg: *mut std::ffi::c_void = msg_send![bg, CGColor];
                    let _: () = msg_send![layer, setBackgroundColor: cg];
                    let _: () = msg_send![layer, setCornerRadius: 14.0f64];
                    let empty = NSString::alloc(cocoa::base::nil).init_str("");
                    let label: id = msg_send![class!(NSTextField), labelWithString: empty];
                    let _: () = msg_send![empty, release];
                    let font: id = msg_send![class!(NSFont), systemFontOfSize: 13.0f64 weight: 0.23f64];
                    let white: id = msg_send![class!(NSColor), whiteColor];
                    let _: () = msg_send![label, setFont: font];
                    let _: () = msg_send![label, setTextColor: white];
                    let _: () = msg_send![pill, addSubview: label];
                    let _: () = msg_send![self.view, addSubview: pill];
                    let _: () = msg_send![pill, release];
                    self.hud.set(Some((pill, label)));
                }
                let Some((pill, label)) = self.hud.get() else { return };
                let s = NSString::alloc(cocoa::base::nil).init_str(text);
                let _: () = msg_send![label, setStringValue: s];
                let _: () = msg_send![s, release];
                let _: () = msg_send![label, sizeToFit];
                let lf: NSRect = msg_send![label, frame];
                let [_, _, vw, vh] = self.last_frame.get();
                let (w, h) = ((lf.size.width + 32.0).min(vw - 24.0), lf.size.height + 14.0);
                let _: () = msg_send![label, setFrame: NSRect::new(NSPoint::new(16.0, 7.0), NSSize::new(w - 32.0, lf.size.height))];
                // The host view is not flipped: y counts from the bottom.
                let _: () = msg_send![pill, setFrame: NSRect::new(NSPoint::new(((vw - w) / 2.0).max(12.0), vh - h - 20.0), NSSize::new(w, h))];
                let _: () = msg_send![pill, setHidden: NO];
            }
            self.hud_until.set(Some(Instant::now() + Duration::from_millis(1800)));
        }

        /// Hides the flash pill once its time is up; called on every UI tick while the visualizer is open.
        pub fn tick_hud(&self) {
            if self.hud_until.get().is_some_and(|t| Instant::now() >= t) {
                self.hud_until.set(None);
                if let Some((pill, _)) = self.hud.get() {
                    unsafe {
                        let _: () = msg_send![pill, setHidden: YES];
                    }
                }
            }
        }

        pub fn set_hidden(&self, hidden: bool) {
            if self.shared.hidden.swap(hidden, Ordering::Relaxed) != hidden {
                unsafe {
                    let _: () = msg_send![self.view, setHidden: if hidden { YES } else { NO }];
                }
            }
        }
    }

    impl Drop for Stage {
        fn drop(&mut self) {
            // No join: a preset compile or a drawable wait could stall the UI. The thread sees `stop` within
            // one frame and frees the GPU objects itself; wgpu holds its own retain on the layer until then.
            self.shared.stop.store(true, Ordering::Relaxed);
            self.core.set_pcm_capture(false);
            unsafe {
                let _: () = msg_send![self.view, removeFromSuperview];
                let _: () = msg_send![self.view, release];
            }
        }
    }

    /// wgpu's native futures are ready on the first poll; anything else means the GPU said no.
    fn ready<F: std::future::Future>(f: F) -> Option<F::Output> {
        let mut f = std::pin::pin!(f);
        match f.as_mut().poll(&mut std::task::Context::from_waker(std::task::Waker::noop())) {
            std::task::Poll::Ready(v) => Some(v),
            std::task::Poll::Pending => None,
        }
    }

    fn render_loop(layer_addr: usize, sh: &Shared, rx: &Receiver<Cmd>, core: CoreHandle, sample_rate: u32) -> Result<(), String> {
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor { backends: wgpu::Backends::METAL, ..wgpu::InstanceDescriptor::new_without_display_handle() });
        let surface =
            unsafe { instance.create_surface_unsafe(wgpu::SurfaceTargetUnsafe::CoreAnimationLayer(layer_addr as *mut _)) }.map_err(|e| e.to_string())?;
        let adapter = ready(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            compatible_surface: Some(&surface),
            ..Default::default()
        }))
        .ok_or("adapter pending")?
        .map_err(|e| e.to_string())?;
        let (device, queue) = ready(adapter.request_device(&Default::default())).ok_or("device pending")?.map_err(|e| e.to_string())?;
        let mut config = surface.get_default_config(&adapter, 64, 64).ok_or("surface unsupported")?;
        config.format = config.format.remove_srgb_suffix();
        config.present_mode = wgpu::PresentMode::Fifo;
        let mut engine = Engine::new(
            &device,
            &queue,
            EngineConfig {
                width: 64,
                height: 64,
                output_format: config.format,
                sample_rate: sample_rate.max(8_000),
                preset_duration: sh.preset_secs.load(Ordering::Relaxed) as f64,
                ..Default::default()
            },
        )
        .map_err(|e| e.to_string())?;
        engine.load_idle_preset().map_err(|e| e.to_string())?;

        let started = Instant::now();
        let (mut frame, mut cursor, mut pcm) = (0_u32, 0_u64, Vec::new());
        let mut next_switch = 0.0_f64;
        let mut configured = 0_u64;
        let mut list: Vec<PathBuf> = Vec::new();
        let root = super::presets::root();
        let mut prefs = Prefs::default();
        let mut rot = Rotation { rng: started.elapsed().as_nanos() as u64 | 1, ..Default::default() };
        let mut seen_gen = u64::MAX;
        let mut preset_rx: Option<Receiver<Vec<PathBuf>>> = None;
        // Drop audio queued before the overlay opened.
        core.meter_pcm_since(&mut cursor, &mut pcm);
        pcm.clear();
        while !sh.stop.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(16));
            let size = sh.size.load(Ordering::Relaxed);
            if size == 0 || sh.hidden.load(Ordering::Relaxed) {
                continue;
            }
            if size != configured {
                configured = size;
                (config.width, config.height) = ((size >> 32) as u32, size as u32);
                surface.configure(&device, &config);
                engine.resize(config.width, config.height).map_err(|e| e.to_string())?;
            }
            core.meter_pcm_since(&mut cursor, &mut pcm);
            if !pcm.is_empty() {
                engine.push_pcm_f32(&pcm, 2);
                pcm.clear();
            }
            let time = started.elapsed().as_secs_f64();
            // Rescan off this thread whenever Settings (or the first-run seed) changed the installed groups.
            let generation = super::presets::generation();
            if generation != seen_gen && preset_rx.is_none() {
                seen_gen = generation;
                let (tx, rx) = std::sync::mpsc::channel();
                std::thread::spawn(move || {
                    if super::presets::seed_defaults() {
                        super::presets::run_pending();
                    }
                    let _ = tx.send(super::presets::list());
                });
                preset_rx = Some(rx);
            }
            if let Some(l) = preset_rx.as_ref().and_then(|rx| rx.try_recv().ok()) {
                let first = list.is_empty();
                list = l;
                preset_rx = None;
                if first {
                    next_switch = 0.0;
                }
            }
            let mut want = None;
            while let Ok(cmd) = rx.try_recv() {
                match cmd {
                    Cmd::Prefs(p) => {
                        want = rot.on_prefs(&prefs, &p, &root).or(want);
                        prefs = p;
                    }
                    Cmd::Next => want = Some(Pick::Next),
                    Cmd::Prev => want = Some(Pick::Prev),
                }
            }
            let want = want.or_else(|| rot.due(&prefs, time >= next_switch, !list.is_empty()));
            if let Some(pick) = want {
                next_switch = time + sh.preset_secs.load(Ordering::Relaxed) as f64;
                // A preset lactea can't read or compile keeps the current one running; the next slot tries another.
                if let Some(path) = rot.path(pick, &prefs, &root, &list)
                    && let Ok(bytes) = std::fs::read(&path)
                    && engine
                        .load_preset(&bytes, &path.file_stem().map(|s| s.to_string_lossy()).unwrap_or_default(), Transition::Soft { seconds: BLEND_SECS })
                        .is_ok()
                {
                    let rel = path.strip_prefix(&root).unwrap_or(&path).to_string_lossy().into_owned();
                    if let Ok(mut c) = sh.current.lock() {
                        *c = Some(rel);
                    }
                    sh.current_gen.fetch_add(1, Ordering::Relaxed);
                    rot.landed(pick, path);
                }
            }
            let tex = match surface.get_current_texture() {
                wgpu::CurrentSurfaceTexture::Success(t) | wgpu::CurrentSurfaceTexture::Suboptimal(t) => t,
                wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                    configured = 0;
                    continue;
                }
                _ => continue,
            };
            let target = tex.texture.create_view(&Default::default());
            let mut enc = device.create_command_encoder(&Default::default());
            engine.render(&mut enc, &target, FrameClock { time, frame });
            queue.submit([enc.finish()]);
            queue.present(tex);
            frame = frame.wrapping_add(1);
        }
        Ok(())
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn p(s: &str) -> PathBuf {
            Path::new("/r").join(s)
        }

        #[test]
        fn rotation_lock_history_and_favourites() {
            let root = Path::new("/r");
            let list = vec![p("G/a.milk"), p("G/b.milk")];
            let mut rot = Rotation { rng: 7, ..Default::default() };
            rot.landed(Pick::Next, p("G/a.milk"));

            // Locking the preset on screen must not reload it.
            let locked = Prefs { locked: Some("G/a.milk".into()), ..Default::default() };
            assert_eq!(rot.on_prefs(&Prefs::default(), &locked, root), None);

            // A lock that fails to load (deleted file) is tried once, not every frame.
            let mut fresh = Rotation::default();
            let gone = Prefs { locked: Some("Gone/x.milk".into()), ..Default::default() };
            assert_eq!(fresh.due(&gone, true, true), Some(Pick::Locked));
            fresh.path(Pick::Locked, &gone, root, &list);
            assert_eq!(fresh.due(&gone, true, true), None);

            // `]` then `[` comes back to the same preset, and `]` again replays the forward one.
            let next = rot.path(Pick::Next, &Prefs::default(), root, &list).unwrap();
            assert_eq!(next, p("G/b.milk"), "never repeats the preset on screen");
            rot.landed(Pick::Next, next.clone());
            let prev = rot.path(Pick::Prev, &Prefs::default(), root, &list).unwrap();
            assert_eq!(prev, p("G/a.milk"));
            rot.landed(Pick::Prev, prev);
            assert_eq!(rot.path(Pick::Next, &Prefs::default(), root, &list), Some(next));

            // Favourites-only with every favourite removed falls back to the whole list.
            let favs = Prefs { favorites_only: true, favorites: vec!["Gone/x.milk".into()], ..Default::default() };
            assert!(list.contains(&Rotation { rng: 3, ..Default::default() }.path(Pick::Next, &favs, root, &list).unwrap()));
        }
    }
}

/// A preset group is downloading; the Settings spinner needs display-rate frames until it lands.
pub fn presets_busy() -> bool {
    #[cfg(all(target_os = "macos", feature = "visualizer"))]
    {
        presets::busy()
    }
    #[cfg(not(all(target_os = "macos", feature = "visualizer")))]
    {
        false
    }
}

/// Settings ▸ Visualizer: playback, keyboard and the preset library.
#[cfg(all(target_os = "macos", feature = "visualizer"))]
pub fn render_settings_tab(app: &OrbisApp, p: Palette, cx: &mut gpui::Context<OrbisApp>) -> AnyElement {
    use crate::assets::{icon_svg, render_spinner};
    use crate::i18n::t;
    use crate::settings::{keycap, section_card, segment_btn, segment_group, setting_row};
    use crate::tooltip::IconTip;
    use gpui::{FontWeight, Rgba, StatefulInteractiveElement, prelude::FluentBuilder};
    use presets::State;

    let loc = app.session.locale;
    let secs_now = app.session.visualizer_secs;
    let spin = app.engine_ui.anim_epoch.elapsed().as_secs_f32();

    let secs_ctrl = segment_group(
        [10_u16, 20, 30, 60]
            .into_iter()
            .map(|s| {
                segment_btn(
                    format!("set-viz-secs-{s}"),
                    format!("{s}s"),
                    secs_now == s,
                    p,
                    move |a, _| {
                        a.session.visualizer_secs = s;
                        a.persist();
                    },
                    cx,
                )
            })
            .collect(),
        p,
    );

    let states: Vec<State> = presets::GROUPS.iter().map(|g| presets::state(g.name)).collect();
    let (n_on, mb_on) = presets::GROUPS
        .iter()
        .zip(&states)
        .filter(|(_, s)| **s == State::Installed)
        .fold((0_u32, 0_u32), |(n, mb), (g, _)| (n + u32::from(g.count), mb + u32::from(g.tenth_mb)));
    let busy = presets::busy();
    let error = presets::last_error();

    let cards = presets::GROUPS.iter().zip(states).enumerate().map(|(i, (g, st))| {
        let name = g.name;
        let on = st != State::Absent;
        let browsing = app.visualizer.browse == Some(name);
        let badge: AnyElement = match st {
            State::Installing => render_spinner(14.0 * p.m.zoom, spin, Rgba { a: 0.25, ..p.accent }, p.accent),
            State::Installed => div()
                .size(p.px(20.0))
                .rounded(p.r(999.0))
                .bg(p.accent)
                .flex()
                .items_center()
                .justify_center()
                .child(icon_svg("check", 12.0 * p.m.zoom, p.primary_ink))
                .into_any_element(),
            State::Absent => div()
                .size(p.px(20.0))
                .rounded(p.r(999.0))
                .border(p.bw())
                .border_color(p.edge)
                .flex()
                .items_center()
                .justify_center()
                .child(icon_svg("plus", 12.0 * p.m.zoom, p.subtle))
                .into_any_element(),
        };
        div()
            .id(("set-viz-group", i))
            .flex_1()
            .min_w(p.px(200.0))
            .p(p.px(12.0))
            .rounded(p.r(12.0))
            .bg(if on { p.active_bg } else { p.canvas })
            .border(p.px(if browsing { 2.0 } else { 1.0 }))
            .border_color(if on { p.accent } else { p.edge })
            .flex()
            .flex_col()
            .gap(p.px(6.0))
            .cursor_pointer()
            .hover(|s| s.border_color(p.accent))
            .active(|s| s.opacity(0.8))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(p.px(9.0))
                    .child(div().size(p.px(20.0)).flex().items_center().justify_center().child(badge))
                    .child(div().flex_1().min_w(p.px(0.0)).text_size(p.text(13.4)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).truncate().child(name))
                    .child(div().text_size(p.text(11.2)).text_color(p.subtle).child(format!("{}.{} MB", g.tenth_mb / 10, g.tenth_mb % 10))),
            )
            .child(div().text_size(p.text(11.8)).text_color(p.muted).child(t(loc, g.desc_key)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(p.px(8.0))
                    .child(div().text_size(p.text(11.2)).text_color(if st == State::Installing { p.accent } else { p.subtle }).child(match st {
                        State::Installing => t(loc, "viz.installing").to_string(),
                        _ => format!("{} {}", g.count, t(loc, "viz.presets")),
                    }))
                    .when(st == State::Installed, |el| {
                        el.child(
                            div()
                                .flex()
                                .items_center()
                                .gap(p.px(4.0))
                                .child(
                                    div()
                                        .text_size(p.text(11.2))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(p.accent)
                                        .child(t(loc, if browsing { "viz.hide" } else { "viz.browse" })),
                                )
                                .child(
                                    div()
                                        .id(("set-viz-remove", i))
                                        .icon_tip(t(loc, "viz.remove"), p)
                                        .size(p.px(24.0))
                                        .rounded(p.r(999.0))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .hover(|s| s.bg(gpui::rgba(0xef444426)))
                                        .child(icon_svg("trash-2", 12.5 * p.m.zoom, p.subtle))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            cx.stop_propagation();
                                            presets::remove(name);
                                            // A lock on a preset that no longer exists would leave the visualizer on its idle scene.
                                            if this.session.visualizer_locked.as_deref().is_some_and(|l| l.starts_with(&format!("{name}/"))) {
                                                this.session.visualizer_locked = None;
                                                this.persist();
                                            }
                                            if this.visualizer.browse == Some(name) {
                                                this.viz_browse(name, cx);
                                            }
                                            cx.notify();
                                        })),
                                ),
                        )
                    }),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                match presets::state(name) {
                    State::Installed => this.viz_browse(name, cx),
                    State::Absent => {
                        if presets::add(name) {
                            cx.spawn(async move |this, cx| {
                                cx.background_executor().spawn(async { presets::run_pending() }).await;
                                let _ = this.update(cx, |_, cx| cx.notify());
                            })
                            .detach();
                        }
                    }
                    State::Installing => {}
                }
                cx.notify();
            }))
            .into_any_element()
    });

    let summary = format!("{} {} · {}.{} MB", n_on, t(loc, "viz.presets"), mb_on / 10, mb_on % 10);
    let library = div()
        .w_full()
        .px(p.px(16.0))
        .py(p.px(14.0))
        .flex()
        .flex_col()
        .gap(p.px(12.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(p.px(12.0))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .child(div().text_size(p.text(13.8)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(t(loc, "viz.library")))
                        .child(div().mt(p.px(2.0)).text_size(p.text(12.0)).text_color(p.muted).child(t(loc, "viz.library_desc"))),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .h(p.px(28.0))
                        .px(p.px(11.0))
                        .rounded(p.r(999.0))
                        .bg(p.badge_bg)
                        .border(p.bw())
                        .border_color(p.badge_border)
                        .flex()
                        .items_center()
                        .gap(p.px(6.0))
                        .when(busy, |el| el.child(render_spinner(11.0 * p.m.zoom, spin, Rgba { a: 0.25, ..p.accent }, p.accent)))
                        .child(div().text_size(p.text(11.8)).font_weight(FontWeight::MEDIUM).text_color(p.accent).child(summary)),
                ),
        )
        .when_some(error, |el, e| {
            el.child(
                div()
                    .px(p.px(10.0))
                    .py(p.px(8.0))
                    .rounded(p.r(9.0))
                    .bg(gpui::rgba(0xef44441f))
                    .border(p.bw())
                    .border_color(gpui::rgba(0xef444466))
                    .text_size(p.text(11.8))
                    .text_color(gpui::rgba(0xf87171ff))
                    .child(format!("{} {e}", t(loc, "viz.error"))),
            )
        })
        .child(
            div().flex().child(
                div()
                    .id("set-viz-favs")
                    .h(p.px(30.0))
                    .px(p.px(12.0))
                    .rounded(p.r(999.0))
                    .flex_shrink_0()
                    .bg(if app.visualizer.browse == Some(VisualizerState::FAVORITES) { p.active_bg } else { p.canvas })
                    .border(p.bw())
                    .border_color(if app.visualizer.browse == Some(VisualizerState::FAVORITES) { p.accent } else { p.edge })
                    .flex()
                    .items_center()
                    .gap(p.px(7.0))
                    .cursor_pointer()
                    .hover(|s| s.border_color(p.accent))
                    .child(icon_svg("heart-fill", 12.5 * p.m.zoom, p.accent))
                    .child(div().text_size(p.text(12.2)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(format!(
                        "{} ({})",
                        t(loc, "viz.favorites"),
                        app.session.visualizer_favorites.len()
                    )))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.viz_browse(VisualizerState::FAVORITES, cx);
                        cx.notify();
                    })),
            ),
        )
        .child(div().flex().flex_wrap().gap(p.px(10.0)).children(cards))
        .children(render_browser(app, p, cx))
        .child(div().text_size(p.text(11.2)).text_color(p.subtle).child(t(loc, "viz.footnote")))
        .into_any_element();

    // The toggle chord is rebindable (Settings ▸ Shortcuts); the in-view keys are fixed.
    let toggle_caps: Vec<String> = app.shortcut_chord("app.visualizer").map(|c| crate::shortcuts::glyphs(&c)).unwrap_or_default();
    let key_row = |label: String, caps: Vec<String>, last: bool| {
        div()
            .w_full()
            .px(p.px(16.0))
            .py(p.px(10.0))
            .when(!last, |el| el.border_b(p.bw()).border_color(p.row_border))
            .flex()
            .items_center()
            .justify_between()
            .gap(p.px(12.0))
            .child(div().text_size(p.text(13.4)).text_color(p.ink).child(label))
            .child(div().flex().gap(p.px(3.0)).children(caps.into_iter().map(|g| keycap(g, false, p))))
            .into_any_element()
    };
    let mut key_rows = vec![
        div()
            .w_full()
            .px(p.px(16.0))
            .py(p.px(12.0))
            .border_b(p.bw())
            .border_color(p.row_border)
            .flex()
            .items_center()
            .justify_between()
            .gap(p.px(12.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(div().text_size(p.text(13.8)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(t(loc, "tip.visualizer")))
                    .child(div().mt(p.px(2.0)).text_size(p.text(12.0)).text_color(p.muted).child(t(loc, "viz.toggle_desc"))),
            )
            .child(
                div()
                    .id("set-viz-toggle-key")
                    .flex()
                    .items_center()
                    .gap(p.px(3.0))
                    .cursor_pointer()
                    .hover(|s| s.opacity(0.8))
                    .children(toggle_caps.into_iter().map(|g| keycap(g, false, p)))
                    .child(div().ml(p.px(6.0)).child(icon_svg("chevron-right", 12.0 * p.m.zoom, p.subtle)))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.open_settings_tab(crate::state::SettingsTab::Shortcuts);
                        cx.notify();
                    })),
            )
            .into_any_element(),
    ];
    let last = KEYS.len() - 1;
    key_rows.extend(KEYS.iter().enumerate().map(|(i, (k, l))| key_row(t(loc, l).to_string(), vec![(*k).to_string()], i == last)));
    let favs_n = app.session.visualizer_favorites.len();
    let fav_only = app.session.visualizer_favorites_only;
    let mode_ctrl = div()
        .flex()
        .items_center()
        .gap(p.px(8.0))
        .when_some(app.session.visualizer_locked.clone(), |el, rel| {
            el.child(
                div()
                    .id("set-viz-locked")
                    .icon_tip(t(loc, "viz.unlock"), p)
                    .h(p.px(28.0))
                    .max_w(p.px(220.0))
                    .pl(p.px(9.0))
                    .pr(p.px(7.0))
                    .rounded(p.r(999.0))
                    .bg(p.badge_bg)
                    .border(p.bw())
                    .border_color(p.badge_border)
                    .flex()
                    .items_center()
                    .gap(p.px(6.0))
                    .cursor_pointer()
                    .hover(|s| s.border_color(p.accent))
                    .child(icon_svg("lock", 12.0 * p.m.zoom, p.accent))
                    .child(div().min_w(p.px(0.0)).truncate().text_size(p.text(11.8)).text_color(p.accent).child(preset_label(&rel).to_string()))
                    .child(icon_svg("x", 11.0 * p.m.zoom, p.subtle))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.viz_toggle_lock();
                        cx.notify();
                    })),
            )
        })
        .child(segment_group(
            vec![
                segment_btn(
                    "set-viz-rot-all",
                    t(loc, "viz.rot_all"),
                    !fav_only,
                    p,
                    |a, _| {
                        a.session.visualizer_favorites_only = false;
                        a.persist();
                    },
                    cx,
                ),
                segment_btn(
                    "set-viz-rot-fav",
                    format!("{} ({favs_n})", t(loc, "viz.rot_fav")),
                    fav_only,
                    p,
                    |a, _| {
                        a.session.visualizer_favorites_only = true;
                        a.persist();
                    },
                    cx,
                ),
            ],
            p,
        ))
        .into_any_element();

    let enabled = app.session.visualizer_enabled;
    let enable_sw = crate::settings::toggle_switch(
        "set-viz-enabled",
        enabled,
        p,
        |a, _| {
            a.session.visualizer_enabled = !a.session.visualizer_enabled;
            a.persist();
        },
        cx,
    );
    div()
        .w_full()
        .min_w(p.px(0.0))
        .flex()
        .flex_col()
        .gap(p.px(20.0))
        .child(section_card(t(loc, "viz.sec_feature"), vec![setting_row(t(loc, "viz.enable"), t(loc, "viz.enable_desc"), enable_sw, true, p)], p))
        // Off: only the switch; the rest would configure something that never runs.
        .when(enabled, |el| {
            el.child(section_card(
                t(loc, "viz.sec_play"),
                vec![
                    setting_row(t(loc, "viz.duration"), t(loc, "viz.duration_desc"), secs_ctrl, false, p),
                    setting_row(t(loc, "viz.rotation"), t(loc, "viz.rotation_desc"), mode_ctrl, true, p),
                ],
                p,
            ))
            .child(section_card(t(loc, "viz.sec_keys"), key_rows, p))
            .child(section_card(t(loc, "viz.library"), vec![library], p))
        })
        .into_any_element()
}

/// Rows shown at most; a refined search finds the rest without painting thousands of rows.
#[cfg(all(target_os = "macos", feature = "visualizer"))]
const BROWSE_MAX_ROWS: usize = 200;

/// The preset list under the group cards: search, play (locks it on screen), favourite.
#[cfg(all(target_os = "macos", feature = "visualizer"))]
fn render_browser(app: &OrbisApp, p: Palette, cx: &mut gpui::Context<OrbisApp>) -> Option<AnyElement> {
    use crate::album_card::{FilterControlSpec, render_filter_control};
    use crate::assets::icon_svg;
    use crate::i18n::t;
    use crate::tooltip::IconTip;
    use gpui::{FontWeight, StatefulInteractiveElement, prelude::FluentBuilder};

    let group = app.visualizer.browse?;
    let loc = app.session.locale;
    let st = &app.visualizer;
    let q = st.filter.to_lowercase();
    let current = app.viz_current();
    let locked = app.session.visualizer_locked.as_deref();
    let favs = &app.session.visualizer_favorites;
    let matches: Vec<&String> = st.browse_list.iter().filter(|r| q.is_empty() || preset_label(r).to_lowercase().contains(&q)).collect();
    let total = matches.len();
    let title = if group == VisualizerState::FAVORITES { t(loc, "viz.favorites").to_string() } else { group.to_string() };

    let rows = matches
        .into_iter()
        .take(BROWSE_MAX_ROWS)
        .enumerate()
        .map(|(i, rel)| {
            let on_screen = current.as_deref() == Some(rel.as_str());
            let is_locked = locked == Some(rel.as_str());
            let fav = favs.contains(rel);
            let (play_rel, fav_rel) = (rel.clone(), rel.clone());
            div()
                .id(("viz-row", i))
                .w_full()
                .h(p.px(34.0))
                .px(p.px(8.0))
                .rounded(p.r(8.0))
                .flex()
                .items_center()
                .gap(p.px(8.0))
                .bg(if on_screen { p.active_bg } else { gpui::rgba(0x00000000) })
                .hover(|s| s.bg(p.active_glass))
                .cursor_pointer()
                .child(
                    div()
                        .size(p.px(24.0))
                        .rounded(p.r(999.0))
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(if on_screen { p.accent } else { p.badge_bg })
                        .child(icon_svg(if is_locked { "lock" } else { "play-fill" }, 11.0 * p.m.zoom, if on_screen { p.primary_ink } else { p.accent })),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(p.px(0.0))
                        .truncate()
                        .text_size(p.text(12.4))
                        .font_weight(if on_screen { FontWeight::SEMIBOLD } else { FontWeight::NORMAL })
                        .text_color(if on_screen { p.accent } else { p.ink })
                        .child(preset_label(rel).to_string()),
                )
                .when(group == VisualizerState::FAVORITES, |el| {
                    el.child(div().flex_shrink_0().text_size(p.text(10.6)).text_color(p.subtle).child(rel.split('/').next().unwrap_or("").to_string()))
                })
                .child(
                    div()
                        .id(("viz-row-fav", i))
                        .icon_tip(t(loc, "viz.favorite"), p)
                        .size(p.px(26.0))
                        .rounded(p.r(999.0))
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .hover(|s| s.bg(p.active_glass))
                        .child(icon_svg(if fav { "heart-fill" } else { "heart" }, 13.0 * p.m.zoom, if fav { p.accent } else { p.subtle }))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.viz_toggle_favorite(&fav_rel);
                            cx.notify();
                        })),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.viz_play(play_rel.clone());
                    cx.notify();
                }))
                .into_any_element()
        })
        .collect::<Vec<_>>();

    let empty_key = if st.browse_list.is_empty() {
        if group == VisualizerState::FAVORITES { Some("viz.no_favorites") } else { Some("viz.loading") }
    } else if total == 0 {
        Some("viz.no_match")
    } else {
        None
    };

    Some(
        div()
            .w_full()
            .rounded(p.r(12.0))
            .bg(p.canvas)
            .border(p.bw())
            .border_color(p.edge)
            .flex()
            .flex_col()
            .child(
                div()
                    .px(p.px(12.0))
                    .py(p.px(10.0))
                    .border_b(p.bw())
                    .border_color(p.row_border)
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap(p.px(10.0))
                    .child(
                        div()
                            .flex()
                            .items_baseline()
                            .gap(p.px(8.0))
                            .child(div().text_size(p.text(13.4)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(title))
                            .child(div().text_size(p.text(11.2)).text_color(p.subtle).child(format!("{total} {}", t(loc, "viz.presets")))),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(p.px(6.0))
                            .child(render_filter_control(
                                app,
                                FilterControlSpec {
                                    id_prefix: "viz",
                                    placeholder_key: "viz.filter_placeholder",
                                    active: st.filter_active,
                                    query: &st.filter,
                                    on_activate: |a| a.visualizer.filter_active = true,
                                    on_clear: |a| a.visualizer.clear_filter(),
                                },
                                p,
                                cx,
                            ))
                            .child(
                                div()
                                    .id("viz-browse-close")
                                    .icon_tip(t(loc, "tip.close"), p)
                                    .size(p.px(28.0))
                                    .rounded(p.r(999.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .hover(|s| s.bg(p.active_glass))
                                    .child(icon_svg("x", 13.0 * p.m.zoom, p.subtle))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.viz_browse(group, cx);
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
            .child(
                div()
                    .id("viz-browse-list")
                    .max_h(p.px(360.0))
                    .overflow_y_scroll()
                    .p(p.px(6.0))
                    .flex()
                    .flex_col()
                    .gap(p.px(1.0))
                    .children(rows)
                    .when_some(empty_key, |el, k| {
                        el.child(div().py(p.px(18.0)).flex().justify_center().text_size(p.text(12.0)).text_color(p.muted).child(t(loc, k)))
                    })
                    .when(total > BROWSE_MAX_ROWS, |el| {
                        el.child(div().py(p.px(10.0)).flex().justify_center().text_size(p.text(11.4)).text_color(p.subtle).child(format!(
                            "+{} · {}",
                            total - BROWSE_MAX_ROWS,
                            t(loc, "viz.refine")
                        )))
                    }),
            )
            .into_any_element(),
    )
}

#[cfg(not(all(target_os = "macos", feature = "visualizer")))]
pub fn render_settings_tab(_: &OrbisApp, _: Palette, _: &mut gpui::Context<OrbisApp>) -> AnyElement {
    div().into_any_element()
}
