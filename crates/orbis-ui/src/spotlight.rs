//! Spotlight: a global hotkey (⌥Space) opens a floating search bar over any app. Type to search the
//! library, ↑/↓ + Enter (or click) plays a track; a strip under the bar shows what is playing.
//! It outlives the main window: closing that window only hides it while the hotkey listens, and the
//! Spotlight panel never activates Orbis (no main window jumping forward).
//! The query is an `OrbisApp` text field (`active_text_buf`), so editing and the IME work as in-app fields.

mod hotkey;
mod view;

use crate::state::OrbisApp;
use gpui::{
    AnyWindowHandle, App, AppContext, Bounds, Context, Entity, KeyDownEvent, WindowBackgroundAppearance, WindowBounds, WindowHandle, WindowKind, WindowOptions,
    point, px, size,
};
use orbis_types::{OrbisCommand, OrbisResponse, SearchHitKind};
use std::time::Duration;
use view::SpotlightView;

const WIN_W: f32 = 680.0;
// shortcut: fixed-height transparent window (clicks on its empty part close it); resize to content if that bothers.
const WIN_H: f32 = 600.0;
const MAX_HITS: usize = 50;
const ROW_H: f32 = 52.0;
/// Rows shown before the list scrolls.
const VISIBLE_ROWS: f32 = 8.0;
const STRIP_DELAY_MS: u64 = 1000;
const STRIP_SLIDE_MS: u64 = 700;
const STRIP_HOLD: f32 = STRIP_DELAY_MS as f32 / (STRIP_DELAY_MS + STRIP_SLIDE_MS) as f32;

#[derive(Default)]
pub struct SpotlightState {
    pub window: Option<AnyWindowHandle>,
    pub query: String,
    /// Track ids of the current hits.
    pub hits: Vec<String>,
    pub sel: usize,
    search_gen: u64,
    /// The last search for the current query finished (so an empty `hits` means no matches).
    searched: bool,
}

static HOTKEY_ON: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The ⌥Space hotkey is registered, so the app must stay alive without its main window.
pub fn hotkey_active() -> bool {
    HOTKEY_ON.load(std::sync::atomic::Ordering::Relaxed)
}

/// Registers the global hotkey and toggles Spotlight on each press.
pub fn install(main: WindowHandle<OrbisApp>, cx: &mut App) {
    let (tx, rx) = async_channel::bounded::<()>(4);
    if !hotkey::register(tx) {
        eprintln!("orbis: spotlight hotkey ⌥Space is taken by another app");
        return;
    }
    HOTKEY_ON.store(true, std::sync::atomic::Ordering::Relaxed);
    cx.spawn(async move |cx| {
        while rx.recv().await.is_ok() {
            let _ = main.update(cx, |app, _, cx| app.toggle_spotlight(cx));
        }
    })
    .detach();
}

impl OrbisApp {
    pub fn toggle_spotlight(&mut self, cx: &mut Context<'_, Self>) {
        if self.spotlight.window.is_some() {
            self.close_spotlight(cx);
            return;
        }
        self.spotlight = SpotlightState::default();
        // A new window renders synchronously and reads OrbisApp, so open it outside this update.
        let app = cx.entity();
        cx.defer(move |cx| {
            let Some(h) = open_window(app.clone(), cx) else { return };
            app.update(cx, |a, cx| {
                a.spotlight.window = Some(h);
                a.notify_other_windows(cx);
            });
        });
    }

    pub fn close_spotlight(&mut self, cx: &mut Context<'_, Self>) {
        if let Some(h) = self.spotlight.window.take() {
            crate::desktop_widgets::manager::close_deferred(h, cx);
        }
        self.spotlight = SpotlightState::default();
        self.notify_other_windows(cx);
    }

