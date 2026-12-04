//! Edit Widgets mode: a dot-grid overlay per display (under the widgets), a gallery drawer,
//! drag-and-snap for new and existing widgets, Done / Esc to leave.

mod drawer;
mod overlay;

use super::gallery::{Category, default_size};
use super::grid::{TOP_INSET, grid_dims, nearest_free, overlaps, snap};
use super::manager::live_displays;
use super::model::{WidgetKind, WidgetSize, WidgetSpec};
use super::window_ctl;
use crate::state::OrbisApp;
use gpui::{
    App, AppContext, Bounds, Context, DisplayId, Entity, WindowBackgroundAppearance, WindowBounds, WindowHandle, WindowKind, WindowOptions, point, px, size,
};
use overlay::EditOverlay;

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
    pub fn apply_widget_edit(&mut self, cx: &mut Context<'_, Self>) {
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
            let mut stale = Vec::new();
            let mut restore_main = false;
            app.update(cx, |app, cx| {
                if let Some(e) = app.desktop_widgets.edit.as_mut()
                    && e.overlays.is_empty()
                {
                    e.overlays = overlays;
                    e.main_was_visible = was_visible;
                } else {
                    stale = overlays;
                    restore_main = was_visible;
                }
                cx.notify();
            });
            for h in stale {
                super::manager::close_deferred(h.into(), cx);
            }
            if restore_main && let Some(m) = main {
                super::lifecycle::show_main(m, cx);
            }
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
