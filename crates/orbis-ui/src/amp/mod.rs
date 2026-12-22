//! The Classic Amp, Float Amp and Cobalt Amp skins: a Winamp-style main window, equalizer and playlist in windows of their own that snap together,
//! and the library in the app's main window (a native slot per skin). Drawn natively; there are no skin files.
//! shortcut: window positions and which windows are open last for the session; save them with the UI state if that is missed.

pub(crate) mod appkit;
pub(crate) mod art;
mod cobalt;
mod cobalt_art;
mod dock;
pub(crate) mod eq_win;
mod float;
mod float_art;
pub(crate) mod float_paint;
pub(crate) mod host;
mod lib_win;
mod library;
mod list_win;
pub(crate) mod main_win;
#[cfg(test)]
mod tests;

pub use library::{render_library, render_page};

use crate::desktop_widgets::manager::close_deferred;
use crate::mini_player::WindowFrame;
use crate::region_views::Dirty;
use crate::render_counters::ViewKey;
use crate::responsive::{FULL_WIN_MIN_H, FULL_WIN_MIN_W};
use crate::shell_logic::tree_has_slot;
use crate::state::{ActiveNav, OrbisApp};
use art::{Art, Px};
use gpui::{
    App, AppContext, Bounds, Context, Entity, EntityId, IntoElement, Styled, Window, WindowBackgroundAppearance, WindowBounds, WindowHandle, WindowOptions,
    canvas, fill, point, px, rgb, size,
};
use host::AmpWindow;
use orbis_deck::{LayoutNodeV2, NativeSlot};

/// The look of the windows; controls and behaviour are the same.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Skin {
    #[default]
    Classic,
    Float,
    Cobalt,
}

impl Skin {
    /// The skin whose slot the layout holds.
    fn of(root: &LayoutNodeV2) -> Option<Self> {
        [Self::Classic, Self::Float, Self::Cobalt].into_iter().find(|s| tree_has_slot(root, s.slot()))
    }

    /// Where its library is drawn.
    fn slot(self) -> NativeSlot {
        match self {
            Self::Classic => NativeSlot::ClassicAmp,
            Self::Float => NativeSlot::FloatAmp,
            Self::Cobalt => NativeSlot::CobaltAmp,
        }
    }

    fn backdrop(self) -> WindowBackgroundAppearance {
        if self == Self::Classic { WindowBackgroundAppearance::Opaque } else { WindowBackgroundAppearance::Transparent }
    }

    /// Rows of a list.
    fn ink(self) -> u32 {
        match self {
            Self::Classic => art::GREEN,
            Self::Float => float::ROW,
            Self::Cobalt => cobalt::ROW,
        }
    }

    fn playing(self) -> u32 {
        match self {
            Self::Classic => 0xff_ffff,
            Self::Float => float::CYAN,
            Self::Cobalt => cobalt::PLAYING,
        }
    }

    fn select(self) -> u32 {
        match self {
            Self::Classic => art::SELECT,
            Self::Float => float::SELECT,
            Self::Cobalt => cobalt::SELECT,
        }
    }

    /// Column heads.
    fn head(self) -> u32 {
        match self {
            Self::Classic => art::LABEL,
            Self::Float => float::LIGHT,
            Self::Cobalt => cobalt::LIGHT,
        }
    }

    /// Captions on the window's body.
    fn label(self) -> u32 {
        match self {
            Self::Classic => art::LABEL,
            Self::Float => float::INK_RGB,
            Self::Cobalt => cobalt::INK_RGB,
        }
    }
}

/// The skin's windows; the library is the app's main window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Win {
    Main,
    Eq,
    List,
    Library,
}

impl Win {
    const ALL: [Self; 4] = [Self::Main, Self::Eq, Self::List, Self::Library];
}

struct Drag {
    mouse: (f64, f64),
    moving: Vec<(isize, WindowFrame)>,
    fixed: Vec<WindowFrame>,
}

