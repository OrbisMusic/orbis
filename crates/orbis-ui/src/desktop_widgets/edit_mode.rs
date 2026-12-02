//! Edit Widgets mode: a dot-grid overlay per display (under the widgets), a gallery drawer,
//! drag-and-snap for new and existing widgets, Done / Esc to leave.

use super::gallery::{Category, category, default_size, kind_label_key};
use super::grid::{CELL, GAP, MARGIN, TOP_INSET, cell_rect, grid_dims, nearest_free, overlaps, size_px, snap};
use super::manager::live_displays;
use super::model::{WidgetKind, WidgetSize, WidgetSkin, WidgetSpec};
use super::window_ctl;
use crate::assets::icon_svg;
use crate::i18n::t;
use crate::state::OrbisApp;
use gpui::{
    Animation, AnimationExt, App, AppContext, Bounds, Context, DisplayId, Entity, FocusHandle, FontWeight, InteractiveElement, IntoElement, KeyDownEvent,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, Render, Rgba, SharedString, StatefulInteractiveElement, Styled, Window,
    WindowBackgroundAppearance, WindowBounds, WindowHandle, WindowKind, WindowOptions, canvas, div, ease_out_quint, fill, point, px, rgb, rgba, size,
};
use std::time::Duration;

/// Where a widget would land when dropped with its top-left at grid-local `(x, y)`.
/// Taken cells push it to the nearest free one; `None` when the grid has no room.
pub fn drop_cell(x: f32, y: f32, size: WidgetSize, screen: (f32, f32), others: &[WidgetSpec], grid: (u16, u16)) -> Option<(u16, u16)> {
    let (c, r) = snap(x, y, size, screen.0, screen.1);
    let probe = WidgetSpec { id: String::new(), kind: WidgetKind::Vu, size, col: c, row: r, skin: None, opts: Default::default() };
    if others.iter().any(|o| overlaps(o, &probe)) { nearest_free(others, size, c, r, grid.0, grid.1) } else { Some((c, r)) }
}

/// The overlay sits under the Dock; keep the drawer above a default-size Dock.
// shortcut: fixed Dock clearance, read NSScreen.visibleFrame if users with large/side Docks report overlap.
const DRAWER_BOTTOM: f32 = 96.0;

/// A press that moved less than a few points is a click, not a drag.
pub fn is_click(start: (f32, f32), pos: (f32, f32)) -> bool {
    (pos.0 - start.0).hypot(pos.1 - start.1) < 4.0
}

#[derive(Debug, Clone, PartialEq)]
pub enum DragSource {
    New(WidgetKind),
    Existing(String),
}

/// A drag in progress, in display-local points (top-left origin of the display).
#[derive(Debug, Clone)]
pub struct DragState {
    pub source: DragSource,
    pub display: String,
    pub size: WidgetSize,
    /// Pointer offset from the dragged card's top-left.
    pub grab: (f32, f32),
    pub pos: (f32, f32),
    /// Where the press started (display-local), to tell clicks from drags.
    pub start: (f32, f32),
}

pub struct EditState {
    overlays: Vec<WindowHandle<EditOverlay>>,
    pub drag: Option<DragState>,
    pub category: Category,
    main_was_visible: bool,
}

impl OrbisApp {
    pub fn enter_widget_edit(&mut self) {
        if self.desktop_widgets.edit.is_some() {
            return;
        }
        self.desktop_widgets.edit = Some(EditState { overlays: Vec::new(), drag: None, category: Category::All, main_was_visible: true });
        self.desktop_widgets.edit_requested = true;
    }

    pub fn exit_widget_edit(&mut self) {
        self.desktop_widgets.edit_requested = false;
        self.desktop_widgets.exit_requested = self.desktop_widgets.edit.is_some();
    }

