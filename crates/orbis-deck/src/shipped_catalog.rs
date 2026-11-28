//! Embedded `defaults/` (Default + Classic Amp themes, layouts, and the classic-amp mod) synced into the config home.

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
    "layouts/classic-amp.json",
    "themes/studio-reference.json",
    "themes/classic-amp.json",
    "mods/classic-amp/mod.json",
    "mods/classic-amp/main.js",
];

/// Shipped theme slugs in display order.
pub const SHIPPED_THEMES: [&str; 2] = ["studio-reference", "classic-amp"];

/// Raw bytes of a shipped asset, e.g. `shipped_bytes("themes/classic-amp.json")`.
#[must_use]
pub fn shipped_bytes(rel_path: &str) -> Option<&'static [u8]> {
    SHIPPED_ASSETS
        .iter()
        .find(|a| a.rel_path == rel_path)
        .map(|a| a.bytes)
}