pub struct AmpState {
    /// The skin's windows are open.
    on: bool,
    skin: Skin,
    /// Pictures of each skin, once it was used; `loading` while they are made.
    sprites: [Option<float_paint::Sprites>; 3],
    loading: [bool; 3],
    views: Vec<(WindowHandle<AmpWindow>, EntityId)>,
    /// AppKit window numbers in `Win` order.
    numbers: [isize; 4],
    shaded: [bool; 4],
    double: bool,
    on_top: bool,
    countdown: bool,
    list_size: (i32, i32),
    /// The library's size once the user picked one.
    lib_size: Option<(f64, f64)>,
    /// `amp_room` when last looked at.
    room: (f64, f64),
    /// The library window came up for a page and goes with it.
    guest: bool,
    drag: Option<Drag>,
    /// The app window's frame before the skin took it.
    before: Option<WindowFrame>,
    pub(crate) library: library::Library,
}

impl Default for AmpState {
    fn default() -> Self {
        Self {
            on: false,
            skin: Skin::Classic,
            sprites: [None, None, None],
            loading: [false; 3],
            views: Vec::new(),
            numbers: [0; 4],
            shaded: [false; 4],
            double: false,
            on_top: false,
            countdown: false,
            list_size: (list_win::MIN_W, 232),
            lib_size: None,
            room: (0.0, 0.0),
            guest: false,
            drag: None,
            before: None,
            library: library::Library::default(),
        }
    }
}

impl AmpState {
    /// Screen points per skin pixel.
    fn scale(&self, win: Win) -> i32 {
        if self.double && matches!(win, Win::Main | Win::Eq) { 2 } else { 1 }
    }

    fn size(&self, win: Win) -> (f64, f64) {
        let shade = self.shaded[win as usize];
        let (w, h) = match win {
            Win::List => self.list_size,
            _ => (main_win::W, main_win::H),
        };
        let s = self.scale(win);
        (f64::from(w * s), f64::from(if shade { main_win::SHADE_H * s } else { h * s }))
    }

    pub(crate) fn is_on(&self) -> bool {
        self.on
    }

    /// What the app window needs behind the skin's library.
    pub(crate) fn backdrop(&self) -> Option<WindowBackgroundAppearance> {
        self.on.then(|| self.skin.backdrop())
    }

    /// The skin's pictures, when they are ready.
    fn pictures(&self) -> Option<float_paint::Sprites> {
        self.sprites[self.skin as usize].clone()
    }

    fn is_open(&self, win: Win) -> bool {
        appkit::frame(self.numbers[win as usize]).is_some()
    }

    /// The windows on screen: which, number and frame.
    fn frames(&self) -> Vec<(Win, isize, WindowFrame)> {
        Win::ALL.into_iter().filter_map(|w| appkit::frame(self.numbers[w as usize]).map(|f| (w, self.numbers[w as usize], f))).collect()
    }
}

impl OrbisApp {
    /// Opens or closes the skin's windows when the active layout gained or lost the skin's slot.
    pub(crate) fn amp_sync(&mut self, cx: &mut Context<'_, Self>) {
        let skin = Skin::of(&self.shell.workspace.layout.root);
        let want = !self.mini_player.active && !self.wizard.active && skin.is_some();
        let mini = self.mini_player.active;
        if let Some(skin) = skin.filter(|s| want && (!self.amp.on || *s != self.amp.skin)) {
            self.amp_dress(skin, cx);
        }
        if want == self.amp.on {
            if !want && !mini {
                self.amp_restore(cx);
            }
            return;
        }
        self.amp.on = want;
        if want {
            // The library starts hidden, so a page left open (Settings, where the theme was picked) goes with it.
            if self.amp_room().0 > 0.0 {
                self.go_home();
            }
            self.amp.room = (0.0, 0.0);
            // A new window renders at once and reads the app, so open them outside this update.
            let app = cx.entity();
            cx.defer(move |cx| open(&app, cx));
            return;
        }
        self.amp.library.stop_typing();
        for (view, _) in self.amp.views.drain(..) {
            close_deferred(view.into(), cx);
        }
        let n = self.amp.numbers[Win::Library as usize];
        self.amp.numbers = [0, 0, 0, n];
        self.shell.traffic_lights = None; // the frame comes back with its buttons showing
        let framed = !self.mini_player.is_shaped();
        cx.spawn(async move |_, _| {
            appkit::framed(n, framed);
            appkit::shadow(n, framed);
            appkit::show(n, true);
        })
        .detach();
        // The mini player sizes and pins the window itself; the rest waits until it is over.
        if !mini {
            self.amp_restore(cx);
        }
    }