    /// Opens/closes overlay windows after `enter_widget_edit` / `exit_widget_edit`; needs a window-capable context.
    pub fn apply_widget_edit(&mut self, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.desktop_widgets.exit_requested) {
            if let Some(edit) = self.desktop_widgets.edit.take() {
                for h in edit.overlays {
                    super::manager::close_deferred(h.into(), cx);
                }
                if edit.main_was_visible
                    && let Some(main) = self.desktop_widgets.main_window
                {
                    super::lifecycle::show_main(main, cx);
                }
            }
            cx.notify();
            return;
        }
        if !std::mem::take(&mut self.desktop_widgets.edit_requested) {
            return;
        }
        let main = self.desktop_widgets.main_window;
        let app = cx.entity();
        cx.defer(move |cx| {
            // Clear the desktop: the main window would otherwise sit over the overlay.
            let was_visible = main
                .and_then(|m| {
                    m.update(cx, |_, w, _| {
                        let v = window_ctl::is_visible(w);
                        window_ctl::order_out(w);
                        v
                    })
                    .ok()
                })
                .unwrap_or(false);
            let overlays: Vec<_> = live_displays(cx).into_iter().filter_map(|(uuid, id, w, h)| open_overlay(app.clone(), uuid, id, w, h, cx)).collect();
            app.update(cx, |app, cx| {
                if let Some(e) = app.desktop_widgets.edit.as_mut() {
                    e.overlays = overlays;
                    e.main_was_visible = was_visible;
                }
                cx.notify();
            });
        });
    }

    pub fn begin_widget_drag(&mut self, source: DragSource, display: String, size: WidgetSize, grab: (f32, f32), pos: (f32, f32)) {
        if let Some(e) = self.desktop_widgets.edit.as_mut() {
            e.drag = Some(DragState { source, display, size, grab, pos, start: pos });
        }
    }

    pub fn move_widget_drag(&mut self, pos: (f32, f32)) {
        if let Some(d) = self.desktop_widgets.edit.as_mut().and_then(|e| e.drag.as_mut()) {
            d.pos = pos;
        }
    }

    /// Where the current drag would land, as `(display, col, row)`.
    pub fn drag_target(&self) -> Option<(String, u16, u16)> {
        let d = self.desktop_widgets.edit.as_ref()?.drag.as_ref()?;
        let (_, _, w, h) = live_displays_cached(self, &d.display)?;
        let others: Vec<WidgetSpec> = self
            .desktop_widgets
            .placed()
            .iter()
            .filter(|(disp, s)| disp == &d.display && DragSource::Existing(s.id.clone()) != d.source)
            .map(|(_, s)| s.clone())
            .collect();
        let (x, y) = (d.pos.0 - d.grab.0, d.pos.1 - d.grab.1 - TOP_INSET);
        let (c, r) = drop_cell(x, y, d.size, (w, h - TOP_INSET), &others, grid_dims(w, h - TOP_INSET))?;
        Some((d.display.clone(), c, r))
    }

    pub fn finish_widget_drag(&mut self) {
        let target = self.drag_target();
        let Some(d) = self.desktop_widgets.edit.as_mut().and_then(|e| e.drag.take()) else { return };
        let Some((disp, c, r)) = target else { return };
        match d.source {
            DragSource::Existing(id) => self.desktop_widgets.move_to(&id, &disp, c, r),
            DragSource::New(kind) => {
                self.desktop_widgets.add(kind, d.size, &disp, Some((c, r)), (0, 0));
            }
        }
        self.request_widget_sync();
    }

    /// Gallery click without a drag: drop the widget into the first free cell of the main display.
    pub fn add_widget_quick(&mut self, kind: WidgetKind) {
        let Some(main) = self.desktop_widgets.display_sizes.first().map(|d| d.0.clone()) else { return };
        let grid = self.desktop_widgets.main_grid;
        self.desktop_widgets.add(kind, default_size(kind), &main, None, grid);
        self.request_widget_sync();
    }
}

fn live_displays_cached(app: &OrbisApp, uuid: &str) -> Option<(String, DisplayId, f32, f32)> {
    app.desktop_widgets.display_sizes.iter().find(|d| d.0 == uuid).cloned()
}

