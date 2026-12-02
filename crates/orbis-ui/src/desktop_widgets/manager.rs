//! Owns `widgets.json` and keeps one desktop window per placed widget.

mod window_ops;

pub use window_ops::close_deferred;

use super::grid::first_free;
use super::host::WidgetHost;
use super::model::{WidgetKind, WidgetSize, WidgetSpec, WidgetsFile};
use super::store;
use gpui::{AnyWindowHandle, App, DisplayId, WindowHandle};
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
