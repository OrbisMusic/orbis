//! Embedded `defaults/` (the Default, Classic Amp, Float Amp and Mini Player themes and layouts) synced into the config home.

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
    "layouts/float-amp.json",
    "layouts/mini-player.json",
    "themes/studio-reference.json",
    "themes/classic-amp.json",
    "themes/float-amp.json",
    "themes/mini-player.json",
];

/// Shipped theme slugs in display order.
pub const SHIPPED_THEMES: [&str; 4] = ["studio-reference", "classic-amp", "float-amp", "mini-player"];

/// Raw bytes of a shipped asset, e.g. `shipped_bytes("themes/classic-amp.json")`.
#[must_use]
pub fn shipped_bytes(rel_path: &str) -> Option<&'static [u8]> {
    SHIPPED_ASSETS.iter().find(|a| a.rel_path == rel_path).map(|a| a.bytes)
}
