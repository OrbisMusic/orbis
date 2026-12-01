use crate::album_card::AlbumCardData;
use crate::library_logic::{AlbumGroup, AlbumIndexGroup, album_index_groups, cmp_ci, group_albums};
use crate::rating::{Ratings, album_key, rating_in, sort_by_rating};
use crate::tracks::state::TracksViewState;
use orbis_types::Track;
use std::cell::RefCell;
use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::rc::Rc;
use std::sync::Arc;

/// Per track id: (scan order from the DB, release year). See `OrbisStore::track_added_and_year`.
pub type AlbumDates = HashMap<String, (i64, Option<u16>, u64)>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum AlbumSort {
    #[default]
    ByAdded,
    ByRelease,
    ByArtist,
    ByTitle,
    ByTracks,
    ByFormat,
    ByRating,
}

impl AlbumSort {
    pub fn next(self) -> Self {
        match self {
            Self::ByArtist => Self::ByTitle,
            Self::ByTitle => Self::ByTracks,
            Self::ByTracks => Self::ByFormat,
            Self::ByFormat => Self::ByRating,
            Self::ByRating => Self::ByAdded,
            Self::ByAdded => Self::ByRelease,
            Self::ByRelease => Self::ByArtist,
        }
    }

    pub fn label_key(self) -> &'static str {
        match self {
            Self::ByArtist => "albums.sort_artist",
            Self::ByTitle => "albums.sort_title",
            Self::ByTracks => "albums.sort_tracks",
            Self::ByFormat => "albums.sort_format",
            Self::ByRating => "albums.sort_rating",
            Self::ByAdded => "albums.sort_added",
            Self::ByRelease => "albums.sort_release",
        }
    }
}

/// One page's filtered + sorted album cards and their tracks in play order.
pub struct AlbumView {
    pub(crate) cards: Arc<Vec<AlbumCardData>>,
    pub track_ids: Arc<Vec<String>>,
}

/// Inputs of one album list view besides the catalog itself.
pub struct AlbumViewQuery<'q> {
    pub liked: &'q [String],
    pub liked_rev: u64,
    pub fav_only: bool,
    pub query: &'q str,
    pub sort: AlbumSort,
    /// `OrbisApp::stats_rev`: stands in for the ratings map in the cache key.
    pub stats_rev: u64,
}

/// Album grouping and per-page views, rebuilt only when the catalog or a view input changes (renders run up to 120 Hz).
#[derive(Default)]
pub struct AlbumCache {
    groups: RefCell<Option<(u64, Rc<Vec<AlbumIndexGroup>>)>>,
    views: RefCell<HashMap<&'static str, (u64, Rc<AlbumView>)>>,
}

impl AlbumCache {
    /// All album editions as `(cluster key, track indices)`, first-seen order.
    pub fn groups(&self, tracks: &[Track], rev: u64) -> Rc<Vec<AlbumIndexGroup>> {
        let fp = TracksViewState::tracks_fingerprint(tracks, rev);
        if let Some((k, g)) = &*self.groups.borrow()
            && *k == fp
        {
            return Rc::clone(g);
        }
        let g = Rc::new(album_index_groups(tracks));
        *self.groups.borrow_mut() = Some((fp, Rc::clone(&g)));
        g
    }

    pub fn find<'a>(&self, tracks: &'a [Track], rev: u64, key: &str) -> Option<AlbumGroup<'a>> {
        let groups = self.groups(tracks, rev);
        let (k, ix) = groups.iter().find(|(k, _)| k == key)?;
        Some(AlbumGroup::from_indices(k.clone(), ix, tracks))
    }

    /// Filtered + sorted cards for the page `slot`, cached per slot.
    pub fn view(&self, slot: &'static str, tracks: &[Track], rev: u64, q: &AlbumViewQuery, ratings: &Ratings, dates: &AlbumDates) -> Rc<AlbumView> {
        let mut h = DefaultHasher::new();
        (TracksViewState::tracks_fingerprint(tracks, rev), q.fav_only, q.query, q.sort).hash(&mut h);
        if q.fav_only { (q.liked_rev, q.liked.len()).hash(&mut h); }
        if q.sort == AlbumSort::ByRating { q.stats_rev.hash(&mut h); }
        let key = h.finish();
        if let Some((k, v)) = self.views.borrow().get(slot)
            && *k == key
        {
            return Rc::clone(v);
        }
        let groups = self.groups(tracks, rev);
        let grouped = groups.iter().map(|(k, ix)| AlbumGroup::from_indices(k.clone(), ix, tracks)).collect();
        let albums = filter_and_sort_grouped(grouped, q.liked, q.fav_only, q.query, q.sort, ratings, dates);
        let track_ids = albums.iter().flat_map(|g| g.tracks.iter().map(|t| t.id.clone())).collect();
        let cards = albums
            .into_iter()
            .map(|g| AlbumCardData {
                key: g.key,
                lead_id: g.lead.id.clone(),
                album: g.lead.album.clone(),
                artist: g.lead.artist.clone(),
                cover_path: g.lead.cover_path.clone(),
                track_ids: g.tracks.iter().map(|t| t.id.clone()).collect(),
            })
            .collect();
        let view = Rc::new(AlbumView { cards: Arc::new(cards), track_ids: Arc::new(track_ids) });
        self.views.borrow_mut().insert(slot, (key, Rc::clone(&view)));
        view
    }
}

