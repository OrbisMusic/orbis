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
    Ok(orbis_deck::config_home::write_atomic(path, serde_json::to_string_pretty(file)?.as_bytes())?)
}

/// Where each widget shows right now. `live` holds the connected displays with their columns and rows, the main one
/// first. Widgets of displays that are not connected go to the main one, re-packed into free cells; the saved layout
/// keeps them keyed to their own display.
pub fn placement(file: &WidgetsFile, live: &[(String, u16, u16)]) -> Vec<(String, WidgetSpec)> {
    let Some(&(ref main, cols, rows)) = live.first() else { return Vec::new() };
    // Keep a widget fully inside the grid (resolution change, or no free cell left).
    let clamp = |s: &mut WidgetSpec, cols: u16, rows: u16| {
        let (cw, ch) = s.size.cells();
        s.col = s.col.min(cols.saturating_sub(cw as u16));
        s.row = s.row.min(rows.saturating_sub(ch as u16));
    };
    let mut out: Vec<(String, WidgetSpec)> = Vec::new();
    for (disp, specs) in &file.displays {
        if let Some(&(_, cols, rows)) = live.iter().find(|d| d.0 == *disp) {
            out.extend(specs.iter().map(|s| {
                let mut s = s.clone();
                clamp(&mut s, cols, rows);
                (disp.clone(), s)
            }));
        }
    }
    for (disp, specs) in &file.displays {
        if live.iter().any(|d| d.0 == *disp) {
            continue;
        }
        for s in specs {
            let on_main: Vec<WidgetSpec> = out.iter().filter(|(d, _)| d == main).map(|(_, s)| s.clone()).collect();
            let mut moved = s.clone();
            match first_free(&on_main, s.size, cols, rows) {
                Some((c, r)) => (moved.col, moved.row) = (c, r),
                // Full grid: overlap rather than vanish off-screen.
                None => clamp(&mut moved, cols, rows),
            }
            out.push((main.to_string(), moved));
        }
    }
    out
}