fn open_overlay(app: Entity<OrbisApp>, display: String, id: DisplayId, w: f32, h: f32, cx: &mut App) -> Option<WindowHandle<EditOverlay>> {
    let opts = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(point(px(0.0), px(0.0)), size(px(w), px(h))))),
        titlebar: None,
        focus: true,
        show: true,
        kind: WindowKind::Normal,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        display_id: Some(id),
        window_background: WindowBackgroundAppearance::Transparent,
        ..Default::default()
    };
    let handle = cx.open_window(opts, move |window, cx| cx.new(|cx| EditOverlay::new(app, display, window, cx))).ok()?;
    let _ = handle.update(cx, |_, window, _| window_ctl::pin_to_desktop(window, -1));
    cx.activate(true);
    Some(handle)
}

pub struct EditOverlay {
    app: Entity<OrbisApp>,
    display: String,
    focus: FocusHandle,
}

impl EditOverlay {
    fn new(app: Entity<OrbisApp>, display: String, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(&app, |_, _, cx| cx.notify()).detach();
        let focus = cx.focus_handle();
        window.focus(&focus);
        Self { app, display, focus }
    }
}

fn done(app: &Entity<OrbisApp>, cx: &mut App) {
    app.update(cx, |a, cx| {
        a.exit_widget_edit();
        a.apply_widget_edit(cx);
    });
}

fn dot_grid(w: f32, h: f32, dot: Rgba) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |b, _, window, _| {
            let (cols, rows) = grid_dims(w, h - TOP_INSET);
            let (ox, oy) = (f32::from(b.origin.x), f32::from(b.origin.y));
            for c in 0..=cols {
                for r in 0..=rows {
                    let x = ox + MARGIN + c as f32 * (CELL + GAP) - GAP * 0.5;
                    let y = oy + TOP_INSET + MARGIN + r as f32 * (CELL + GAP) - GAP * 0.5;
                    window.paint_quad(fill(Bounds { origin: point(px(x - 1.5), px(y - 1.5)), size: size(px(3.0), px(3.0)) }, dot).corner_radii(px(1.5)));
                }
            }
        },
    )
    .size_full()
}

impl Render for EditOverlay {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (handle, display) = (self.app.clone(), self.display.clone());
        let app = self.app.read(cx);
        let Some(edit) = app.desktop_widgets.edit.as_ref() else { return div().into_any_element() };
        let loc = app.session.locale;
        let vp = window.viewport_size();
        let (w, h) = (f32::from(vp.width), f32::from(vp.height));
        let light = app.session.color_mode.is_light();
        let ink = if light { rgb(0x16161a) } else { rgb(0xffffff) };
        let panel = if light { rgba(0xf4f4f7e6) } else { rgba(0x1c1c22e6) };
        let set_skin = app.desktop_widgets.file.skin;

        // Drag preview: dashed target + floating card under the pointer.
        let drag = edit.drag.as_ref().filter(|d| d.display == display).cloned();
        let target = drag.as_ref().and_then(|_| app.drag_target());
        let preview = drag.map(|d| {
            let (cw, ch) = size_px(d.size);
            let ghost = div()
                .absolute()
                .left(px(d.pos.0 - d.grab.0))
                .top(px(d.pos.1 - d.grab.1))
                .w(px(cw))
                .h(px(ch))
                .rounded(px(22.0))
                .bg(rgba(0xffffff2e))
                .border_1()
                .border_color(rgba(0xffffff80))
                .shadow(vec![gpui::BoxShadow {
                    color: gpui::hsla(0.0, 0.0, 0.0, 0.45),
                    offset: point(px(0.0), px(18.0)),
                    blur_radius: px(40.0),
                    spread_radius: px(0.0),
                }])
                .flex()
                .items_center()
                .justify_center()
                .text_color(ink)
                .font_weight(FontWeight::SEMIBOLD)
                .child(match &d.source {
                    DragSource::New(k) => t(loc, kind_label_key(*k)).to_string(),
                    DragSource::Existing(id) => app.desktop_widgets.spec(id).map(|s| t(loc, kind_label_key(s.kind)).to_string()).unwrap_or_default(),
                });
            let slot = target.as_ref().map(|(_, c, r)| {
                let (x, y, tw, th) = cell_rect(*c, *r, d.size);
                div()
                    .absolute()
                    .left(px(x))
                    .top(px(y + TOP_INSET))
                    .w(px(tw))
                    .h(px(th))
                    .rounded(px(22.0))
                    .border_2()
                    .border_dashed()
                    .border_color(rgb(0x7ef0ff))
                    .bg(rgba(0x7ef0ff14))
            });
            div().absolute().inset_0().children(slot).child(ghost)
        });

