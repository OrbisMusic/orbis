//! Spotlight: a global hotkey (⌥Space) opens a floating search bar over any app. Type to search the
//! library, ↑/↓ + Enter (or click) plays a track; a strip under the bar shows what is playing.
//! It outlives the main window: closing that window only hides it while the hotkey listens, and the
//! Spotlight panel never activates Orbis (no main window jumping forward).
//! The query is an `OrbisApp` text field (`active_text_buf`), so editing and the IME work as in-app fields.

use crate::assets::icon_svg;
use crate::i18n::t;
use crate::play_morph::play_pause_icon;
use crate::state::OrbisApp;
use gpui::{
    Animation, AnimationExt, AnyWindowHandle, App, AppContext, Bounds, Context, Entity, FocusHandle, FontWeight, InteractiveElement, IntoElement, KeyDownEvent,
    MouseButton, ParentElement, Render, Rgba, SharedString, StatefulInteractiveElement, Styled, Window, WindowBackgroundAppearance, WindowBounds, WindowHandle,
    WindowKind, WindowOptions, div, ease_out_quint, point, prelude::FluentBuilder, px, size,
};
use orbis_types::{OrbisCommand, OrbisResponse, SearchHitKind};
use std::time::Duration;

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
    pub fn toggle_spotlight(&mut self, cx: &mut Context<Self>) {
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
                cx.notify();
            });
        });
    }

    pub fn close_spotlight(&mut self, cx: &mut Context<Self>) {
        if let Some(h) = self.spotlight.window.take() {
            crate::desktop_widgets::manager::close_deferred(h, cx);
        }
        self.spotlight = SpotlightState::default();
        cx.notify();
    }

    fn spotlight_key(&mut self, ev: &KeyDownEvent, cx: &mut Context<Self>) {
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
            cx.notify();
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
                    cx.notify();
                    return;
                }
            }
        }
        cx.stop_propagation();
        cx.notify();
    }

    /// Called on every query edit (keys and IME); queries the engine after a short quiet period.
    pub(crate) fn schedule_spotlight_search(&mut self, cx: &mut Context<Self>) {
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
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn refresh_spotlight(&mut self) {
        let query = self.spotlight.query.trim().to_string();
        let OrbisResponse::Search(hits) = self.audio.send(OrbisCommand::Search { query, limit: MAX_HITS * 2 }) else { return };
        let mut seen = std::collections::HashSet::new();
        self.spotlight.hits = hits
            .into_iter()
            .filter(|h| matches!(h.kind, SearchHitKind::Track | SearchHitKind::Credit))
            .map(|h| h.id)
            .filter(|id| self.track_index.contains_key(id) && seen.insert(id.clone()))
            .take(MAX_HITS)
            .collect();
        self.spotlight.sel = 0;
        self.spotlight.searched = true;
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

pub struct SpotlightView {
    app: Entity<OrbisApp>,
    focus: FocusHandle,
    /// ⌘ is down: each hit shows its ⌘1…⌘9 shortcut.
    cmd_held: bool,
    scroll: gpui::ScrollHandle,
    /// Selection last scrolled into view (arrow keys move it past the visible rows).
    shown_sel: usize,
}

impl SpotlightView {
    fn new(app: Entity<OrbisApp>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus);
        // The card draws its own shadow; AppKit's would outline the whole transparent frame.
        crate::desktop_widgets::window_ctl::drop_shadow(window);
        cx.observe(&app, |_, _, cx| cx.notify()).detach();
        // Clicking anywhere else closes it, as Spotlight does.
        cx.observe_window_activation(window, |this, window, cx| {
            if !window.is_window_active() {
                this.app.update(cx, |a, cx| a.close_spotlight(cx));
            }
        })
        .detach();
        // However the window goes away (⌘W too), the query must stop being the active text field.
        let me = window.window_handle().window_id();
        cx.on_release(move |this, cx| {
            this.app.update(cx, |a, cx| {
                if a.spotlight.window.is_some_and(|h| h.window_id() == me) {
                    a.spotlight = SpotlightState::default();
                    cx.notify();
                }
            });
        })
        .detach();
        Self { app, focus, cmd_held: false, scroll: gpui::ScrollHandle::new(), shown_sel: 0 }
    }
}

impl Render for SpotlightView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let handle = self.app.clone();
        let cmd_held = self.cmd_held;
        let app = self.app.read(cx);
        let p = app.render_palette();
        let loc = app.session.locale;
        let s = &app.spotlight;
        if s.sel != self.shown_sel {
            self.shown_sel = s.sel;
            self.scroll.scroll_to_item(s.sel);
        }
        crate::text_field::sync_field(Some(&s.query));

        let act = |f: fn(&mut OrbisApp, &mut Context<OrbisApp>)| {
            let h = handle.clone();
            move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut App| {
                h.update(cx, |a, cx| {
                    f(a, cx);
                    cx.notify();
                })
            }
        };

        let input = div()
            .h(px(60.0))
            .px(px(20.0))
            .flex()
            .items_center()
            .gap(px(14.0))
            .child(icon_svg("orbit", 24.0, p.accent))
            .child(crate::text_field::field_text(&s.query, t(loc, "spotlight.placeholder"), true, 22.0, p).text_size(px(20.0)))
            // Route the macOS input method (Vietnamese Telex/VNI…) to the query.
            .child({
                let (focus, entity) = (self.focus.clone(), handle.clone());
                gpui::canvas(
                    |_, _, _| {},
                    move |bounds, _, window, cx| {
                        window.handle_input(&focus, gpui::ElementInputHandler::new(bounds, entity), cx);
                    },
                )
                .absolute()
                .size_0()
            });

        let rows: Vec<_> = s
            .hits
            .iter()
            .enumerate()
            .filter_map(|(i, id)| {
                let tr = app.track_by_id(id)?;
                let (h, id) = (handle.clone(), id.clone());
                Some(
                    div()
                        .id(SharedString::from(format!("spot-{i}")))
                        .h(px(ROW_H))
                        .flex_shrink_0()
                        .px(px(12.0))
                        .mx(px(8.0))
                        .rounded(px(10.0))
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .cursor_pointer()
                        .when(i == s.sel, |el| el.bg(Rgba { a: 0.18, ..p.accent }))
                        .hover(|el| el.bg(Rgba { a: 0.10, ..p.accent }))
                        .child(div().size(px(36.0)).flex_shrink_0().child(crate::cover::render_track_cover(tr, px(6.0))))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.0))
                                .flex()
                                .flex_col()
                                .child(div().w_full().text_size(px(14.0)).font_weight(FontWeight::MEDIUM).text_color(p.ink).truncate().child(tr.title.clone()))
                                .child(div().w_full().text_size(px(12.0)).text_color(p.muted).truncate().child(format!("{} · {}", tr.artist, tr.album))),
                        )
                        .when(cmd_held, |el| {
                            el.child(
                                div()
                                    .flex_shrink_0()
                                    .px(px(7.0))
                                    .py(px(2.0))
                                    .rounded(px(6.0))
                                    .bg(p.badge_bg)
                                    .border_1()
                                    .border_color(p.badge_border)
                                    .text_size(px(11.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.subtle)
                                    .child(format!("⌘{}", i + 1)),
                            )
                        })
                        .on_click(move |_, _, cx| {
                            h.update(cx, |a, cx| {
                                a.spotlight.sel = i;
                                a.start_track_from_shelf(&id);
                                cx.notify();
                            })
                        }),
                )
            })
            .collect();
        let no_hits = rows.is_empty() && s.searched;

        let panel = div()
            .w_full()
            .rounded(px(16.0))
            .bg(p.modal)
            .border_1()
            .border_color(p.edge)
            .shadow_lg()
            .overflow_hidden()
            .flex()
            .flex_col()
            .child(input)
            .when(!rows.is_empty() || no_hits, |el| el.child(div().h(px(1.0)).bg(p.hairline)))
            // Scrolls past VISIBLE_ROWS; a plain overflow div draws no scrollbar.
            .when(!rows.is_empty(), |el| {
                el.child(
                    div()
                        .id("spot-list")
                        .max_h(px(ROW_H * VISIBLE_ROWS + 16.0))
                        .overflow_y_scroll()
                        .track_scroll(&self.scroll)
                        .py(px(8.0))
                        .flex()
                        .flex_col()
                        .children(rows),
                )
            })
            .when(no_hits, |el| el.child(div().px(px(20.0)).py(px(14.0)).text_size(px(13.0)).text_color(p.muted).child(t(loc, "spotlight.empty"))));

        // The now-playing strip tucks under the panel, a little narrower. Live radio wins: it is what you hear.
        let btn = |id: &'static str, icon: &'static str, f: fn(&mut OrbisApp, &mut Context<OrbisApp>)| {
            div()
                .id(id)
                .size(px(28.0))
                .rounded(px(14.0))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|el| el.bg(p.hover))
                .child(icon_svg(icon, 14.0, p.ink))
                .on_click(act(f))
        };
        let strip_shell = |art: gpui::AnyElement, title: String, sub: String| {
            div()
                .mx(px(36.0))
                .h(px(48.0))
                .px(px(16.0))
                .rounded_b(px(14.0))
                .bg(p.surface)
                .border_1()
                .border_t_0()
                .border_color(p.edge)
                .flex()
                .items_center()
                .gap(px(10.0))
                .child(div().size(px(28.0)).flex_shrink_0().child(art))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .flex()
                        .items_baseline()
                        .gap(px(8.0))
                        .overflow_hidden()
                        .child(div().min_w(px(0.0)).text_size(px(13.0)).font_weight(FontWeight::MEDIUM).text_color(p.ink).truncate().child(title))
                        .child(div().flex_shrink_0().max_w(px(180.0)).text_size(px(12.0)).text_color(p.muted).truncate().child(sub)),
                )
        };
        let radio = &app.radio_player;
        let strip = if let Some(name) = radio.active_name() {
            let art = div()
                .size_full()
                .rounded(px(5.0))
                .bg(Rgba { a: 0.16, ..p.accent })
                .flex()
                .items_center()
                .justify_center()
                .child(icon_svg("radio", 15.0, p.accent))
                .into_any_element();
            let badge = div()
                .px(px(7.0))
                .py(px(2.0))
                .rounded(px(999.0))
                .bg(p.badge_bg)
                .text_size(px(10.0))
                .font_weight(FontWeight::BOLD)
                .text_color(p.accent)
                .child(t(loc, "radio.on_air"));
            Some(strip_shell(art, name.to_string(), radio.active_meta().unwrap_or("").to_string()).child(badge).child(btn(
                "spot-radio-stop",
                "stop-fill",
                |a, _| a.stop_live_radio(false),
            )))
        } else {
            app.current_track().map(|tr| {
                strip_shell(crate::cover::render_track_cover(tr, px(5.0)), tr.title.clone(), tr.artist.clone())
                    .child(btn("spot-prev", "prev-fill", |a, _| a.move_track(-1, false)))
                    .child(
                        div()
                            .id("spot-play")
                            .size(px(28.0))
                            .rounded(px(14.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(|el| el.bg(p.hover))
                            .child(play_pause_icon("spot-play-morph", app.is_playing(), 14.0, p.ink))
                            .on_click(act(|a, _| a.toggle_play())),
                    )
                    .child(btn("spot-next", "next-fill", |a, _| a.move_track(1, false)))
            })
        };

        div()
            .id("spotlight-root")
            .track_focus(&self.focus)
            .key_context("Spotlight")
            .on_modifiers_changed(cx.listener(|this, ev: &gpui::ModifiersChangedEvent, _, cx| {
                this.cmd_held = ev.modifiers.platform;
                cx.notify();
            }))
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, _, cx| this.app.update(cx, |a, cx| a.spotlight_key(ev, cx))))
            .size_full()
            .p(px(16.0))
            .font_family(app.engine_ui.theme_metrics.ui_font.clone())
            .flex()
            .flex_col()
            .on_mouse_down(MouseButton::Left, move |_, _, cx| handle.update(cx, |a, cx| a.close_spotlight(cx)))
            .child(
                // Reversed so the panel paints last: the strip slides down from underneath it once Spotlight is up.
                div()
                    .id("spotlight-card")
                    .flex()
                    .flex_col_reverse()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .when_some(strip, |el, s| {
                        el.child(s.with_animation(
                            "spot-strip-in",
                            Animation::new(Duration::from_millis(STRIP_DELAY_MS + STRIP_SLIDE_MS)),
                            // Stays tucked in for STRIP_DELAY_MS, then slides.
                            |el, t| {
                                let k = ease_out_quint()(((t - STRIP_HOLD) / (1.0 - STRIP_HOLD)).clamp(0.0, 1.0));
                                el.mt(px(-1.0 - 47.0 * (1.0 - k))).opacity(k)
                            },
                        ))
                    })
                    .child(panel),
            )
    }
}

