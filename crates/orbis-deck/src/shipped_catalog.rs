//! Embedded `defaults/` (4 themes + layouts, 5 reference mods) synced into the config home.

use crate::shipped_sync::ShippedAsset;

macro_rules! shipped {
    ($($path:literal),* $(,)?) => {
        &[$(ShippedAsset {
            rel_path: $path,
            bytes: include_bytes!(concat!("../../../defaults/", $path)),
        }),*]
    };
}

/// Every file under `defaults/`, keyed by its path relative to `~/.config/orbis-music/`.
pub static SHIPPED_ASSETS: &[ShippedAsset] = shipped![
    "layouts/studio-reference.json",
    "layouts/analog-vu-rack.json",
    "layouts/minimal-glass.json",
    "layouts/retro-98.json",
    "themes/studio-reference.json",
    "themes/analog-vu-rack.json",
    "themes/minimal-glass.json",
    "themes/retro-98.json",
    "mods/status-bar/mod.json",
    "mods/status-bar/main.js",
    "mods/lyrics-panel/mod.json",
    "mods/lyrics-panel/main.js",
    "mods/mini-visualizer/mod.json",
    "mods/mini-visualizer/main.js",
    "mods/retro-98/mod.json",
    "mods/retro-98/main.js",
    "mods/custom-toast/mod.json",
    "mods/custom-toast/main.js",
];

/// Shipped theme slugs in display order.
pub const SHIPPED_THEMES: [&str; 4] = [
    "studio-reference",
    "analog-vu-rack",
    "minimal-glass",
    "retro-98",
];

/// Raw bytes of a shipped asset, e.g. `shipped_bytes("themes/retro-98.json")`.
#[must_use]
pub fn shipped_bytes(rel_path: &str) -> Option<&'static [u8]> {
    SHIPPED_ASSETS
        .iter()
        .find(|a| a.rel_path == rel_path)
        .map(|a| a.bytes)
}
