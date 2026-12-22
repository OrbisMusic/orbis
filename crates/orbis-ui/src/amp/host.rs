//! Root view of the main, equalizer and playlist windows: builds their pictures from the app and turns the mouse and
//! keys into its actions.

use super::list_win::{Geometry, Item, ROW_H};
use super::main_win::Transport;
use super::{Skin, Win, appkit, art, eq_win, float, float_paint, list_win, main_win, paint};
use crate::region_views::Dirty;
use crate::state::{OrbisApp, SettingsTab};
use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, Context, DispatchPhase, Entity, FocusHandle, InteractiveElement, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, ParentElement, Pixels, Point, Render, ScrollWheelEvent, Styled, Window, canvas, div, px, rgb,
};
use orbis_types::{QueueEdit, RepeatMode, Track, format_clock};
use std::time::{Duration, Instant};

const FRAME: Duration = Duration::from_millis(33);
/// One character of the scrolling title.
const MARQUEE_STEP: f64 = 0.18;
/// Beyond this many rows the playlist shows `?` as the length of the selection instead of reading them all.
const SUM_ROWS: u64 = 256;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Press {
    Main(main_win::Hit),
    Eq(eq_win::Hit),
    List(list_win::Hit),
}

pub struct AmpWindow {
    app: Entity<OrbisApp>,
    win: Win,
    /// The skin this window was last set up for.
    skin: Skin,
    focus: FocusHandle,
    down: Option<Press>,
    /// Where the seek thumb is held.
    seek: Option<f32>,
    peaks: [f32; main_win::BARS],
    /// The next animation frame is already due.
    ticking: bool,
    /// The scrolling title and when it started.
    song: (String, Instant),
    wheel: f32,
    // Playlist only.
    top: u64,
    /// First and last selected rows as clicked, for this revision of the queue.
    selected: Option<(u64, u64)>,
    rev: u64,
    slot: Option<u64>,
    menu: Option<list_win::Menu>,
    /// Size minus pointer while the corner is dragged.
    grab: (i32, i32),
}

/// `Artist - Title`, or the title alone.
fn song_name(t: &Track) -> String {
    if t.artist.is_empty() { t.title.clone() } else { format!("{} - {}", t.artist, t.title) }
}

impl AmpWindow {
    pub(super) fn new(app: Entity<OrbisApp>, win: Win, window: &mut Window, cx: &mut Context<'_, Self>) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus);
        cx.observe_window_activation(window, |_, _, cx| cx.notify()).detach();
        Self {
            app,
            win,
            skin: Skin::Classic,
            focus,
            down: None,
            seek: None,
            peaks: [0.0; main_win::BARS],
            ticking: false,
            song: (String::new(), Instant::now()),
            wheel: 0.0,
            top: 0,
            selected: None,
            rev: 0,
            slot: None,
            menu: None,
            grab: (0, 0),
        }
    }

    fn at(&self, p: Point<Pixels>, cx: &Context<'_, Self>) -> (i32, i32) {
        let s = self.app.read(cx).amp.scale(self.win) as f32;
        ((f32::from(p.x) / s).floor() as i32, (f32::from(p.y) / s).floor() as i32)
    }

    fn geometry(&self, app: &OrbisApp) -> Geometry {
        let (w, h) = app.amp.list_size;
        Geometry { w, h, shade: app.amp.shaded[Win::List as usize], top: self.top, len: app.queue.len, menu: self.menu, float: app.amp.skin == Skin::Float }
    }

    fn hit(&self, (x, y): (i32, i32), cx: &Context<'_, Self>) -> Option<Press> {
        let app = self.app.read(cx);
        let shade = app.amp.shaded[self.win as usize];
        match self.win {
            Win::Main => main_win::hit(x, y, shade).map(Press::Main),
            Win::Eq => eq_win::hit(x, y, shade, app.session.dsp.bands.len()).map(Press::Eq),
            _ => self.geometry(app).hit(x, y).map(Press::List),
        }
    }