        let cat = edit.category;
        let pill = |id: &'static str, label: &str, on: bool| {
            div()
                .id(id)
                .px(px(12.0))
                .py(px(5.0))
                .rounded(px(99.0))
                .cursor_pointer()
                .text_size(px(12.0))
                .font_weight(FontWeight::MEDIUM)
                .bg(if on { ink } else { Rgba { a: 0.10, ..ink } })
                .text_color(if on { if light { rgb(0xffffff) } else { rgb(0x111114) } } else { ink })
                .child(label.to_string())
        };
        let cats = [
            (Category::All, "cat-all", "widgets.cat_all"),
            (Category::Playback, "cat-play", "widgets.cat_playback"),
            (Category::Meters, "cat-meter", "widgets.cat_meters"),
            (Category::Library, "cat-lib", "widgets.cat_library"),
        ]
        .into_iter()
        .map(|(c, id, key)| {
            let h2 = handle.clone();
            pill(id, t(loc, key), c == cat).on_click(move |_, _, cx| {
                h2.update(cx, |a, cx| {
                    if let Some(e) = a.desktop_widgets.edit.as_mut() {
                        e.category = c;
                    }
                    cx.notify();
                })
            })
        });
        let skins = [
            (None, "sk-auto", "widgets.skin_auto"),
            (Some(WidgetSkin::Glass), "sk-glass", "widgets.skin_glass"),
            (Some(WidgetSkin::Analog), "sk-analog", "widgets.skin_analog"),
            (Some(WidgetSkin::Neon), "sk-neon", "widgets.skin_neon"),
        ]
        .into_iter()
        .map(|(s, id, key)| {
            let h2 = handle.clone();
            pill(id, t(loc, key), s == set_skin).on_click(move |_, _, cx| {
                h2.update(cx, |a, cx| {
                    a.desktop_widgets.file.skin = s;
                    a.desktop_widgets.save();
                    cx.notify();
                })
            })
        });
        let tiles = WidgetKind::ALL.into_iter().filter(|k| cat == Category::All || category(*k) == cat).map(|k| {
            let (h2, d2) = (handle.clone(), display.clone());
            div()
                .id(SharedString::from(format!("tile-{}", k.slug())))
                .w(px(112.0))
                .h(px(84.0))
                .flex_shrink_0()
                .rounded(px(16.0))
                .cursor_grab()
                .bg(Rgba { a: 0.08, ..ink })
                .border_1()
                .border_color(Rgba { a: 0.16, ..ink })
                .hover(|s| s.bg(Rgba { a: 0.14, ..ink }))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(6.0))
                .child(icon_svg(tile_icon(k), 22.0, ink))
                .child(div().text_size(px(11.0)).text_color(ink).child(t(loc, kind_label_key(k))))
                .on_mouse_down(MouseButton::Left, move |ev: &MouseDownEvent, _, cx| {
                    let (x, y) = (f32::from(ev.position.x), f32::from(ev.position.y));
                    let size = default_size(k);
                    let (cw, ch) = size_px(size);
                    h2.update(cx, |a, cx| {
                        a.begin_widget_drag(DragSource::New(k), d2.clone(), size, (cw * 0.5, ch * 0.5), (x, y));
                        cx.notify();
                    });
                })
        });
        let drawer = div()
            .absolute()
            .left(px(w * 0.5 - 505.0))
            .w(px(1010.0))
            .bottom(px(DRAWER_BOTTOM))
            .rounded(px(26.0))
            .bg(panel)
            .border_1()
            .border_color(Rgba { a: 0.14, ..ink })
            .p(px(16.0))
            .shadow(vec![gpui::BoxShadow {
                color: gpui::hsla(0.0, 0.0, 0.0, 0.35),
                offset: point(px(0.0), px(20.0)),
                blur_radius: px(50.0),
                spread_radius: px(0.0),
            }])
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(
                div().flex().items_center().justify_between().child(div().flex().gap(px(6.0)).children(cats)).child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(div().text_size(px(11.0)).text_color(Rgba { a: 0.6, ..ink }).mr(px(4.0)).child(t(loc, "widgets.set_skin")))
                        .children(skins),
                ),
            )
            .child(div().flex().gap(px(10.0)).children(tiles))
            .with_animation("drawer-in", Animation::new(Duration::from_millis(280)).with_easing(ease_out_quint()), |el, t| {
                el.mb(px(-140.0 * (1.0 - t))).opacity(t)
            });

        let (h_move, h_up, h_done, h_key) = (handle.clone(), handle.clone(), handle.clone(), handle.clone());
        div()
            .id("edit-overlay")
            .track_focus(&self.focus)
            .size_full()
            .relative()
            .bg(rgba(0x00000026))
            .on_key_down(move |ev: &KeyDownEvent, _, cx| {
                if ev.keystroke.key == "escape" {
                    done(&h_key, cx);
                }
            })
            .on_mouse_move(move |ev: &MouseMoveEvent, _, cx| {
                if ev.pressed_button == Some(MouseButton::Left) {
                    let p = (f32::from(ev.position.x), f32::from(ev.position.y));
                    h_move.update(cx, |a, cx| {
                        a.move_widget_drag(p);
                        cx.notify();
                    });
                }
            })
            .on_mouse_up(MouseButton::Left, move |_: &MouseUpEvent, _, cx| finish_drag_or_quick_add(&h_up, cx))
            .child(dot_grid(w, h, Rgba { a: 0.35, ..ink }))
            .children(preview)
            .child(drawer)
            .child(
                div()
                    .id("edit-done")
                    .absolute()
                    .top(px(TOP_INSET + 14.0))
                    .right(px(24.0))
                    .px(px(18.0))
                    .py(px(7.0))
                    .rounded(px(99.0))
                    .bg(ink)
                    .text_color(if light { rgb(0xffffff) } else { rgb(0x111114) })
                    .text_size(px(13.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .cursor_pointer()
                    .child(t(loc, "widgets.done"))
                    .on_click(move |_, _, cx| done(&h_done, cx)),
            )
            .into_any_element()
    }
}

/// Mouse-up in the overlay: drop a dragged card, or treat a tile press without movement as "add".
fn finish_drag_or_quick_add(app: &Entity<OrbisApp>, cx: &mut App) {
    app.update(cx, |a, cx| {
        let quick = a.desktop_widgets.edit.as_ref().and_then(|e| e.drag.as_ref()).and_then(|d| match &d.source {
            DragSource::New(k) => is_click(d.start, d.pos).then_some(*k),
            _ => None,
        });
        if let Some(k) = quick {
            if let Some(e) = a.desktop_widgets.edit.as_mut() {
                e.drag = None;
            }
            a.add_widget_quick(k);
        } else {
            a.finish_widget_drag();
        }
        a.flush_widget_sync(cx);
        cx.notify();
    });
}

fn tile_icon(k: WidgetKind) -> &'static str {
    match k {
        WidgetKind::NowPlaying => "disc-3",
        WidgetKind::Vu => "audio-lines",
        WidgetKind::Spectrum => "sliders",
        WidgetKind::UpNext => "list-music",
        WidgetKind::Lyrics => "mic-vocal",
        WidgetKind::Fidelity => "headphones",
        WidgetKind::OrbitRadio => "orbit",
        WidgetKind::AlbumWall => "layers",
    }
}
