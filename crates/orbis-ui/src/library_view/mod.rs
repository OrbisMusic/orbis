//! Library pages read from the catalog readers a page at a time, so no page holds the whole library in RAM.
//! Each render a page draws `row(n)` or a same-height placeholder and, through `after_render` (a render sees only
//! `&OrbisApp`), calls `set_listing` with its filter and sort and `want` with the rows on screen.

mod album_order;
pub mod alpha;
mod artist;
mod classical;
mod facets;
mod fetch;
mod genre;
mod home;
mod lru;
mod page_cache;
mod page_source;
mod read_all;
mod track_cache;
mod user_reads;
mod wall;

#[cfg(test)]
mod tests;

pub use album_order::AlbumOrders;
pub use classical::{GroupTracks, OpenGroup};
pub use fetch::after_render;
pub use page_source::PageSource;
pub use read_all::{album_tracks_query, artist_tracks_query, read_query_tracks};
pub use track_cache::TrackCache;
pub use user_reads::{SlotTrack, UserPages};
pub use wall::{AlbumWall, WallKey};

use orbis_types::artist_view::ArtistQuery;
use orbis_types::classical_view::{ClassicalKind, ClassicalQuery, WorkRow};
use orbis_types::library_query::{AlbumQuery, GroupKind, GroupRow, LibraryQuery, Listing};
use orbis_types::{QueryHandle, Track};

/// Every paged listing the library pages use, plus rows by id. A source opens its listing only once a page wants it.
pub struct LibraryPages {
    pub tracks: PageSource<Track>,
    /// The Albums grid: one lead track per album.
    pub albums: PageSource<Track>,
    /// The Home shelf's albums (lead tracks) in the shelf's sort.
    pub shelf: PageSource<Track>,
    /// The open album page's tracks in library order (its hero, Play and Remove).
    pub album: PageSource<Track>,
    /// The tracks table of the open album page.
    pub album_tracks: PageSource<Track>,
    pub artists: PageSource<GroupRow>,
    pub genres: PageSource<GroupRow>,
    pub favorites: PageSource<Track>,
    /// The open playlist's rows with their slots.
    pub playlist: PageSource<SlotTrack>,
    /// The user-list pages' other sources and reads.
    pub user: UserPages,
    pub search: PageSource<Track>,
    /// The tracks of a detail view (the open track's album).
    pub detail: PageSource<Track>,
    /// The album modal's tracks (it can open over any page).
    pub modal_album: PageSource<Track>,
    /// The tracks table of the open genre page.
    pub genre_tracks: PageSource<Track>,
    /// The tracks table of the open artist page.
    pub artist_tracks: PageSource<Track>,
    /// The Composers grid and the Compositions list.
    pub composers: PageSource<GroupRow>,
    pub compositions: PageSource<WorkRow>,
    /// The tracks of the open composer and of the expanded work.
    pub composer_group: OpenGroup,
    pub work_group: OpenGroup,
    /// A few albums' tracks in album-page order (the Versions lab).
    pub album_orders: AlbumOrders,
    /// The Album wall widgets' tiles.
    pub wall: AlbumWall,
    pub cache: TrackCache,
    /// The Search page's local section besides `search` (its hits, albums and artists).
    pub offline: crate::search::cache::OfflineCache,
    facets: facets::Facets,
    alpha: alpha::AlphaCache,
    home: home::HomeRead,
    genre_page: genre::GenrePage,
    artist_page: artist::ArtistPage,
    /// `(liked_rev, stats_rev)` of the last session the writer took (`user_state_saved`).
    user_revs: Option<(u64, u64)>,
}

impl LibraryPages {
    pub fn new(queries: &QueryHandle) -> Self {
        let all = || Listing::Tracks(LibraryQuery::default());
        let liked = Listing::Tracks(LibraryQuery { liked_only: true, liked_order: true, ..LibraryQuery::default() });
        Self {
            tracks: PageSource::new(all(), queries.clone(), |p| &mut p.tracks),
            albums: PageSource::new(Listing::Albums(AlbumQuery::default()), queries.clone(), |p| &mut p.albums),
            shelf: PageSource::new(Listing::Albums(AlbumQuery::default()), queries.clone(), |p| &mut p.shelf),
            album: PageSource::new(all(), queries.clone(), |p| &mut p.album),
            album_tracks: PageSource::new(all(), queries.clone(), |p| &mut p.album_tracks),
            artists: PageSource::new(Listing::Artists(ArtistQuery::default()), queries.clone(), |p| &mut p.artists),
            genres: PageSource::new(Listing::Groups(GroupKind::Genre), queries.clone(), |p| &mut p.genres),
            favorites: PageSource::new(liked, queries.clone(), |p| &mut p.favorites),
            playlist: PageSource::new(all(), queries.clone(), |p| &mut p.playlist),
            user: UserPages::new(queries),
            search: PageSource::new(all(), queries.clone(), |p| &mut p.search),
            detail: PageSource::new(all(), queries.clone(), |p| &mut p.detail),
            modal_album: PageSource::new(all(), queries.clone(), |p| &mut p.modal_album),
            genre_tracks: PageSource::new(all(), queries.clone(), |p| &mut p.genre_tracks),
            artist_tracks: PageSource::new(all(), queries.clone(), |p| &mut p.artist_tracks),
            composers: PageSource::new(Listing::Composers(ClassicalQuery::default()), queries.clone(), |p| &mut p.composers),
            compositions: PageSource::new(Listing::Compositions(ClassicalQuery::default()), queries.clone(), |p| &mut p.compositions),
            composer_group: OpenGroup::new(ClassicalKind::Composer, queries.clone(), |p| &mut p.composer_group),
            work_group: OpenGroup::new(ClassicalKind::Composition, queries.clone(), |p| &mut p.work_group),
            album_orders: AlbumOrders::new(queries.clone()),
            wall: AlbumWall::new(queries.clone()),
            cache: TrackCache::new(queries.clone()),
            offline: crate::search::cache::OfflineCache::new(queries.clone()),
            facets: facets::Facets::default(),
            alpha: alpha::AlphaCache::default(),
            home: home::HomeRead::default(),
            genre_page: genre::GenrePage::default(),
            artist_page: artist::ArtistPage::default(),
            user_revs: Some((0, 0)),
        }
    }

    /// The catalog changed (`CoreEvent::LibraryUpdated`): every listing reopens on next use and cached rows are read
    /// again. True when something shown may be stale, so the owner repaints the stage once.
    pub fn invalidate(&mut self) -> bool {
        self.facets.invalidate();
        self.alpha.invalidate();
        self.home.invalidate();
        self.genre_page.invalidate();
        self.offline.invalidate();
        // Non-short-circuit `|`: every source must be marked.
        self.tracks.invalidate()
            | self.albums.invalidate()
            | self.shelf.invalidate()
            | self.album.invalidate()
            | self.album_tracks.invalidate()
            | self.artists.invalidate()
            | self.genres.invalidate()
            | self.favorites.invalidate()
            | self.playlist.invalidate()
            | self.search.invalidate()
            | self.detail.invalidate()
            | self.modal_album.invalidate()
            | self.genre_tracks.invalidate()
            | self.artist_tracks.invalidate()
            | self.artist_page.invalidate()
            | self.composers.invalidate()
            | self.compositions.invalidate()
            | self.composer_group.invalidate()
            | self.work_group.invalidate()
            | self.album_orders.invalidate()
            | self.wall.invalidate()
            | self.user.invalidate()
            | self.cache.invalidate()
    }
}