#[cfg(target_os = "macos")]
mod hotkey {
    use std::ffi::c_void;
    use std::sync::OnceLock;

    #[repr(C)]
    struct EventTypeSpec {
        event_class: u32,
        event_kind: u32,
    }
    #[repr(C)]
    struct EventHotKeyId {
        signature: u32,
        id: u32,
    }
    type Handler = extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> i32;

    #[link(name = "Carbon", kind = "framework")]
    unsafe extern "C" {
        fn GetApplicationEventTarget() -> *mut c_void;
        fn InstallEventHandler(target: *mut c_void, handler: Handler, n: u32, types: *const EventTypeSpec, data: *mut c_void, out: *mut *mut c_void) -> i32;
        fn RegisterEventHotKey(code: u32, mods: u32, id: EventHotKeyId, target: *mut c_void, opts: u32, out: *mut *mut c_void) -> i32;
    }

    const K_EVENT_CLASS_KEYBOARD: u32 = u32::from_be_bytes(*b"keyb");
    const K_EVENT_HOT_KEY_PRESSED: u32 = 5;
    const K_VK_SPACE: u32 = 49;
    const OPTION_KEY: u32 = 1 << 11;

    static TX: OnceLock<async_channel::Sender<()>> = OnceLock::new();

    extern "C" fn on_hotkey(_: *mut c_void, _: *mut c_void, _: *mut c_void) -> i32 {
        if let Some(tx) = TX.get() {
            let _ = tx.try_send(());
        }
        0
    }

    /// Carbon hotkeys need no Accessibility permission. Main thread only.
    pub fn register(tx: async_channel::Sender<()>) -> bool {
        if TX.set(tx).is_err() {
            return false;
        }
        let spec = EventTypeSpec { event_class: K_EVENT_CLASS_KEYBOARD, event_kind: K_EVENT_HOT_KEY_PRESSED };
        let id = EventHotKeyId { signature: u32::from_be_bytes(*b"orbs"), id: 1 };
        let (mut handler, mut hotkey) = (std::ptr::null_mut(), std::ptr::null_mut());
        unsafe {
            let target = GetApplicationEventTarget();
            InstallEventHandler(target, on_hotkey, 1, &spec, std::ptr::null_mut(), &mut handler) == 0
                && RegisterEventHotKey(K_VK_SPACE, OPTION_KEY, id, target, 0, &mut hotkey) == 0
        }
    }
}

#[cfg(not(target_os = "macos"))]
mod hotkey {
    pub fn register(_: async_channel::Sender<()>) -> bool {
        false
    }
}
