//! Embedded `defaults/` (the Default theme and layout, and those of the amp players) synced into the config home.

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
    "layouts/cobalt-amp.json",
    "layouts/steel-amp.json",
    "layouts/boombox-amp.json",
    "layouts/pocket-amp.json",
    "layouts/head-amp.json",
    "themes/studio-reference.json",
    "themes/classic-amp.json",
    "themes/float-amp.json",
    "themes/cobalt-amp.json",
    "themes/steel-amp.json",
    "themes/boombox-amp.json",
    "themes/pocket-amp.json",
    "themes/head-amp.json",
];

/// Shipped theme slugs in display order.
pub const SHIPPED_THEMES: [&str; 8] = ["studio-reference", "classic-amp", "float-amp", "cobalt-amp", "steel-amp", "boombox-amp", "pocket-amp", "head-amp"];

/// Raw bytes of a shipped asset, e.g. `shipped_bytes("themes/classic-amp.json")`.
#[must_use]
pub fn shipped_bytes(rel_path: &str) -> Option<&'static [u8]> {
    SHIPPED_ASSETS.iter().find(|a| a.rel_path == rel_path).map(|a| a.bytes)
}