    /// Takes on another look; windows that are open keep their places.
    fn amp_dress(&mut self, skin: Skin, cx: &mut Context<'_, Self>) {
        self.amp.skin = skin;
        if self.amp.on {
            let n = self.amp.numbers[Win::Library as usize];
            Self::amp_after(cx, move || appkit::shadow(n, skin == Skin::Classic));
        }
        let i = skin as usize;
        if skin == Skin::Classic || self.amp.sprites[i].is_some() || std::mem::replace(&mut self.amp.loading[i], true) {
            return;
        }
        let svg = cx.svg_renderer();
        let made = cx.background_executor().spawn(async move { float_paint::rasterize(skin, |i| i.to_image_data(svg.clone())) });
        cx.spawn(async move |this, cx| {
            let sprites = made.await;
            let _ = this.update(cx, |app, cx| {
                app.amp.sprites[i] = Some(sprites);
                app.amp_repaint(cx);
                app.invalidate(Dirty::Local(ViewKey::Slot(skin.slot())), cx);
            });
        })
        .detach();
    }

    /// Gives the app window back as it was before the skin.
    fn amp_restore(&mut self, cx: &mut Context<'_, Self>) {
        let Some(f) = self.amp.before.take() else { return };
        let n = self.amp.numbers[Win::Library as usize];
        cx.spawn(async move |_, _| {
            appkit::float(n, false);
            appkit::set_frames(&[(n, f)]);
        })
        .detach();
    }

    /// Repaints the skin's small windows; the library follows the regions like any slot.
    pub(crate) fn amp_repaint(&self, cx: &mut Context<'_, Self>) {
        for (_, id) in &self.amp.views {
            App::notify(cx, *id);
        }
    }

    /// [`Self::amp_repaint`] when `d` is something they show; brings the library back when a page or dialog opened in it
    /// (from the menu bar, a shortcut, a script).
    pub(crate) fn amp_follow(&mut self, d: &Dirty, cx: &mut Context<'_, Self>) {
        if !self.amp.on {
            return;
        }
        let room = self.amp_room();
        if room != std::mem::replace(&mut self.amp.room, room) {
            if room.0 == 0.0 && std::mem::take(&mut self.amp.guest) {
                self.amp_show(Win::Library, false, cx);
            } else if self.amp.is_open(Win::Library) {
                self.amp_fit(cx);
            } else if room.0 > 0.0 {
                self.amp_show(Win::Library, true, cx);
            }
        }
        let shown = matches!(
            d,
            Dirty::ClockSecond | Dirty::Transport | Dirty::Track | Dirty::Volume | Dirty::Queue | Dirty::Fidelity | Dirty::Library | Dirty::Toast | Dirty::All
        );
        if shown {
            self.amp_repaint(cx);
        }
    }

    /// Runs AppKit calls once this update is over (they make gpui call the app back), then repaints the lamps.
    fn amp_after(cx: &mut Context<'_, Self>, f: impl FnOnce() + 'static) {
        cx.spawn(async move |this, cx| {
            f();
            let _ = this.update(cx, |app, cx| app.amp_repaint(cx));
        })
        .detach();
    }

    /// Shows a window docked to the main one, or takes it off screen. The equalizer goes right under the main window and the
    /// playlist at the end of that stack, which makes room and closes up again; the library goes beside it.
    pub(crate) fn amp_show(&mut self, win: Win, on: bool, cx: &mut Context<'_, Self>) {
        let n = self.amp.numbers[win as usize];
        let (now, others): (Vec<_>, Vec<_>) = self.amp.frames().into_iter().partition(|s| s.0 == win);
        let mut moves = Vec::new();
        if on && win == Win::Library && now.is_empty() {
            self.amp.guest = self.amp_room().0 > 0.0;
        }
        if on && win == Win::Library {
            moves.extend(self.amp_dock(false).filter(|_| now.is_empty()).map(|f| (n, f)));
        } else if win != Win::Library && on == now.is_empty() {
            let mut frames: Vec<WindowFrame> = others.iter().map(|s| s.2).collect();
            if let Some((.., f)) = now.first() {
                frames.push(*f);
                dock::resize(&mut frames, others.len(), f.w, 0.0);
            } else if others.first().is_some_and(|s| s.0 == Win::Main) {
                let small = others.iter().filter(|s| s.0 != Win::Library).count(); // the library is the last one
                dock::insert_below(&mut frames, small, win == Win::List, self.amp.size(win), &appkit::mouse().1);
            }
            moves = others.iter().map(|s| s.1).chain([n]).zip(frames).collect();
            moves.truncate(others.len() + usize::from(on));
        }
        if !on && win == Win::Library && self.amp_room().0 > 0.0 {
            self.go_home(); // or the page would still cover the library when it comes back
            self.invalidate(Dirty::All, cx);
        }
        Self::amp_after(cx, move || {
            appkit::set_frames(&moves);
            appkit::show(n, on);
        });
    }