pub fn filter_and_sort_albums<'a>(
    tracks: &'a [Track],
    liked: &[String],
    fav_only: bool,
    query: &str,
    sort: AlbumSort,
    ratings: &Ratings,
    dates: &AlbumDates,
) -> Vec<AlbumGroup<'a>> {
    filter_and_sort_grouped(group_albums(tracks), liked, fav_only, query, sort, ratings, dates)
}

pub fn filter_and_sort_grouped<'a>(
    grouped: Vec<AlbumGroup<'a>>,
    liked: &[String],
    fav_only: bool,
    query: &str,
    sort: AlbumSort,
    ratings: &Ratings,
    dates: &AlbumDates,
) -> Vec<AlbumGroup<'a>> {
    let q = query.trim().to_lowercase();
    let liked_set: HashSet<&str> = if fav_only {
        liked.iter().map(String::as_str).collect()
    } else {
        HashSet::new()
    };
    let mut albums: Vec<AlbumGroup<'a>> = grouped
        .into_iter()
        .map(|mut grp| {
            if grp.lead.cover_path.is_none()
                && let Some(&with_art) = grp.tracks.iter().find(|t| t.cover_path.is_some())
            {
                grp.lead = with_art;
            }
            grp
        })
        .filter(|grp| !fav_only || grp.tracks.iter().any(|t| liked_set.contains(t.id.as_str())))
        .filter(|grp| {
            q.is_empty()
                || crate::library_logic::contains_ci(&grp.lead.album, &q)
                || crate::library_logic::contains_ci(&grp.lead.artist, &q)
                || crate::library_logic::contains_ci(&grp.lead.genre, &q)
                || crate::library_logic::contains_ci(&grp.lead.format, &q)
        })
        .collect();

    match sort {
        // Newest first. Tracks the DB hasn't seen yet were just scanned, so they count as newest.
        AlbumSort::ByAdded => albums.sort_by_cached_key(|g| {
            std::cmp::Reverse(g.tracks.iter().map(|t| dates.get(&t.id).map_or(i64::MAX, |d| d.0)).min().unwrap_or(i64::MAX))
        }),
        // Newest release first; albums without a year tag go last.
        AlbumSort::ByRelease => {
            albums.sort_by(|a, b| cmp_ci(&a.lead.album, &b.lead.album));
            albums.sort_by_cached_key(|g| std::cmp::Reverse(g.tracks.iter().filter_map(|t| dates.get(&t.id)?.1).max()));
        }
        AlbumSort::ByArtist => albums.sort_by(|a, b| {
            cmp_ci(&a.lead.artist, &b.lead.artist)
                .then_with(|| cmp_ci(&a.lead.album, &b.lead.album))
        }),
        AlbumSort::ByRating => {
            albums.sort_by(|a, b| cmp_ci(&a.lead.album, &b.lead.album));
            sort_by_rating(&mut albums, |g| rating_in(ratings, &album_key(&g.key)));
        }
        AlbumSort::ByTitle => albums.sort_by(|a, b| {
            cmp_ci(&a.lead.album, &b.lead.album)
                .then_with(|| cmp_ci(&a.lead.artist, &b.lead.artist))
        }),
        AlbumSort::ByTracks => albums.sort_by(|a, b| {
            b.tracks.len().cmp(&a.tracks.len())
                .then_with(|| cmp_ci(&a.lead.album, &b.lead.album))
        }),
        AlbumSort::ByFormat => albums.sort_by(|a, b| {
            a.lead.is_lossy.cmp(&b.lead.is_lossy)
                .then_with(|| b.lead.sample_rate.cmp(&a.lead.sample_rate))
                .then_with(|| b.lead.bit_depth.cmp(&a.lead.bit_depth))
                .then_with(|| cmp_ci(&a.lead.album, &b.lead.album))
        }),
    }
    albums
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn mk(id: &str, album: &str, artist: &str, rate: u32, lossy: bool) -> Track {
        Track {
            id: id.into(),
            title: format!("T-{id}"),
            album: album.into(),
            artist: artist.into(),
            genre: "Jazz".into(),
            duration: 180.0,
            sample_rate: rate,
            bit_depth: 24,
            format: if lossy { "MP3".into() } else { "FLAC".into() },
            is_lossy: lossy,
            is_dsd: false,
            wave: vec![100; 8],
            cover_path: None,
            audio_path: PathBuf::from("a.flac"),
        }
    }

    #[test]
    fn filters_by_favorite_and_query_and_sorts_deterministically() {
        let tracks = vec![
            mk("1", "Solaris", "Zeta", 44_100, true),
            mk("2", "Blue Hour", "Alpha", 96_000, false),
            mk("3", "Blue Hour", "Alpha", 96_000, false),
        ];
        let by_artist = filter_and_sort_albums(&tracks, &[], false, "", AlbumSort::ByArtist, &Ratings::new(), &AlbumDates::new());
        assert_eq!(by_artist.len(), 2);
        assert_eq!(by_artist[0].lead.artist, "Alpha");
        let by_fmt = filter_and_sort_albums(&tracks, &[], false, "", AlbumSort::ByFormat, &Ratings::new(), &AlbumDates::new());
        assert_eq!(by_fmt[0].lead.album, "Blue Hour");
        let fav = filter_and_sort_albums(&tracks, &["1".into()], true, "", AlbumSort::ByTitle, &Ratings::new(), &AlbumDates::new());
        assert_eq!(fav.len(), 1);
        assert_eq!(fav[0].lead.album, "Solaris");
        let q = filter_and_sort_albums(&tracks, &[], false, "alpha", AlbumSort::ByTracks, &Ratings::new(), &AlbumDates::new());
        assert_eq!(q.len(), 1);
        assert_eq!(q[0].tracks.len(), 2);
    }

    #[test]
    fn sorts_by_date_added_and_release_year_newest_first() {
        let tracks = vec![mk("1", "Old", "A", 44_100, false), mk("2", "New", "B", 44_100, false), mk("3", "Fresh", "C", 44_100, false)];
        let dates: AlbumDates = [("1".into(), (1, Some(1959), 0)), ("2".into(), (2, None, 0))].into();
        let added = filter_and_sort_albums(&tracks, &[], false, "", AlbumSort::ByAdded, &Ratings::new(), &dates);
        assert_eq!(added.iter().map(|g| g.lead.album.as_str()).collect::<Vec<_>>(), ["Fresh", "New", "Old"]);
        let rel = filter_and_sort_albums(&tracks, &[], false, "", AlbumSort::ByRelease, &Ratings::new(), &dates);
        assert_eq!(rel[0].lead.album, "Old");
    }

    #[test]
    fn sorts_albums_by_explicit_rating_with_unrated_last() {
        let tracks = vec![mk("1", "Solaris", "Zeta", 44_100, true), mk("2", "Blue Hour", "Alpha", 96_000, false), mk("3", "Comet", "Beta", 96_000, false)];
        let key = |album: &str| album_key(&group_albums(&tracks).into_iter().find(|g| g.lead.album == album).unwrap().key);
        let ratings: Ratings = [(key("Solaris"), 2), (key("Comet"), 4)].into_iter().collect();
        let sorted = filter_and_sort_albums(&tracks, &[], false, "", AlbumSort::ByRating, &ratings, &Default::default());
        assert_eq!(sorted.iter().map(|g| g.lead.album.as_str()).collect::<Vec<_>>(), ["Comet", "Solaris", "Blue Hour"]);
        assert_eq!(AlbumSort::ByFormat.next(), AlbumSort::ByRating);
    }

    #[test]
    fn album_cache_reuses_views_until_an_input_changes() {
        let tracks = vec![mk("1", "Solaris", "Zeta", 44_100, true), mk("2", "Blue Hour", "Alpha", 96_000, false), mk("3", "Blue Hour", "Alpha", 96_000, false)];
        let cache = AlbumCache::default();
        let (r, d) = (Ratings::new(), AlbumDates::new());
        let mut q = AlbumViewQuery { liked: &[], liked_rev: 0, fav_only: false, query: "", sort: AlbumSort::ByTitle, stats_rev: 0 };
        let v = cache.view("albums", &tracks, 1, &q, &r, &d);
        assert_eq!(v.cards.iter().map(|c| c.album.as_str()).collect::<Vec<_>>(), ["Blue Hour", "Solaris"]);
        assert_eq!(v.track_ids.as_slice(), ["2", "3", "1"]);
        assert!(Rc::ptr_eq(&v, &cache.view("albums", &tracks, 1, &q, &r, &d)));
        assert_eq!(cache.groups(&tracks, 1).len(), 2);
        assert_eq!(cache.find(&tracks, 1, &v.cards[1].key).map(|g| g.lead.id.as_str()), Some("1"));
        q.sort = AlbumSort::ByArtist;
        assert!(!Rc::ptr_eq(&v, &cache.view("albums", &tracks, 1, &q, &r, &d)));
        assert_eq!(cache.view("albums", &tracks, 2, &q, &r, &d).cards[0].artist, "Alpha", "new tracks_rev rebuilds");
    }
}