    fn spotlight_key(&mut self, ev: &KeyDownEvent, cx: &mut Context<'_, Self>) {
        let s = &mut self.spotlight;
        // ⌘1…⌘9 plays that hit straight away.
        let digit = ev.keystroke.key.parse::<usize>().ok().filter(|n| (1..=9).contains(n));
        if ev.keystroke.modifiers.platform
            && let Some(n) = digit
        {
            if let Some(id) = s.hits.get(n - 1).cloned() {
                s.sel = n - 1;
                self.start_track_from_shelf(&id);
            }
            cx.stop_propagation();
            self.notify_other_windows(cx);
            return;
        }
        match ev.keystroke.key.as_str() {
            "escape" => self.close_spotlight(cx),
            "enter" => {
                if let Some(id) = s.hits.get(s.sel).cloned() {
                    self.start_track_from_shelf(&id);
                }
            }
            "up" => s.sel = s.sel.saturating_sub(1),
            "down" => s.sel = (s.sel + 1).min(s.hits.len().saturating_sub(1)),
            "tab" => {}
            _ => {
                if crate::text_field::apply_text_key(&mut s.query, ev, cx) {
                    self.schedule_spotlight_search(cx);
                }
                // Typed text arrives through the IME, so the key must reach it.
                if crate::text_field::passes_to_ime(ev) {
                    self.notify_other_windows(cx);
                    return;
                }
            }
        }
        cx.stop_propagation();
        self.notify_other_windows(cx);
    }

    /// Called on every query edit (keys and IME); queries the engine after a short quiet period.
    pub(crate) fn schedule_spotlight_search(&mut self, cx: &mut Context<'_, Self>) {
        self.spotlight.search_gen = self.spotlight.search_gen.wrapping_add(1);
        self.spotlight.searched = false;
        if self.spotlight.query.trim().is_empty() {
            self.spotlight.hits.clear();
            return;
        }
        let search_gen = self.spotlight.search_gen;
        cx.spawn(async move |this, cx| {
            gpui::Timer::after(Duration::from_millis(crate::search::SEARCH_DEBOUNCE_MS)).await;
            let _ = this.update(cx, |app, cx| {
                if app.spotlight.search_gen == search_gen {
                    app.refresh_spotlight();
                    app.notify_other_windows(cx);
                }
            });
        })
        .detach();
    }

    fn refresh_spotlight(&mut self) {
        let query = self.spotlight.query.trim().to_string();
        self.audio.request(OrbisCommand::Search { query: query.clone(), limit: MAX_HITS * 2 }, |app, r, _| {
            let OrbisResponse::Search(hits) = r else { return };
            let mut seen = std::collections::HashSet::new();
            let ids: Vec<String> = hits
                .into_iter()
                .filter(|h| matches!(h.kind, SearchHitKind::Track | SearchHitKind::Credit))
                .map(|h| h.id)
                .filter(|id| seen.insert(id.clone()))
                .collect();
            // Only hits the catalog still has; their rows go to the rows by id the window draws from.
            let queries = app.queries.clone();
            app.audio.when(async move { queries.ask(|r| orbis_types::QueryRequest::Rows(ids, r)).await }, move |app, rows, cx| {
                if app.spotlight.query.trim() != query {
                    return;
                }
                let rows = rows.unwrap_or_default();
                app.pages.cache.remember(&rows);
                app.spotlight.hits = rows.into_iter().take(MAX_HITS).map(|t| t.id).collect();
                app.spotlight.sel = 0;
                app.spotlight.searched = true;
                // The hits show in the Spotlight window.
                app.notify_other_windows(cx);
            });
        });
    }
}

fn open_window(app: Entity<OrbisApp>, cx: &mut App) -> Option<AnyWindowHandle> {
    let screen = cx.primary_display()?.bounds();
    let origin = point(screen.origin.x + (screen.size.width - px(WIN_W)) / 2.0, screen.origin.y + screen.size.height * 0.22);
    let opts = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(origin, size(px(WIN_W), px(WIN_H))))),
        titlebar: None,
        focus: true,
        show: true,
        // Non-activating panel above every app and Space, like Spotlight: Orbis itself stays in the back.
        kind: WindowKind::PopUp,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        window_background: WindowBackgroundAppearance::Transparent,
        ..Default::default()
    };
    let h = cx.open_window(opts, |window, cx| cx.new(|cx| SpotlightView::new(app, window, cx))).ok()?;
    Some(h.into())
}
