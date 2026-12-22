//! The Classic Amp skin: a Winamp-style main window, equalizer and playlist in windows of their own that snap together,
//! and the library in the app's main window (`NativeSlot::ClassicAmp`). Drawn natively; there are no skin files.
//! shortcut: window positions and which windows are open last for the session; save them with the UI state if that is missed.

mod appkit;
mod art;
mod dock;
mod eq_win;
mod host;
mod lib_win;
mod library;
mod list_win;
mod main_win;
#[cfg(test)]
mod tests;

pub use library::render_library;

use crate::desktop_widgets::manager::close_deferred;
use crate::mini_player::WindowFrame;
use crate::region_views::Dirty;
use crate::shell_logic::tree_has_slot;
use crate::state::OrbisApp;
use art::{Art, Px};
use gpui::{
    App, AppContext, Bounds, Context, Entity, EntityId, IntoElement, Styled, WindowBounds, WindowHandle, WindowOptions, canvas, fill, point, px, rgb, size,
};
use host::AmpWindow;
use orbis_deck::NativeSlot;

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
    views: Vec<(WindowHandle<AmpWindow>, EntityId)>,
    /// AppKit window numbers in `Win` order.
    numbers: [isize; 4],
    shaded: [bool; 4],
    double: bool,
    on_top: bool,
    countdown: bool,
    list_size: (i32, i32),
    /// Where a closed window was, relative to the main one.
    away: [(f64, f64); 4],
    drag: Option<Drag>,
    /// The app window's frame before the skin took it.
    before: Option<WindowFrame>,
    pub(crate) library: library::Library,
}

