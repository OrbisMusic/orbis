//! The UI's side of the catalog's display columns, which the writer computes with each write (`OrbisDb::watch_display`):
//! what the online overlay renamed follows its new key, and the library repaints. The UI keeps no copy of the library.

use crate::region_views::Dirty;
use crate::state::OrbisApp;
use gpui::Context;
use orbis_control::db::OrbisDb;
use orbis_types::catalog_keys::Renames;

/// Each write that changed what the library shows sends its renames to the returned channel; the launch pass over every
/// row (volumes mounted or gone since the last run) starts on a background thread when `launch_pass`.
pub(crate) fn watch(db: &OrbisDb, launch_pass: bool) -> async_channel::Receiver<Renames> {
    let (tx, rx) = async_channel::unbounded();
    db.watch_display(move |moved| {
        let _ = tx.try_send(moved);
    });
    let db = db.clone();
    let pass = move || {
        if let Err(e) = db.refresh_display_all() {
            eprintln!("orbis: the display pass over the catalog failed: {e}");
        }
    };
    if launch_pass && let Err(e) = std::thread::Builder::new().name("orbis-display-pass".into()).spawn(pass) {
        eprintln!("orbis: the display pass could not start: {e}");
    }
    rx
}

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