    /// Runs `f` on the app and repaints what `dirty` names.
    fn act<const N: usize>(&self, dirty: [Dirty; N], cx: &mut Context<'_, Self>, f: impl FnOnce(&mut OrbisApp, &mut Context<'_, OrbisApp>)) {
        self.app.update(cx, |app, cx| {
            f(app, cx);
            app.invalidate_each(dirty, cx);
        });
        cx.notify();
    }

    fn mouse_down(&mut self, ev: &MouseDownEvent, window: &mut Window, cx: &mut Context<'_, Self>) {
        window.focus(&self.focus);
        let at = self.at(ev.position, cx);
        self.down = self.hit(at, cx);
        let menu = self.menu;
        if !matches!(self.down, Some(Press::List(list_win::Hit::Item(_)))) {
            self.menu = None;
        }
        match self.down {
            Some(Press::Main(main_win::Hit::Title) | Press::Eq(eq_win::Hit::Title) | Press::List(list_win::Hit::Title)) => {
                let win = self.win;
                if ev.click_count == 2 {
                    self.down = None;
                    self.app.update(cx, |app, cx| app.amp_shade(win, cx));
                } else {
                    self.app.update(cx, |app, _| app.amp_drag_start(win));
                }
            }
            Some(Press::List(list_win::Hit::Menu(m))) if menu != Some(m) => self.menu = Some(m),
            Some(Press::List(list_win::Hit::Row(n))) => {
                let anchor = self.selected.filter(|_| ev.modifiers.shift).map_or(n, |s| s.0);
                self.selected = Some((anchor, n));
                if ev.click_count == 2 {
                    self.play_row(n, cx);
                }
            }
            Some(Press::List(list_win::Hit::Blank)) => self.selected = None,
            Some(Press::List(list_win::Hit::Grip)) => {
                let (w, h) = self.app.read(cx).amp.list_size;
                self.grab = (w - at.0, h - at.1);
            }
            _ => {}
        }
        self.slide(at, cx);
        cx.notify();
    }

    /// Moves what the pressed slider, bar or corner controls to the pointer.
    fn slide(&mut self, (x, y): (i32, i32), cx: &mut Context<'_, Self>) {
        match self.down {
            Some(Press::Main(main_win::Hit::Volume)) => self.act([Dirty::Volume], cx, |app, _| app.set_volume(main_win::volume_at(x))),
            Some(Press::Main(main_win::Hit::Seek)) => {
                let app = self.app.read(cx);
                if app.current_track().is_some() {
                    self.seek = Some(main_win::seek_at(x, app.amp.shaded[Win::Main as usize]));
                    cx.notify();
                }
            }
            Some(Press::Eq(hit @ (eq_win::Hit::Preamp | eq_win::Hit::Band(_)))) => {
                let db = eq_win::gain_at(y);
                self.act([Dirty::Fidelity], cx, |app, _| {
                    let mut cfg = app.session.dsp.clone();
                    match hit {
                        eq_win::Hit::Band(i) => {
                            if let Some(b) = cfg.bands.get_mut(i) {
                                (b.gain_db, b.enabled) = (db, true);
                            }
                        }
                        _ => cfg.preamp_db = db,
                    }
                    // A click moves nothing twice: every apply is also saved.
                    if cfg != app.session.dsp {
                        app.apply_dsp_silent(cfg);
                    }
                });
            }
            Some(Press::List(list_win::Hit::Scroll)) => {
                self.top = self.geometry(self.app.read(cx)).top_at(y);
                cx.notify();
            }
            Some(Press::List(list_win::Hit::Grip)) => {
                let (gx, gy) = self.grab;
                self.app.update(cx, |app, cx| app.amp_list_size(x + gx, y + gy, cx));
            }
            _ => {}
        }
    }

    fn mouse_move(&mut self, ev: &MouseMoveEvent, cx: &mut Context<'_, Self>) {
        if self.down.is_none() && self.menu.is_none() {
            return;
        }
        let at = self.at(ev.position, cx);
        match self.down {
            Some(Press::Main(main_win::Hit::Title) | Press::Eq(eq_win::Hit::Title) | Press::List(list_win::Hit::Title)) => {
                self.app.update(cx, |app, cx| app.amp_drag_move(cx));
            }
            // A press on a menu button slides on to the entries.
            Some(Press::List(list_win::Hit::Menu(_) | list_win::Hit::Item(_))) => {
                let over = self.hit(at, cx).filter(|h| matches!(h, Press::List(list_win::Hit::Item(_))));
                if over.is_some() && over != self.down {
                    self.down = over;
                    cx.notify();
                }
            }
            _ => self.slide(at, cx),
        }
    }

    fn mouse_up(&mut self, ev: &MouseUpEvent, cx: &mut Context<'_, Self>) {
        let Some(down) = self.down.take() else { return };
        self.app.update(cx, |app, _| app.amp_drag_end());
        cx.notify();
        if let Some(to) = self.seek.take() {
            self.act([Dirty::ClockSecond, Dirty::BarColumn, Dirty::PlayedPercent], cx, |app, _| {
                if let Some(secs) = app.current_track().map(|t| t.duration) {
                    app.seek_to(f64::from(to) * secs);
                }
            });
            return;
        }
        let at = self.at(ev.position, cx);
        if self.hit(at, cx) != Some(down) {
            return;
        }
        match down {
            Press::Main(h) => self.click_main(h, cx),
            Press::Eq(h) => self.click_eq(h, cx),
            Press::List(h) => self.click_list(h, cx),
        }
    }

    fn click_main(&mut self, h: main_win::Hit, cx: &mut Context<'_, Self>) {
        use main_win::Hit as H;
        match h {
            H::Minimize => cx.hide(),
            H::Close => cx.quit(),
            H::Prev | H::Play | H::Pause | H::Stop | H::Next => self.transport(h, cx),
            H::Repeat => self.act([Dirty::All], cx, |app, _| {
                app.session.repeat = app.session.repeat.next();
                app.mark_persist_dirty();
            }),
            H::Shuffle => self.act([Dirty::All], cx, |app, _| app.toggle_shuffle()),
            H::Options | H::Menu => self.in_library(cx, |app, _| app.open_settings()),
            H::Visualizer => self.in_library(cx, |app, _| app.toggle_visualizer()),
            H::Info => self.in_library(cx, |app, cx| {
                if let Some(id) = app.current_track().map(|t| t.id.clone()) {
                    app.open_track_metadata(&id, cx);
                }
            }),
            H::Eject => self.act([Dirty::All], cx, |app, cx| app.add_library_folders(cx)),
            H::Shade => self.app.update(cx, |app, cx| app.amp_shade(Win::Main, cx)),
            H::OnTop => self.app.update(cx, |app, cx| app.amp_on_top(cx)),
            H::Double => self.app.update(cx, |app, cx| app.amp_double(cx)),
            H::Time => self.app.update(cx, |app, _| app.amp.countdown ^= true),
            H::Equalizer => self.app.update(cx, |app, cx| app.amp_toggle(Win::Eq, cx)),
            H::Playlist => self.app.update(cx, |app, cx| app.amp_toggle(Win::List, cx)),
            H::Library => self.app.update(cx, |app, cx| app.amp_toggle(Win::Library, cx)),
            H::Title | H::Volume | H::Seek => {}
        }
    }

    /// Runs what opens a page or a dialog: those live in the library window.
    fn in_library(&self, cx: &mut Context<'_, Self>, f: impl FnOnce(&mut OrbisApp, &mut Context<'_, OrbisApp>)) {
        self.act([Dirty::All], cx, |app, cx| {
            f(app, cx);
            app.amp_show(Win::Library, true, cx);
        });
    }

    fn transport(&self, h: main_win::Hit, cx: &mut Context<'_, Self>) {
        use main_win::Hit as H;
        self.act([Dirty::Transport, Dirty::Track, Dirty::ClockSecond, Dirty::BarColumn], cx, |app, _| match h {
            H::Prev => app.move_track(-1, false),
            H::Next => app.move_track(1, false),
            H::Play if app.is_playing() => app.seek_to(0.0),
            H::Stop => {
                if app.is_playing() {
                    app.toggle_play();
                }
                app.seek_to(0.0);
            }
            _ => app.toggle_play(),
        });
    }

    fn click_eq(&mut self, h: eq_win::Hit, cx: &mut Context<'_, Self>) {
        use eq_win::Hit as H;
        match h {
            H::Shade => self.app.update(cx, |app, cx| app.amp_shade(Win::Eq, cx)),
            H::Close => self.app.update(cx, |app, cx| app.amp_show(Win::Eq, false, cx)),
            H::On => self.act([Dirty::Fidelity], cx, |app, _| {
                let mut cfg = app.session.dsp.clone();
                let on = !cfg.bands.iter().any(|b| b.enabled);
                cfg.bands.iter_mut().for_each(|b| b.enabled = on);
                app.apply_dsp_silent(cfg);
            }),
            H::Presets => self.in_library(cx, |app, _| app.open_settings_tab(SettingsTab::Audio)),
            // The core recalls the equalizer of each output by itself: the lamp only says so.
            H::Auto | H::Title | H::Preamp | H::Band(_) => {}
        }
    }

    fn click_list(&mut self, h: list_win::Hit, cx: &mut Context<'_, Self>) {
        use list_win::Hit as H;
        match h {
            H::Shade => self.app.update(cx, |app, cx| app.amp_shade(Win::List, cx)),
            H::Close => self.app.update(cx, |app, cx| app.amp_show(Win::List, false, cx)),
            H::Prev => self.transport(main_win::Hit::Prev, cx),
            H::Play => self.transport(main_win::Hit::Play, cx),
            H::Pause => self.transport(main_win::Hit::Pause, cx),
            H::Stop => self.transport(main_win::Hit::Stop, cx),
            H::Next => self.transport(main_win::Hit::Next, cx),
            H::Eject => self.click_main(main_win::Hit::Eject, cx),
            H::Item(item) => {
                self.menu = None;
                self.pick(item, cx);
            }
            H::Step(down) => {
                let max = self.geometry(self.app.read(cx)).max_top();
                self.top = self.top.saturating_add_signed(if down { 1 } else { -1 }).min(max);
            }
            H::Title | H::Row(_) | H::Blank | H::Scroll | H::Menu(_) | H::Grip => {}
        }
    }

    fn pick(&mut self, item: Item, cx: &mut Context<'_, Self>) {
        const EDITED: [Dirty; 3] = [Dirty::Queue, Dirty::Track, Dirty::Toast];
        match item {
            Item::AddFolder => self.act([Dirty::All], cx, |app, cx| app.add_library_folders(cx)),
            Item::AddLibrary => self.act(EDITED, cx, |app, _| {
                let query = app.amp.library.query();
                app.queue_edit(QueueEdit::AppendQuery { query });
            }),
            Item::RemoveAll => self.act(EDITED, cx, |app, _| app.clear_all_queue()),
            Item::RemoveDuplicates => self.act(EDITED, cx, |app, _| app.dedupe_queue_upcoming()),
            Item::RemoveSelected => self.remove_selected(cx),
            Item::SelectAll => {
                let len = self.app.read(cx).queue.len;
                self.selected = (len > 0).then(|| (0, len - 1));
            }
            Item::SelectNone => self.selected = None,
            Item::FileInfo => {
                let row = self.selected.map(|s| s.1);
                self.in_library(cx, |app, cx| {
                    let id = row.and_then(|n| app.queue.get(n)).or_else(|| app.current_track().map(|t| t.id.clone()));
                    if let Some(id) = id {
                        app.open_track_metadata(&id, cx);
                    }
                });
            }
            Item::Undo => self.act(EDITED, cx, |app, _| app.undo_queue_change()),
            Item::SaveList => self.act([Dirty::All], cx, |app, _| app.save_queue_as_playlist()),
            Item::OpenLists => self.app.update(cx, |app, cx| app.amp_show(Win::Library, true, cx)),
        }
    }

    fn remove_selected(&mut self, cx: &mut Context<'_, Self>) {
        let Some((a, b)) = self.selected.take() else { return };
        self.act([Dirty::Queue, Dirty::Track, Dirty::Toast], cx, |app, _| {
            let (from, to) = (a.min(b), a.max(b).min(app.queue.len.saturating_sub(1)));
            if from == 0 && to + 1 >= app.queue.len {
                app.clear_all_queue();
            } else {
                app.queue_edit(QueueEdit::Remove { positions: (from..=to).collect() });
            }
        });
    }

    fn play_row(&self, n: u64, cx: &mut Context<'_, Self>) {
        self.act([Dirty::Transport, Dirty::Track, Dirty::Queue], cx, |app, _| {
            if let Some(id) = app.queue.get(n) {
                app.jump_to_queue_row(n as usize, id);
            }
        });
    }

    fn scroll(&mut self, ev: &ScrollWheelEvent, cx: &mut Context<'_, Self>) {
        if self.win == Win::List {
            self.wheel -= f32::from(ev.delta.pixel_delta(px(ROW_H as f32 * 3.0)).y) / ROW_H as f32;
            let rows = self.wheel.trunc();
            self.wheel -= rows;
            let max = self.geometry(self.app.read(cx)).max_top();
            self.top = self.top.saturating_add_signed(rows as i64).min(max);
            cx.notify();
            return;
        }
        let steps = crate::volume_actions::wheel_steps(ev.delta, &mut self.wheel);
        if steps != 0 {
            self.act([Dirty::Volume], cx, |app, _| {
                app.nudge_volume(steps);
            });
        }
    }

    /// Winamp's keys: Z X C V B for the transport, S and R, arrows for position and volume.
    fn key(&mut self, ev: &KeyDownEvent, cx: &mut Context<'_, Self>) {
        use main_win::Hit as H;
        let (key, mods) = (ev.keystroke.key.as_str(), &ev.keystroke.modifiers);
        if self.win == Win::List {
            match (key, mods.platform) {
                ("a", true) => return self.pick_and_paint(Item::SelectAll, cx),
                ("z", true) => return self.pick_and_paint(Item::Undo, cx),
                ("backspace" | "delete", false) => return self.remove_selected(cx),
                ("enter", false) => {
                    if let Some((_, n)) = self.selected {
                        self.play_row(n, cx);
                    }
                    return;
                }
                _ => {}
            }
        }
        // Alt+L, E, G show and hide the library, playlist and equalizer.
        if mods.alt && !mods.platform && !mods.control {
            let win = match key {
                "l" => Win::Library,
                "e" => Win::List,
                "g" => Win::Eq,
                _ => return,
            };
            return self.app.update(cx, |app, cx| app.amp_toggle(win, cx));
        }
        if mods.platform || mods.control || mods.alt {
            return;
        }
        let seek = |by: f64| move |app: &mut OrbisApp, _: &mut Context<'_, OrbisApp>| app.seek_to((app.session.elapsed + by).max(0.0));
        const MOVED: [Dirty; 3] = [Dirty::ClockSecond, Dirty::BarColumn, Dirty::PlayedPercent];
        match key {
            "z" => self.transport(H::Prev, cx),
            "x" => self.transport(H::Play, cx),
            "c" | "space" => self.transport(H::Pause, cx),
            "v" => self.transport(H::Stop, cx),
            "b" => self.transport(H::Next, cx),
            "s" => self.click_main(H::Shuffle, cx),
            "r" => self.click_main(H::Repeat, cx),
            "left" => self.act(MOVED, cx, seek(-5.0)),
            "right" => self.act(MOVED, cx, seek(5.0)),
            "up" | "down" => self.act([Dirty::Volume], cx, |app, _| {
                app.nudge_volume(if key == "up" { 2 } else { -2 });
            }),
            _ => {}
        }
    }

    fn pick_and_paint(&mut self, item: Item, cx: &mut Context<'_, Self>) {
        self.pick(item, cx);
        cx.notify();
    }

    fn main_picture(&mut self, focused: bool, cx: &mut Context<'_, Self>) -> Vec<AnyElement> {
        let app = self.app.read(cx);
        let playing = app.is_playing();
        let elapsed = if app.audio.is_playing() { app.audio.elapsed() } else { app.session.elapsed };
        let track = app.current_track();
        let transport = match track {
            Some(_) if playing => Transport::Playing,
            Some(_) if elapsed > 0.0 => Transport::Paused,
            _ => Transport::Stopped,
        };
        let secs = track.map_or(0.0, |t| t.duration);
        // Toasts are drawn in the library window; while it is hidden the newest one takes the title's place.
        let notice = app.toasts.items.iter().find(|t| t.dismissed_at.is_none()).filter(|_| !app.amp.is_open(Win::Library)).map(|t| t.message.to_string());
        let moving = playing || notice.is_some();
        let title = track.map_or_else(|| "Orbis Music".to_string(), |t| format!("{}. {} ({})", app.queue.slot + 1, song_name(t), format_clock(t.duration)));
        let title = notice.unwrap_or(title);
        let bars = if playing { main_win::bars(&app.audio.meter_snapshot().spectrum_64) } else { [0; main_win::BARS] };
        let s = app.amp.scale(Win::Main) as f32;
        let mut v = main_win::View {
            shade: app.amp.shaded[Win::Main as usize],
            focused,
            transport,
            secs: if app.amp.countdown { secs - elapsed } else { elapsed },
            countdown: app.amp.countdown,
            // shortcut: the catalog keeps no bit rate; lossless shows the stereo PCM rate, lossy stays blank until it has one.
            kbps: track.filter(|t| !t.is_lossy && !t.is_dsd).map(|t| t.sample_rate * u32::from(t.bit_depth) * 2 / 1000),
            khz: track.map(|t| t.sample_rate / 1000),
            bars,
            volume: if app.session.muted { 0 } else { app.session.volume },
            seek: track.filter(|_| secs > 0.0).map(|_| self.seek.unwrap_or((elapsed / secs) as f32)),
            on_top: app.amp.on_top,
            double: app.amp.double,
            visualizer: app.visualizer.open,
            equalizer: app.amp.is_open(Win::Eq),
            playlist: app.amp.is_open(Win::List),
            shuffle: app.session.shuffle,
            repeat: app.session.repeat != RepeatMode::Off,
            repeat_one: app.session.repeat == RepeatMode::One,
            down: self.down.and_then(|d| if let Press::Main(h) = d { Some(h) } else { None }),
            ..Default::default()
        };
        if self.song.0 != title {
            self.song = (title, Instant::now());
        }
        let shift = if moving { (self.song.1.elapsed().as_secs_f64() / MARQUEE_STEP) as usize } else { 0 };
        let room = if app.amp.skin == Skin::Float { float::title_room(&self.song.0) } else { main_win::MARQUEE_CHARS };
        let title = main_win::marquee(&self.song.0, shift, room);
        for (peak, bar) in self.peaks.iter_mut().zip(v.bars) {
            *peak = (*peak - 0.35).max(f32::from(bar));
        }
        v.peaks = if playing { self.peaks.map(|p| p as u8) } else { [0; main_win::BARS] };
        // Titles the pixel font cannot write (Vietnamese, CJK…) use the system one.
        let (skin, sprites) = (app.amp.skin, app.amp.sprites.clone());
        let pixel = art::has_glyphs(&self.song.0);
        if pixel || skin == Skin::Float {
            v.title.clone_from(&title);
        }
        if moving && !self.ticking {
            self.ticking = true;
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(FRAME).await;
                let _ = this.update(cx, |this, cx| {
                    this.ticking = false;
                    cx.notify();
                });
            })
            .detach();
        }
        if skin == Skin::Float {
            return vec![float_paint::paint(float::main(&v), s, sprites).into_any_element()];
        }
        let shade = v.shade;
        let mut out = vec![paint(main_win::draw(&v), s).into_any_element()];
        if !pixel && !shade {
            let [x, y, w, h] = main_win::MARQUEE;
            out.push(text([x + 2, y, w - 4, h], s, 9.5, title, art::GREEN).into_any_element());
        }
        out
    }

    fn eq_picture(&self, focused: bool, cx: &Context<'_, Self>) -> Vec<AnyElement> {
        let app = self.app.read(cx);
        let dsp = &app.session.dsp;
        let v = eq_win::View {
            shade: app.amp.shaded[Win::Eq as usize],
            focused,
            on: dsp.bands.iter().any(|b| b.enabled),
            preamp: dsp.preamp_db,
            bands: dsp.bands.iter().take(eq_win::BANDS).map(|b| (b.freq_hz, if b.enabled { b.gain_db } else { 0.0 })).collect(),
            down: self.down.and_then(|d| if let Press::Eq(h) = d { Some(h) } else { None }),
        };
        let s = app.amp.scale(Win::Eq) as f32;
        match app.amp.skin {
            Skin::Classic => vec![paint(eq_win::draw(&v), s).into_any_element()],
            Skin::Float => vec![float_paint::paint(float::eq(&v), s, app.amp.sprites.clone()).into_any_element()],
        }
    }

    fn list_picture(&mut self, focused: bool, cx: &Context<'_, Self>) -> Vec<AnyElement> {
        let app = self.app.read(cx);
        if self.rev != app.queue.rev {
            (self.rev, self.selected) = (app.queue.rev, None);
        }
        let mut geo = self.geometry(app);
        // Follow the playing row when it changes, not while the user looks elsewhere.
        if self.slot != Some(app.queue.slot) {
            self.slot = Some(app.queue.slot);
            if app.queue.slot < geo.top || app.queue.slot >= geo.top + geo.rows() {
                geo.top = app.queue.slot.saturating_sub(geo.rows() / 2);
            }
        }
        geo.top = geo.top.min(geo.max_top());
        self.top = geo.top;
        let range = self.selected.map(|(a, b)| a.min(b)..=a.max(b));
        let track = |n: u64| app.queue.get(n).and_then(|id| app.track_by_id(&id));
        let selected_secs = match &range {
            None => Some(0.0),
            Some(r) if r.end() - r.start() < SUM_ROWS => r.clone().map(|n| track(n).map(|t| t.duration)).sum(),
            Some(_) => None,
        };
        let v = list_win::View {
            geo,
            focused,
            title: app.current_track().map_or_else(String::new, |t| format!("{}. {}", app.queue.slot + 1, song_name(t))),
            selected_secs,
            left_secs: app.queue.remaining(app.current_track().map(|t| t.duration), app.session.elapsed).1,
            clock: app.current_track().map(|_| app.session.elapsed),
            down: self.down.and_then(|d| if let Press::List(h) = d { Some(h) } else { None }),
        };
        let skin = app.amp.skin;
        let picture = |classic: fn(&list_win::View) -> art::Art, float: fn(&list_win::View) -> float::Float| match skin {
            Skin::Classic => paint(classic(&v), 1.0).into_any_element(),
            Skin::Float => float_paint::paint(float(&v), 1.0, app.amp.sprites.clone()).into_any_element(),
        };
        let mut out = vec![picture(list_win::draw, float::list)];
        if !geo.shade {
            let [x, y, w, _] = geo.list();
            let size = if skin == Skin::Float { 11.0 } else { 9.5 };
            for n in geo.top..(geo.top + geo.rows()).min(geo.len) {
                let y = y + (n - geo.top) as i32 * ROW_H;
                let color = if n == app.queue.slot { skin.playing() } else { skin.ink() };
                let (name, len) = track(n).map_or_else(|| ("…".to_string(), String::new()), |t| (song_name(t), format_clock(t.duration)));
                let row = div().absolute().left(px(x as f32)).top(px(y as f32)).w(px(w as f32)).h(px(ROW_H as f32));
                out.push(row.when(range.as_ref().is_some_and(|r| r.contains(&n)), |el| el.bg(rgb(skin.select()))).into_any_element());
                out.push(text([x + 2, y, w - 46, ROW_H], 1.0, size, format!("{}. {name}", n + 1), color).into_any_element());
                out.push(text([x + w - 42, y, 40, ROW_H], 1.0, size, len, color).text_right().into_any_element());
            }
            out.push(picture(list_win::draw_menu, float::list_menu));
        }
        if app.queue.has_wanted() {
            let _ = app.wake_tx.try_send(());
        }
        out
    }
}

