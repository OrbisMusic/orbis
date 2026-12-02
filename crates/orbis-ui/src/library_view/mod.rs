//! Library pages read from the catalog readers a page at a time, so no page holds the whole library in RAM.
//! Each render a page draws `row(n)` or a same-height placeholder and, through `after_render` (a render sees only
//! `&OrbisApp`), calls `set_listing` with its filter and sort and `want` with the rows on screen.

mod facets;
mod fetch;
mod genre;
mod lru;
mod page_cache;
mod page_source;
mod track_cache;

#[cfg(test)]
mod tests;

pub use fetch::after_render;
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
    /// The tracks of a detail view (the open track's album).
    pub detail: PageSource<Track>,
    /// The tracks table of the open genre page.
    pub genre_tracks: PageSource<Track>,
    pub cache: TrackCache,
    facets: facets::Facets,
    genre_page: genre::GenrePage,
    /// `(liked_rev, stats_rev)` of the last session the writer took (`user_state_saved`).
    user_revs: Option<(u64, u64)>,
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
            detail: PageSource::new(all(), queries.clone(), |p| &mut p.detail),
            genre_tracks: PageSource::new(all(), queries.clone(), |p| &mut p.genre_tracks),
            cache: TrackCache::new(queries.clone()),
            facets: facets::Facets::default(),
            genre_page: genre::GenrePage::default(),
            user_revs: None,
        }
    }

    /// The catalog changed (`CoreEvent::LibraryUpdated`): every listing reopens on next use and cached rows are read
    /// again. True when something shown may be stale, so the owner repaints the stage once.
    pub fn invalidate(&mut self) -> bool {
        self.facets.invalidate();
        self.genre_page.invalidate();
        // Non-short-circuit `|`: every source must be marked.
        self.tracks.invalidate()
            | self.albums.invalidate()
            | self.artists.invalidate()
            | self.genres.invalidate()
            | self.favorites.invalidate()
            | self.playlist.invalidate()
            | self.search.invalidate()
            | self.detail.invalidate()
            | self.genre_tracks.invalidate()
            | self.cache.invalidate()
    }
}