    /// The least size of the page or dialog that is open over the library, which only that window can show; 0 without one.
    fn amp_room(&self) -> (f64, f64) {
        let page =
            self.nav == ActiveNav::Settings || self.karaoke_open || self.visualizer.open || self.spectro_drawer.open || self.engine_ui.tag_inspector.open;
        let (w, h) = match (page, &self.modal) {
            (true, _) => (FULL_WIN_MIN_W, FULL_WIN_MIN_H),
            (_, Some(_)) => (450.0, 348.0),
            _ => return (0.0, 0.0),
        };
        let zoom = self.shell.zoom.max(0.1);
        (f64::from(w * zoom), f64::from(h * zoom))
    }

    fn amp_library_min(&self) -> (f64, f64) {
        (f64::from(lib_win::MIN_W as f32 * self.shell.zoom.max(0.1)), f64::from(lib_win::MIN_H))
    }

    /// The library docked beside the main window, on its `left` if there is a choice. As tall as what is docked there, twice
    /// as wide as the main window, unless the user sized it or a page needs more.
    fn amp_dock(&self, left: bool) -> Option<WindowFrame> {
        let shown: Vec<WindowFrame> = self.amp.frames().into_iter().filter(|s| s.0 != Win::Library).map(|s| s.2).collect();
        appkit::frame(self.amp.numbers[Win::Main as usize])?; // it comes first in `shown`
        let column: Vec<WindowFrame> = dock::attached(&shown, 0).into_iter().map(|i| shown[i]).collect();
        let bottom = column.iter().map(|f| f.y).fold(f64::INFINITY, f64::min);
        let min = self.amp_library_min();
        let (w, h) = self.amp.lib_size.unwrap_or((f64::from(main_win::W * 2), (column[0].y + column[0].h - bottom).max(f64::from(main_win::H * 2))));
        let size = (w.max(min.0).max(self.amp.room.0), h.max(min.1).max(self.amp.room.1));
        Some(dock::beside_column(&column, size, min.0, left, &appkit::mouse().1))
    }

    /// Gives the open library the size it needs now, docked where it was.
    fn amp_fit(&mut self, cx: &mut Context<'_, Self>) {
        let shown = self.amp.frames();
        let frames: Vec<WindowFrame> = shown.iter().map(|s| s.2).collect();
        let Some(i) = shown.iter().position(|s| s.0 == Win::Library) else { return };
        let (n, now) = (shown[i].1, frames[i]);
        let Some(docked) = self.amp_dock(now.x < frames[0].x) else { return };
        // Pulled off the main window, it stays where the user left it.
        let free = WindowFrame { x: now.x, y: now.y + now.h - docked.h, ..docked };
        let to = if dock::attached(&frames, 0).contains(&i) { docked } else { dock::keep_inside(free, &appkit::mouse().1) };
        if (to.w, to.h) != (now.w, now.h) {
            Self::amp_after(cx, move || appkit::set_frames(&[(n, to)]));
        }
    }

    fn amp_toggle(&mut self, win: Win, cx: &mut Context<'_, Self>) {
        self.amp_show(win, !self.amp.is_open(win), cx);
    }

    /// Applies the new size of `wins` (shade, double size, the playlist's corner); docked windows follow.
    fn amp_resize(&mut self, wins: &[Win], cx: &mut Context<'_, Self>) {
        let shown = self.amp.frames();
        let mut frames: Vec<WindowFrame> = shown.iter().map(|s| s.2).collect();
        for win in wins {
            if let Some(i) = shown.iter().position(|s| s.0 == *win) {
                let (w, h) = self.amp.size(*win);
                dock::resize(&mut frames, i, w, h);
            }
        }
        let moves: Vec<_> = shown.iter().map(|s| s.1).zip(frames).collect();
        Self::amp_after(cx, move || appkit::set_frames(&moves));
    }