/// One line of system-font text in a skin box.
fn text([x, y, w, h]: art::Rect, s: f32, size: f32, line: String, color: u32) -> gpui::Div {
    let at = |v: i32| px(v as f32 * s);
    let el = div().absolute().left(at(x)).top(at(y)).w(at(w)).h(at(h)).line_height(at(h)).text_size(px(size * s));
    el.overflow_hidden().whitespace_nowrap().text_color(rgb(color)).child(line)
}

impl Render for AmpWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let skin = self.app.read(cx).amp.skin;
        if self.skin != skin {
            self.skin = skin;
            // Float shows the desktop through its slits and round corners; a shadow would fill them with a rectangle.
            window.set_background_appearance(skin.backdrop());
            appkit::shadow(appkit::number(window), skin == Skin::Classic);
        }
        let focused = window.is_window_active();
        let layers = match self.win {
            Win::Main => self.main_picture(focused, cx),
            Win::Eq => self.eq_picture(focused, cx),
            _ => self.list_picture(focused, cx),
        };
        let view = cx.entity();
        div()
            .id("amp-window")
            .relative()
            .size_full()
            .overflow_hidden()
            .when(skin == Skin::Classic, |el| el.bg(rgb(art::BODY_BOTTOM)))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, ev, _, cx| this.key(ev, cx)))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
            .on_scroll_wheel(cx.listener(|this, ev, _, cx| this.scroll(ev, cx)))
            .children(layers)
            // Window-level: a drag keeps going after the pointer leaves the window, div listeners do not.
            .child(
                canvas(
                    |_, _, _| {},
                    move |_, _, window, _| {
                        let up = view.clone();
                        window.on_mouse_event(move |ev: &MouseMoveEvent, phase, _, cx| {
                            if phase == DispatchPhase::Bubble {
                                view.update(cx, |this, cx| this.mouse_move(ev, cx));
                            }
                        });
                        window.on_mouse_event(move |ev: &MouseUpEvent, phase, _, cx| {
                            if phase == DispatchPhase::Bubble && ev.button == MouseButton::Left {
                                up.update(cx, |this, cx| this.mouse_up(ev, cx));
                            }
                        });
                    },
                )
                .absolute()
                .size_full(),
            )
    }
}
