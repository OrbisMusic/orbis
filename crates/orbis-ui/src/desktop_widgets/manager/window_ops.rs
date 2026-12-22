use super::Placed;
use super::live_displays;
use crate::desktop_widgets::grid::{TOP_INSET, cell_rect, grid_dims};
use crate::desktop_widgets::host::WidgetHost;
use crate::desktop_widgets::model::{WidgetSize, WidgetSpec};
use crate::desktop_widgets::{store, window_ctl};
use crate::state::OrbisApp;
use gpui::{
    AnyWindowHandle, App, AppContext, Bounds, Context, DisplayId, Entity, WindowBackgroundAppearance, WindowBounds, WindowHandle, WindowKind, WindowOptions,
    point, px, size,
};
use std::path::PathBuf;

impl OrbisApp {
    pub fn request_widget_sync(&mut self) {
        self.desktop_widgets.resync = true;
    }

    /// Applies what widget actions queued: reopen moved/added/removed windows, open or close edit mode.
    pub fn flush_widget_sync(&mut self, cx: &mut Context<'_, Self>) {
        if std::mem::take(&mut self.desktop_widgets.resync) {
            self.sync_desktop_widgets(cx);
        }
        self.apply_widget_edit(cx);
    }

    /// Changes a widget's size, sliding it to the nearest free cell if it would overlap.
    pub fn resize_widget(&mut self, id: &str, size: WidgetSize) {
        let dw = &self.desktop_widgets;
        let Some(disp) = dw.file.displays.iter().find(|(_, v)| v.iter().any(|s| s.id == id)).map(|(d, _)| d.clone()) else { return };
        let others: Vec<WidgetSpec> = dw.file.displays[&disp].iter().filter(|s| s.id != id).cloned().collect();
        let Some(cur) = dw.file.displays[&disp].iter().find(|s| s.id == id).map(|s| (s.col, s.row)) else { return };
        // Grid of the widget's own screen; the main screen when that one is unplugged.
        let screen = dw.display_sizes.iter().find(|d| d.0 == disp).or(dw.display_sizes.first()).map(|d| (d.2, d.3));
        let Some(screen) = screen else { return };
        let slot = crate::desktop_widgets::grid::resize_slot(&others, size, cur, screen);
        self.desktop_widgets.update(id, |s| {
            s.size = size;
            if let Some((c, r)) = slot {
                (s.col, s.row) = (c, r);
            }
        });
        self.request_widget_sync();
    }

    fn widgets_path(&self) -> Option<PathBuf> {
        self.shell.home.as_ref().map(|h| h.paths().root.join("widgets.json"))
    }

    /// Opens, closes and repositions widget windows to match `widgets.json` and the connected displays.
    pub fn sync_desktop_widgets(&mut self, cx: &mut Context<'_, Self>) {
        if !self.desktop_widgets.is_loaded() {
            let Some(path) = self.widgets_path() else { return };
            self.desktop_widgets.load_from(path);
        }
        let displays = live_displays(cx);
        let grids = displays.iter().map(|(id, _, w, h)| {
            let (cols, rows) = grid_dims(*w, h - TOP_INSET);
            (id.clone(), cols, rows)
        });
        let live: Vec<(String, u16, u16)> = grids.collect();
        let Some(&(_, cols, rows)) = live.first() else { return };
        self.desktop_widgets.main_grid = (cols, rows);
        self.desktop_widgets.display_sizes = displays.clone();
        let placed = store::placement(&self.desktop_widgets.file, &live);

        let keep: Vec<String> = placed.iter().map(|(_, s)| s.id.clone()).collect();
        let stale: Vec<String> = self.desktop_widgets.windows.keys().filter(|id| !keep.contains(id)).cloned().collect();
        for id in stale {
            if let Some((h, _)) = self.desktop_widgets.windows.remove(&id) {
                close_deferred(h.into(), cx);
            }
        }

        let mut to_open = Vec::new();
        for (disp, spec) in &placed {
            let want = Placed { display: disp.clone(), col: spec.col, row: spec.row, size: spec.size };
            if let Some((h, have)) = self.desktop_widgets.windows.get(&spec.id) {
                if *have == want {
                    continue;
                }
                // shortcut: gpui 0.2 has no public set_bounds, so a moved/resized widget reopens; add one to vendor/gpui if the blink bothers.
                let h = *h;
                close_deferred(h.into(), cx);
                self.desktop_widgets.windows.remove(&spec.id);
            }
            let Some(&(_, display_id, _, _)) = displays.iter().find(|d| &d.0 == disp) else { continue };
            to_open.push((spec.clone(), display_id, want));
        }
        self.desktop_widgets.placed = placed;
        self.sync_menubar();
        cx.notify();
        if to_open.is_empty() {
            return;
        }
        // A new window renders synchronously and reads OrbisApp, so open outside this update.
        let app = cx.entity();
        cx.defer(move |cx| {
            let opened: Vec<_> =
                to_open.into_iter().filter_map(|(spec, disp, want)| open_widget_window(app.clone(), &spec, disp, cx).map(|h| (spec.id, h, want))).collect();
            let mut to_close: Vec<AnyWindowHandle> = Vec::new();
            app.update(cx, |app, _| {
                for (id, h, want) in opened {
                    let still_wanted = app
                        .desktop_widgets
                        .placed
                        .iter()
                        .any(|(d, s)| s.id == id && Placed { display: d.clone(), col: s.col, row: s.row, size: s.size } == want);
                    if !still_wanted {
                        to_close.push(h.into());
                    } else if let Some((prev, _)) = app.desktop_widgets.windows.insert(id, (h, want)) {
                        to_close.push(prev.into());
                    }
                }
            });
            for h in to_close {
                close_deferred(h, cx);
            }
        });
    }
}

/// Closes a window after the current event finishes. gpui takes a window out of the app while
/// it handles its own input, so closing it from inside that handler would silently fail.
pub fn close_deferred(h: AnyWindowHandle, cx: &mut App) {
    cx.defer(move |cx| {
        let _ = h.update(cx, |_, w, _| w.remove_window());
    });
}

fn open_widget_window(app: Entity<OrbisApp>, spec: &WidgetSpec, display: DisplayId, cx: &mut App) -> Option<WindowHandle<WidgetHost>> {
    let (x, y, w, h) = cell_rect(spec.col, spec.row, spec.size);
    let opts = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(point(px(x), px(y + TOP_INSET)), size(px(w), px(h))))),
        titlebar: None,
        focus: false,
        show: true,
        kind: WindowKind::Normal,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        display_id: Some(display),
        window_background: WindowBackgroundAppearance::Transparent,
        ..Default::default()
    };
    let id = spec.id.clone();
    let handle = cx.open_window(opts, move |_, cx| cx.new(|cx| WidgetHost::new(app, id, cx))).ok()?;
    let _ = handle.update(cx, |_, window, _| window_ctl::pin_to_desktop(window, 0));
    Some(handle)
}