    fn amp_shade(&mut self, win: Win, cx: &mut Context<'_, Self>) {
        self.amp.shaded[win as usize] ^= true;
        self.amp_resize(&[win], cx);
    }

    fn amp_double(&mut self, cx: &mut Context<'_, Self>) {
        self.amp.double ^= true;
        self.amp_resize(&[Win::Main, Win::Eq], cx);
    }

    fn amp_on_top(&mut self, cx: &mut Context<'_, Self>) {
        self.amp.on_top ^= true;
        let (numbers, on) = (self.amp.numbers, self.amp.on_top);
        Self::amp_after(cx, move || numbers.into_iter().for_each(|n| appkit::float(n, on)));
    }

    /// Resizes the playlist from its corner to `w` x `h` skin pixels, rounded to the border tiles.
    fn amp_list_size(&mut self, w: i32, h: i32, cx: &mut Context<'_, Self>) {
        let to = list_win::snap_size(w, h);
        if to != self.amp.list_size {
            self.amp.list_size = to;
            self.amp_resize(&[Win::List], cx);
        }
    }

    /// Starts dragging `win` by its title bar; the main window takes everything docked to it along.
    pub(crate) fn amp_drag_start(&mut self, win: Win) {
        let shown = self.amp.frames();
        let Some(i) = shown.iter().position(|s| s.0 == win) else { return };
        let frames: Vec<WindowFrame> = shown.iter().map(|s| s.2).collect();
        let group = if win == Win::Main { dock::attached(&frames, i) } else { vec![i] };
        let (moving, fixed): (Vec<usize>, Vec<usize>) = (0..frames.len()).partition(|j| group.contains(j));
        self.amp.drag = Some(Drag {
            mouse: appkit::mouse().0,
            moving: moving.into_iter().map(|j| (shown[j].1, frames[j])).collect(),
            fixed: fixed.into_iter().map(|j| frames[j]).collect(),
        });
    }

    /// Starts dragging the app window itself, for a player without a title bar.
    pub(crate) fn amp_drag_window(&mut self, window: &Window) {
        let n = appkit::number(window);
        self.amp.drag = appkit::last_frame(n).map(|f| Drag { mouse: appkit::mouse().0, moving: vec![(n, f)], fixed: Vec::new() });
    }

    pub(crate) fn amp_drag_move(&mut self, cx: &mut Context<'_, Self>) {
        let Some(d) = &self.amp.drag else { return };
        let (at, screen) = appkit::mouse();
        let from: Vec<WindowFrame> = d.moving.iter().map(|m| m.1).collect();
        let (dx, dy) = dock::snap(&from, &d.fixed, &screen, at.0 - d.mouse.0, at.1 - d.mouse.1);
        let to: Vec<_> = d.moving.iter().map(|(n, f)| (*n, WindowFrame { x: f.x + dx, y: f.y + dy, ..*f })).collect();
        cx.spawn(async move |_, _| appkit::set_frames(&to)).detach();
    }

    /// Resizes the library by its corner, after `amp_drag_start`.
    pub(crate) fn amp_stretch(&mut self, cx: &mut Context<'_, Self>) {
        let min = self.amp_library_min();
        let Some((d, &(n, f))) = self.amp.drag.as_ref().and_then(|d| Some((d, d.moving.first()?))) else { return };
        let ((x, y), screen) = appkit::mouse();
        let to = dock::stretch(f, &d.fixed, &screen, x - d.mouse.0, d.mouse.1 - y, min);
        self.amp.lib_size = Some((to.w, to.h));
        cx.spawn(async move |_, _| appkit::set_frames(&[(n, to)])).detach();
    }

    /// Pauses at the start of the track.
    pub(crate) fn stop_playback(&mut self) {
        if self.is_playing() {
            self.toggle_play();
        }
        self.seek_to(0.0);
    }

    /// Switches every equalizer band on, or all of them off.
    pub(crate) fn toggle_eq(&mut self) {
        let on = !self.session.dsp.bands.iter().any(|b| b.enabled);
        self.edit_eq(|cfg| cfg.bands.iter_mut().for_each(|b| b.enabled = on));
    }

