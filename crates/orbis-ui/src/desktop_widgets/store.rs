//! `widgets.json` persistence and per-display placement.

use super::grid::first_free;
use super::model::{FILE_VERSION, WidgetSpec, WidgetsFile};
use std::path::Path;

/// Missing file → empty layout. Unreadable or newer-version file → moved to `widgets.json.bad`, empty layout.
pub fn load(path: &Path) -> WidgetsFile {
    let Ok(text) = std::fs::read_to_string(path) else { return WidgetsFile::default() };
    match serde_json::from_str::<WidgetsFile>(&text) {
        Ok(f) if f.version <= FILE_VERSION => f,
        _ => {
            let _ = std::fs::rename(path, path.with_extension("json.bad"));
            WidgetsFile::default()
        }
    }
}

pub fn save(path: &Path, file: &WidgetsFile) -> anyhow::Result<()> {
    orbis_deck::config_home::write_atomic(path, serde_json::to_string_pretty(file)?.as_bytes())
}

/// Where each widget shows right now. Widgets of displays that are not connected go to `main`,
/// re-packed into free cells; the saved layout keeps them keyed to their own display.
pub fn placement(file: &WidgetsFile, live: &[String], main: &str, cols: u16, rows: u16) -> Vec<(String, WidgetSpec)> {
    let mut out: Vec<(String, WidgetSpec)> = Vec::new();
    for (disp, specs) in &file.displays {
        if live.iter().any(|d| d == disp) {
            out.extend(specs.iter().map(|s| (disp.clone(), s.clone())));
        }
    }
    for (disp, specs) in &file.displays {
        if live.iter().any(|d| d == disp) { continue; }
        for s in specs {
            let on_main: Vec<WidgetSpec> = out.iter().filter(|(d, _)| d == main).map(|(_, s)| s.clone()).collect();
            let mut moved = s.clone();
            if let Some((c, r)) = first_free(&on_main, s.size, cols, rows) {
                (moved.col, moved.row) = (c, r);
            }
            // shortcut: a full main grid stacks fallbacks at their saved cell; upgrade if users hit it.
            let _ = disp;
            out.push((main.to_string(), moved));
        }
    }
    out
}
