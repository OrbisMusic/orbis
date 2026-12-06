//! What pages read of the whole library besides its rows: the facet counts (size, formats, genres), and the user
//! state (likes, ratings, play counts) the track listings filter and sort on.

use super::LibraryPages;
use crate::region_views::Dirty;
use crate::state::OrbisApp;
use gpui::Context;
use orbis_types::{LibraryFacets, QueryRequest};

/// The last facets read, kept through a catalog change so nothing flashes; `epoch` moves with every change.
#[derive(Default)]
pub struct Facets {
    value: Option<LibraryFacets>,
    epoch: u64,
    /// The epoch of the last read sent; a failed read is not retried before the next change.
    asked: Option<u64>,
}

impl Facets {
    pub(super) fn invalidate(&mut self) {
        self.epoch += 1;
    }

    /// The epoch to read at, unless this epoch's read was already sent.
    fn begin(&mut self) -> Option<u64> {
        (self.asked != Some(self.epoch)).then(|| {
            self.asked = Some(self.epoch);
            self.epoch
        })
    }

    /// Takes a read sent at `epoch`; true when what is shown changed.
    fn landed(&mut self, epoch: u64, got: Option<LibraryFacets>) -> bool {
        match got {
            Some(f) if epoch == self.epoch && self.value.as_ref() != Some(&f) => {
                self.value = Some(f);
                true
            }
            _ => false,
        }
    }
}

impl LibraryPages {
    /// The last facets read (until a newer read lands after a change); `None` before the first answer.
    pub fn facets(&self) -> Option<&LibraryFacets> {
        self.facets.value.as_ref()
    }

    /// Reads the facets if the catalog changed since the last read; call (via `after_render`) while they are shown.
    pub fn want_facets(&mut self, cx: &mut Context<'_, OrbisApp>) {
        let Some(epoch) = self.facets.begin() else { return };
        let queries = self.cache.queries.clone();
        cx.spawn(async move |this, cx| {
            let got = queries.ask(QueryRequest::LibraryFacets).await;
            let _ = this.update(cx, |app, cx| {
                if app.pages.facets.landed(epoch, got) {
                    app.invalidate(Dirty::Library, cx);
                }
            });
        })
        .detach();
    }

    /// The writer took a session carrying these `(liked_rev, stats_rev)` and playlists hashing to `playlists`. Track
    /// listings filter and sort on likes, ratings and play counts, and the playlist listing reads the playlists' mirror,
    /// so when those moved they reopen; true when the owner should repaint once.
    pub fn user_state_saved(&mut self, revs: (u64, u64), playlists: u64) -> bool {
        let moved = self.user_revs.replace(revs) != Some(revs);
        let listed = self.user.playlists_sig.replace(playlists) != Some(playlists);
        let mut shown = false;
        if moved {
            // Non-short-circuit `|`: every source must be marked.
            shown = self.tracks.invalidate() | self.favorites.invalidate() | self.search.invalidate() | self.genre_tracks.invalidate();
            // The artist grid filters on likes and sorts on ratings; the artist page shows whether any track is liked.
            shown |= self.artists.invalidate() | self.artist_tracks.invalidate() | self.artist_page.invalidate();
            // The album grid filters on likes and sorts on album ratings; the album table like the Tracks table.
            shown |= self.albums.invalidate() | self.album_tracks.invalidate();
            shown |= self.alpha.invalidate();
            // Composers and Compositions filter on likes (and liked works); an open work's rank follows the list.
            shown |= self.composers.invalidate() | self.compositions.invalidate() | self.work_group.invalidate();
        }
        if moved || listed {
            shown |= self.playlist.invalidate() | self.user.invalidate();
        }
        shown
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::Facets;
    use orbis_types::LibraryFacets;

    fn of(total: u64) -> Option<LibraryFacets> {
        Some(LibraryFacets { total, ..Default::default() })
    }

    #[test]
    fn facets_read_once_per_change_and_drop_stale_answers() {
        let mut f = Facets::default();
        let first = f.begin().unwrap();
        assert_eq!(f.begin(), None, "one read per catalog state");
        f.invalidate();
        assert!(!f.landed(first, of(3)), "read before the change: dropped");
        assert!(f.value.is_none());
        let second = f.begin().unwrap();
        assert!(f.landed(second, of(4)));
        assert!(!f.landed(second, of(4)), "the same answer repaints nothing");
        f.invalidate();
        assert_eq!(f.value.as_ref().map(|v| v.total), Some(4), "kept through a change until the new answer");
    }
}
