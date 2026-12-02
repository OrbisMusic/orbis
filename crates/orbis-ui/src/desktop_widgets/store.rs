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

/// Where each widget shows right now. Widgets of displays that are not connected go to `main`,
/// re-packed into free cells; the saved layout keeps them keyed to their own display.
pub fn placement(file: &WidgetsFile, live: &[String], main: &str, cols: u16, rows: u16) -> Vec<(String, WidgetSpec)> {
    // Keep a widget fully inside the main grid (resolution change, or no free cell left).
    let clamp = |s: &mut WidgetSpec| {
        let (cw, ch) = s.size.cells();
        s.col = s.col.min(cols.saturating_sub(cw as u16));
        s.row = s.row.min(rows.saturating_sub(ch as u16));
    };
    let mut out: Vec<(String, WidgetSpec)> = Vec::new();
    for (disp, specs) in &file.displays {
        if live.iter().any(|d| d == disp) {
            out.extend(specs.iter().map(|s| {
                let mut s = s.clone();
                // shortcut: only the main display's grid is known here; other live displays keep saved cells.
                if disp == main {
                    clamp(&mut s);
                }
                (disp.clone(), s)
            }));
        }
    }
    for (disp, specs) in &file.displays {
        if live.iter().any(|d| d == disp) {
            continue;
        }
        for s in specs {
            let on_main: Vec<WidgetSpec> = out.iter().filter(|(d, _)| d == main).map(|(_, s)| s.clone()).collect();
            let mut moved = s.clone();
            match first_free(&on_main, s.size, cols, rows) {
                Some((c, r)) => (moved.col, moved.row) = (c, r),
                // Full grid: overlap rather than vanish off-screen.
                None => clamp(&mut moved),
            }
            out.push((main.to_string(), moved));
        }
    }
    out
}
