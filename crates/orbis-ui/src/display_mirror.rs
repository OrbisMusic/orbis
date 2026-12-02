//! The UI's side of the catalog's display columns, which the writer computes with each write (`OrbisDb::watch_display`):
//! what the online overlay renamed follows its new key, and the library repaints. The UI keeps no copy of the library.

use crate::region_views::Dirty;
use crate::state::OrbisApp;
use gpui::Context;
use orbis_types::catalog_keys::Renames;

impl OrbisApp {
    /// A write changed what the library shows: what the overlay renamed follows its new key, and every listing and row
    /// reads the catalog again.
    pub(crate) fn display_mirrored(&mut self, moved: &Renames, cx: &mut Context<'_, Self>) {
        self.carry_renamed(moved);
        self.tracks_rev = self.tracks_rev.wrapping_add(1);
        self.pages.invalidate();
        self.invalidate_each([Dirty::Library, Dirty::Track], cx);
        self.notify_other_windows(cx);
    }
}