impl Default for AmpState {
    fn default() -> Self {
        Self {
            on: false,
            views: Vec::new(),
            numbers: [0; 4],
            shaded: [false; 4],
            double: false,
            on_top: false,
            countdown: false,
            list_size: (list_win::MIN_W, 232),
            away: [(0.0, 0.0); 4],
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
        let want = !self.mini_player.active && !self.wizard.active && tree_has_slot(&self.shell.workspace.layout.root, NativeSlot::ClassicAmp);
        if want == self.amp.on {
            return;
        }
        self.amp.on = want;
        if want {
            // A new window renders at once and reads the app, so open them outside this update.
            let app = cx.entity();
            cx.defer(move |cx| open(&app, cx));
            return;
        }
        self.amp.library.stop_typing();
        for (view, _) in self.amp.views.drain(..) {
            close_deferred(view.into(), cx);
        }
        // The mini player sizes and pins the window itself; the frame waits for the skin's end.
        let mini = self.mini_player.active;
        let before = if mini { None } else { self.amp.before.take() };
        let n = self.amp.numbers[Win::Library as usize];
        self.amp.numbers = [0; 4];
        cx.spawn(async move |_, _| {
            appkit::movable(n, true);
            appkit::show(n, true);
            if !mini {
                appkit::float(n, false);
            }
            if let Some(f) = before {
                appkit::set_frames(&[(n, f)]);
            }
        })
        .detach();
    }

    /// Repaints the skin's small windows; the library follows the regions like any slot.
    pub(crate) fn amp_repaint(&self, cx: &mut Context<'_, Self>) {
        for (_, id) in &self.amp.views {
            App::notify(cx, *id);
        }
    }

    /// [`Self::amp_repaint`] when `d` is something they show.
    pub(crate) fn amp_follow(&self, d: &Dirty, cx: &mut Context<'_, Self>) {
        let shown =
            matches!(d, Dirty::ClockSecond | Dirty::Transport | Dirty::Track | Dirty::Volume | Dirty::Queue | Dirty::Fidelity | Dirty::Library | Dirty::All);
        if self.amp.on && shown {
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

    /// Shows a window where it was relative to the main one, or takes it off screen.
    pub(crate) fn amp_show(&mut self, win: Win, on: bool, cx: &mut Context<'_, Self>) {
        let (i, n) = (win as usize, self.amp.numbers[win as usize]);
        let main = appkit::frame(self.amp.numbers[Win::Main as usize]);
        let now = appkit::frame(n);
        let mut place = None;
        if let Some(main) = main {
            match now {
                Some(f) if !on => self.amp.away[i] = (f.x - main.x, f.y + f.h - main.y - main.h),
                None if on => {
                    let ((dx, dy), (w, h)) = (self.amp.away[i], self.amp.size(win));
                    // The library keeps its size: AppKit remembers the frame of a window off screen, only its place moves.
                    place = (win != Win::Library).then(|| WindowFrame { x: main.x + dx, y: main.y + main.h + dy - h, w, h });
                }
                _ => {}
            }
        }
        Self::amp_after(cx, move || {
            if let Some(f) = place {
                appkit::set_frames(&[(n, f)]);
            }
            appkit::show(n, on);
        });
    }

    fn amp_toggle(&mut self, win: Win, cx: &mut Context<'_, Self>) {
        self.amp_show(win, !self.amp.is_open(win), cx);
    }

    /// Applies `win`'s new size (shade, double size); docked windows follow.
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
        if to == self.amp.list_size {
            return;
        }
        self.amp.list_size = to;
        let n = self.amp.numbers[Win::List as usize];
        if let Some(f) = appkit::frame(n) {
            let (w, h) = self.amp.size(Win::List);
            Self::amp_after(cx, move || appkit::set_frames(&[(n, WindowFrame { x: f.x, y: f.y + f.h - h, w, h })]));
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

    pub(crate) fn amp_drag_move(&mut self, cx: &mut Context<'_, Self>) {
        let Some(d) = &self.amp.drag else { return };
        let (at, screen) = appkit::mouse();
        let from: Vec<WindowFrame> = d.moving.iter().map(|m| m.1).collect();
        let (dx, dy) = dock::snap(&from, &d.fixed, &screen, at.0 - d.mouse.0, at.1 - d.mouse.1);
        let to: Vec<_> = d.moving.iter().map(|(n, f)| (*n, WindowFrame { x: f.x + dx, y: f.y + dy, ..*f })).collect();
        cx.spawn(async move |_, _| appkit::set_frames(&to)).detach();
    }

    pub(crate) fn amp_drag_end(&mut self) {
        self.amp.drag = None;
    }
}

/// Opens the main, equalizer and playlist windows and lines all four up.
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
    let frames = app.update(cx, |app, _| {
        app.amp.numbers = numbers;
        app.amp.views = views;
        app.amp.before = app.amp.before.or_else(|| appkit::frame(library));
        // A hidden library has no frame to go by: use the screen.
        let base = (library > 0).then(|| app.amp.before.unwrap_or_else(|| appkit::mouse().1));
        base.map(|f| {
            let (small, list) = ([app.amp.size(Win::Main), app.amp.size(Win::Eq)], app.amp.size(Win::List));
            // Round the playlist down to its resize steps so the stack never outgrows the screen.
            let list_h = |room: f64| f64::from(list_win::snap_size(0, room as i32 - list_win::STEP_H / 2).1);
            let to = dock::first_layout(f, small, list.0, list_h, &appkit::mouse().1);
            app.amp.list_size.1 = to[2].h as i32;
            to
        })
    });
    let on_top = app.read(cx).amp.on_top;
    cx.spawn(async move |_| {
        numbers[..3].iter().for_each(|n| appkit::dress(*n));
        numbers.iter().for_each(|n| appkit::float(*n, on_top));
        appkit::movable(library, false);
        if let Some(f) = frames {
            appkit::set_frames(&numbers.into_iter().zip(f).collect::<Vec<_>>());
        }
        // The main window last, so it ends up in front with the keyboard.
        numbers[..3].iter().rev().for_each(|n| appkit::show(*n, true));
    })
    .detach();
}

/// Draws `art` at `scale`, edges rounded to whole points so neighbouring rectangles leave no seams.
fn paint(art: Art, scale: f32) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let at = |v: i32| (v as f32 * scale).round();
            for Px { x, y, w, h, c } in art.0 {
                let origin = point(bounds.origin.x + px(at(x)), bounds.origin.y + px(at(y)));
                window.paint_quad(fill(Bounds::new(origin, size(px(at(x + w) - at(x)), px(at(y + h) - at(y)))), rgb(c)));
            }
        },
    )
    .absolute()
    .size_full()
}
