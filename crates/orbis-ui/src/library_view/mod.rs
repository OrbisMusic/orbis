//! Library pages read from the catalog readers a page at a time, so no page holds the whole library in RAM.
//! A page calls `want(visible rows, cx)` on its source each render, draws `row(n)` or a same-height placeholder,
//! and calls `set_listing` when its filter or sort changes.

mod fetch;
mod lru;
mod page_cache;
mod page_source;
mod track_cache;

#[cfg(test)]
mod tests;

pub use page_source::PageSource;
pub use track_cache::TrackCache;

use orbis_types::library_query::{GroupKind, GroupRow, LibraryQuery, Listing};
use orbis_types::{QueryHandle, Track};

/// Every paged listing the library pages use, plus rows by id. A source opens its listing only once a page wants it.
pub struct LibraryPages {
    pub tracks: PageSource<Track>,
    pub albums: PageSource<GroupRow>,
    pub artists: PageSource<GroupRow>,
    pub genres: PageSource<GroupRow>,
    pub favorites: PageSource<Track>,
    pub playlist: PageSource<Track>,
    pub search: PageSource<Track>,
    pub cache: TrackCache,
}

impl LibraryPages {
    pub fn new(queries: &QueryHandle) -> Self {
        let all = || Listing::Tracks(LibraryQuery::default());
        let liked = Listing::Tracks(LibraryQuery { liked_only: true, liked_order: true, ..LibraryQuery::default() });
        Self {
            tracks: PageSource::new(all(), queries.clone(), |p| &mut p.tracks),
            albums: PageSource::new(Listing::Groups(GroupKind::Album), queries.clone(), |p| &mut p.albums),
            artists: PageSource::new(Listing::Groups(GroupKind::Artist), queries.clone(), |p| &mut p.artists),
            genres: PageSource::new(Listing::Groups(GroupKind::Genre), queries.clone(), |p| &mut p.genres),
            favorites: PageSource::new(liked, queries.clone(), |p| &mut p.favorites),
            playlist: PageSource::new(all(), queries.clone(), |p| &mut p.playlist),
            search: PageSource::new(all(), queries.clone(), |p| &mut p.search),
            cache: TrackCache::new(queries.clone()),
        }
    }

    /// The catalog changed (`CoreEvent::LibraryUpdated`): every listing reopens on next use and cached rows are read
    /// again. True when something shown may be stale, so the owner repaints the stage once.
    pub fn invalidate(&mut self) -> bool {
        // Non-short-circuit `|`: every source must be marked.
        self.tracks.invalidate()
            | self.albums.invalidate()
            | self.artists.invalidate()
            | self.genres.invalidate()
            | self.favorites.invalidate()
            | self.playlist.invalidate()
            | self.search.invalidate()
            | self.cache.invalidate()
    }
}
