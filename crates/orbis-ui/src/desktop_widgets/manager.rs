//! Owns `widgets.json` and keeps one desktop window per placed widget.

use super::grid::{TOP_INSET, cell_rect, first_free, grid_dims};
use super::host::WidgetHost;
use super::model::{WidgetKind, WidgetSize, WidgetSpec, WidgetsFile};
use super::store;
use super::window_ctl;
use crate::state::OrbisApp;
use gpui::{
    AnyWindowHandle, App, AppContext, Bounds, Context, DisplayId, Entity, WindowBackgroundAppearance, WindowBounds, WindowHandle, WindowKind, WindowOptions,
    point, px, size,
};
use std::collections::HashMap;
use std::path::PathBuf;

/// What a live widget window was opened for; a change means reopen it.
#[derive(Debug, Clone, PartialEq)]
struct Placed {
    display: String,
    col: u16,
    row: u16,
    size: WidgetSize,
}

#[derive(Default)]
pub struct DesktopWidgets {
    pub file: WidgetsFile,
    path: Option<PathBuf>,
    loaded: bool,
    windows: HashMap<String, (WindowHandle<WidgetHost>, Placed)>,
    /// Current placement (display uuid, spec) including temporary fallbacks.
    placed: Vec<(String, WidgetSpec)>,
    pub main_window: Option<AnyWindowHandle>,
    pub edit: Option<super::edit_mode::EditState>,
    /// Set by in-widget actions; the click handler re-syncs windows afterwards.
    pub resync: bool,
    /// Grid of the main display, refreshed on every sync.
    pub main_grid: (u16, u16),
    /// Live displays from the last sync (uuid, id, w, h); main first.
    pub display_sizes: Vec<(String, DisplayId, f32, f32)>,
    pub edit_requested: bool,
    pub exit_requested: bool,
    next_id: u64,
}

/// Live displays as `(uuid, gpui id, width, height)`; the first is the main display.
pub fn live_displays(cx: &App) -> Vec<(String, DisplayId, f32, f32)> {
    let primary = cx.primary_display().map(|d| d.id());
    let mut out: Vec<_> = cx
        .displays()
        .into_iter()
        .filter_map(|d| {
            let b = d.bounds();
            Some((d.uuid().ok()?.to_string(), d.id(), f32::from(b.size.width), f32::from(b.size.height)))
        })
        .collect();
    out.sort_by_key(|(_, id, _, _)| Some(*id) != primary);
    out
}

impl DesktopWidgets {
    pub fn load_from(&mut self, path: PathBuf) {
        self.file = store::load(&path);
        self.path = Some(path);
        self.loaded = true;
    }

    pub fn is_loaded(&self) -> bool {
        self.loaded
    }
    pub fn count(&self) -> usize {
        self.file.widget_count()
    }

    pub fn spec(&self, id: &str) -> Option<&WidgetSpec> {
        self.placed.iter().map(|(_, s)| s).find(|s| s.id == id)
    }

    pub fn placed(&self) -> &[(String, WidgetSpec)] {
        &self.placed
    }

    pub fn save(&self) {
        if let Some(p) = &self.path
            && let Err(e) = store::save(p, &self.file)
        {
            eprintln!("[widgets] save failed: {e:#}");
        }
    }

    fn fresh_id(&mut self) -> String {
        self.next_id += 1;
        let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
        format!("w{ms:x}{}", self.next_id)
    }

    /// Adds `kind` in the first free cell of `display` (or `(col,row)` when given). Returns its id.
    pub fn add(&mut self, kind: WidgetKind, size: WidgetSize, display: &str, at: Option<(u16, u16)>, grid: (u16, u16)) -> Option<String> {
        let empty = Vec::new();
        let list = self.file.displays.get(display).unwrap_or(&empty);
        let (col, row) = match at {
            Some(p) => p,
            None => first_free(list, size, grid.0, grid.1)?,
        };
        let id = self.fresh_id();
        self.file.displays.entry(display.to_string()).or_default().push(WidgetSpec {
            id: id.clone(),
            kind,
            size,
            col,
            row,
            skin: None,
            opts: Default::default(),
        });
        self.save();
        Some(id)
    }

    pub fn remove(&mut self, id: &str) {
        for list in self.file.displays.values_mut() {
            list.retain(|s| s.id != id);
        }
        self.file.displays.retain(|_, v| !v.is_empty());
        self.save();
    }

    /// Edits a saved widget in place; a widget shown as a temporary fallback is edited in its home display.
    pub fn update(&mut self, id: &str, f: impl FnOnce(&mut WidgetSpec)) {
        if let Some(s) = self.file.find_mut(id) {
            f(s);
            self.save();
        }
    }

    /// Moves a widget to `display` at `(col,row)` (drag in edit mode).
    pub fn move_to(&mut self, id: &str, display: &str, col: u16, row: u16) {
        let mut taken = None;
        for list in self.file.displays.values_mut() {
            if let Some(i) = list.iter().position(|s| s.id == id) {
                taken = Some(list.remove(i));
            }
        }
        if let Some(mut s) = taken {
            (s.col, s.row) = (col, row);
            self.file.displays.entry(display.to_string()).or_default().push(s);
            self.file.displays.retain(|_, v| !v.is_empty());
            self.save();
        }
    }

    /// `true` when screens were plugged/unplugged since the last sync.
    // shortcut: polled on the app tick (event-driven when idle); observe NSApplicationDidChangeScreenParametersNotification if hot-plug while idle matters.
    pub fn displays_changed(&self, cx: &App) -> bool {
        self.loaded && self.count() > 0 && {
            let now: Vec<String> = live_displays(cx).into_iter().map(|d| d.0).collect();
            let had: Vec<&String> = self.display_sizes.iter().map(|d| &d.0).collect();
            now.len() != had.len() || now.iter().zip(had).any(|(a, b)| a != b)
        }
    }
}

impl OrbisApp {
    pub fn request_widget_sync(&mut self) {
        self.desktop_widgets.resync = true;
    }

    /// Applies what widget actions queued: reopen moved/added/removed windows, open or close edit mode.
    pub fn flush_widget_sync(&mut self, cx: &mut Context<Self>) {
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
        let slot = super::grid::resize_slot(&others, size, cur, screen);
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
    pub fn sync_desktop_widgets(&mut self, cx: &mut Context<Self>) {
        if !self.desktop_widgets.is_loaded() {
            let Some(path) = self.widgets_path() else { return };
            self.desktop_widgets.load_from(path);
        }
        let displays = live_displays(cx);
        let Some((main, _, mw, mh)) = displays.first().cloned() else { return };
        let live: Vec<String> = displays.iter().map(|d| d.0.clone()).collect();
        let (cols, rows) = grid_dims(mw, mh - TOP_INSET);
        self.desktop_widgets.main_grid = (cols, rows);
        self.desktop_widgets.display_sizes = displays.clone();
        let placed = store::placement(&self.desktop_widgets.file, &live, &main, cols, rows);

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
                // shortcut: gpui 0.2 has no public set_bounds, so a moved/resized widget reopens; fine for edit-time moves.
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
            app.update(cx, |app, _| {
                for (id, h, want) in opened {
                    app.desktop_widgets.windows.insert(id, (h, want));
                }
            });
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