    /// Changes the equalizer; an edit that comes to nothing within the limits does nothing, as every apply is also saved.
    pub(crate) fn edit_eq(&mut self, edit: impl FnOnce(&mut orbis_types::DspConfig)) {
        let mut cfg = self.session.dsp.clone();
        edit(&mut cfg);
        orbis_control::enforce_safe_headroom(&mut cfg);
        if cfg != self.session.dsp {
            self.apply_dsp_silent(cfg);
        }
    }

    /// Sets the gain of one equalizer band, which switches it on.
    pub(crate) fn set_eq_band(&mut self, i: usize, db: f64) {
        self.edit_eq(|cfg| {
            if let Some(b) = cfg.bands.get_mut(i) {
                (b.gain_db, b.enabled) = (db, true);
            }
        });
    }

    pub(crate) fn amp_drag_end(&mut self) {
        self.amp.drag = None;
    }
}

/// Opens the main, equalizer and playlist windows, stacked where the app window was, and hides that one (the library).
fn open(app: &Entity<OrbisApp>, cx: &mut App) {
    if !app.read(cx).amp.on || !app.read(cx).amp.views.is_empty() {
        return;
    }
    let library = app.read(cx).desktop_widgets.main_window;
    let library = library.and_then(|w| w.update(cx, |_, w, _| appkit::number(w)).ok()).unwrap_or(0);
    let mut numbers = [0, 0, 0, library];
    let mut views = Vec::new();
    for win in [Win::Main, Win::Eq, Win::List] {
        let (w, h) = app.read(cx).amp.size(win);
        let opts = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::new(point(px(0.0), px(0.0)), size(px(w as f32), px(h as f32))))),
            titlebar: None,
            focus: false,
            show: false,
            is_movable: false,
            is_resizable: false,
            is_minimizable: false,
            ..Default::default()
        };
        let host = app.clone();
        let Ok(handle) = cx.open_window(opts, move |window, cx| cx.new(|cx| AmpWindow::new(host, win, window, cx))) else { continue };
        if let Ok((n, id)) = handle.update(cx, |_, window, cx| (appkit::number(window), cx.entity_id())) {
            numbers[win as usize] = n;
            views.push((handle, id));
        }
    }
    let screen = appkit::mouse().1;
    let frames = app.update(cx, |app, _| {
        app.amp.numbers = numbers;
        app.amp.views = views;
        app.amp.before = app.amp.before.or_else(|| appkit::last_frame(library));
        let sizes = [Win::Main, Win::List].map(|w| app.amp.size(w));
        dock::first_layout(&app.amp.before.unwrap_or(screen), sizes, f64::from(main_win::W * 2), &screen)
    });
    let (on_top, shadow) = (app.read(cx).amp.on_top, app.read(cx).amp.skin == Skin::Classic);
    cx.spawn(async move |_| {
        numbers[..3].iter().for_each(|n| appkit::dress(*n));
        numbers.iter().for_each(|n| appkit::float(*n, on_top));
        appkit::framed(library, false);
        numbers.iter().for_each(|n| appkit::shadow(*n, shadow));
        appkit::set_frames(&[numbers[Win::Main as usize], numbers[Win::List as usize]].into_iter().zip(frames).collect::<Vec<_>>());
        // Hidden until it is asked for (the bolt, or a page opening in it); the equalizer waits for EQ.
        appkit::show(library, false);
        // The main window last, so it ends up in front with the keyboard.
        [Win::List, Win::Main].into_iter().for_each(|w| appkit::show(numbers[w as usize], true));
    })
    .detach();
}

/// Draws `art` at `scale`, edges rounded to whole screen pixels so neighbouring rectangles leave no seams.
pub(crate) fn paint(art: Art, scale: f32) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let dots = window.scale_factor();
            let at = |v: i32| (v as f32 * scale * dots).round() / dots;
            for Px { x, y, w, h, c } in art.0 {
                let origin = point(bounds.origin.x + px(at(x)), bounds.origin.y + px(at(y)));
                window.paint_quad(fill(Bounds::new(origin, size(px(at(x + w) - at(x)), px(at(y + h) - at(y)))), rgb(c)));
            }
        },
    )
    .absolute()
    .size_full()
}
