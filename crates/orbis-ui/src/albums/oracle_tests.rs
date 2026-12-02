//! The Albums page read from the catalog must equal the old in-memory page on a 2,000-track library: the same cards
//! (leads), order, counts and Play order for every filter and sort, the same album pages and tables, the same editions.
//! The old functions stay (the Home shelf still uses them), so they are the live oracle.
#![allow(clippy::unwrap_used)]

use crate::album_logic::{AlbumDates, AlbumSort, filter_and_sort_albums};
use crate::library_logic::{album_index_groups, tracks_in_album};
use crate::library_view::album_tracks_query;
use crate::rating::{Ratings, album_key, track_key};
use crate::tracks::PlayCounts;
use crate::tracks::state::{TrackSortColumn, TracksViewState};
use orbis_control::db::editions::edition_label_for;
use orbis_control::db::{IngestTrack, OrbisDb, OrbisStore};
use orbis_types::library_query::{AlbumQuery, LibraryQuery, Listing};
use orbis_types::{PersistedSession, StoreWrite, Track};
use std::collections::BTreeMap;
use std::path::PathBuf;

const EXTRA_ALBUMS: &str = "Kind of Blue [2009 Remaster]|Kind of Blue (Deluxe)|(What's the Story) Morning Glory?|Đêm Đông|Đêm Đông (Remix)|Ánh Trăng|Hương Sen (Live)|Nhạc Vàng|Bùi|Ếch|Ångström|Ωmega|Zed|Local Library|local library ||   |Unknown Album|Unknown|Blue Hour|Solaris|Nocturne|A Night at the Opera|Silent Rain";
const EXTRA_ARTISTS: &str = "Miles Davis|miles davis|Đạt|Ánh|ánh|Oasis|Nils Frahm|Bùi||Unknown Artist|Zeta|Bond";
const EXTRA_TITLES: &str = "Ngủ ngon|Hương Sen|So What|so what|Đồi Cỏ Non|Blue in Green|Intro|Finale";
const EXTRA_GENRES: &str = "Jazz|Nhạc Trẻ|Classical|Ambient|rock|";
const EXTRA_FMTS: [(&str, u32, u8, bool, bool); 6] = [
    ("FLAC", 44_100, 16, false, false),
    ("FLAC", 96_000, 24, false, false),
    ("WAV", 192_000, 24, false, false),
    ("DSF", 2_822_400, 1, false, true),
    ("DSF", 5_644_800, 1, false, true),
    ("MP3", 44_100, 16, true, false),
];
const SORTS: [AlbumSort; 7] =
    [AlbumSort::ByAdded, AlbumSort::ByRelease, AlbumSort::ByArtist, AlbumSort::ByTitle, AlbumSort::ByTracks, AlbumSort::ByFormat, AlbumSort::ByRating];

fn oracle_data() -> (Vec<Track>, Vec<String>, Ratings, PlayCounts) {
    let (albs, arts): (Vec<_>, Vec<_>) = (EXTRA_ALBUMS.split('|').collect(), EXTRA_ARTISTS.split('|').collect());
    let (tits, gens): (Vec<_>, Vec<_>) = (EXTRA_TITLES.split('|').collect(), EXTRA_GENRES.split('|').collect());
    let mut tracks = crate::tracks::query_equivalence_tests::fixture(1_400);
    for i in 1_400..2_000 {
        let b = i - 1_400;
        let (fmt, sr, bd, lossy, dsd) = EXTRA_FMTS[(b * 5 + b / 41) % EXTRA_FMTS.len()];
        let mut t = tracks[0].clone();
        t.id = if i % 3 == 0 { format!("seed-{i}") } else { format!("local-{i}") };
        (t.title, t.album, t.artist) =
            (tits[(b * 3) % tits.len()].into(), albs[(b * 7 + b / 37) % albs.len()].into(), arts[(b * 3 + b / 53) % arts.len()].into());
        (t.genre, t.duration, t.sample_rate, t.bit_depth) = (gens[(b * 11) % gens.len()].into(), (i % 17) as f64 * 12.5, sr, bd);
        (t.format, t.is_lossy, t.is_dsd) = (fmt.into(), lossy, dsd);
        (t.cover_path, t.audio_path) = ((i % 7 == 3).then(|| PathBuf::from(format!("/covers/{i}.jpg"))), PathBuf::from(format!("/music/{i}.flac")));
        tracks.push(t);
    }
    let mut liked: Vec<String> = tracks.iter().step_by(7).map(|t| t.id.clone()).collect();
    liked.push("gone-offline".into());
    let mut ratings: Ratings =
        album_index_groups(&tracks).into_iter().enumerate().filter(|(i, _)| i % 3 == 0).map(|(i, (k, _))| (album_key(&k), (i % 5) as u8 + 1)).collect();
    let mut plays = PlayCounts::new();
    for (i, t) in tracks.iter().enumerate() {
        if i % 6 != 0 {
            ratings.insert(track_key(&t.id), (i % 6) as u8);
        }
        if i % 4 != 0 {
            plays.insert(t.id.clone(), (i % 7) as u32);
        }
    }
    (tracks, liked, ratings, plays)
}

/// The oracle library saved as the app saves it (tags with release years, the display mirror, the session), and the
/// dates the old page read at boot.
struct Lib {
    db: OrbisDb,
    store: OrbisStore,
    tracks: Vec<Track>,
    session: PersistedSession,
    dates: AlbumDates,
    dir: PathBuf,
}

impl Drop for Lib {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn library(tag: &str) -> Lib {
    let (tracks, liked, ratings, play_counts) = oracle_data();
    let dir = std::env::temp_dir().join(format!("orbis-ui-albums-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let db = OrbisDb::open(&dir.join("db.sqlite")).unwrap();
    let store = db.open_store(dir.clone()).unwrap();
    let ingest = tracks.iter().enumerate().map(|(i, t)| IngestTrack {
        track: t.clone(),
        label: String::new(),
        fingerprint_blake3: String::new(),
        curation: Default::default(),
        credits: Vec::new(),
        year: (i % 4 != 0).then(|| 1955 + (i % 70) as u16),
        facts: Default::default(),
    });
    db.ingest_batch(ingest.collect()).unwrap();
    db.store(StoreWrite::UserTracks(tracks.clone())).unwrap();
    db.sync_display(std::sync::Arc::new(tracks.clone())).unwrap();
    let session = PersistedSession { liked, ratings, play_counts, ..Default::default() };
    db.store(StoreWrite::Session(Box::new(session.clone()))).unwrap();
    let dates: AlbumDates =
        tracks.iter().enumerate().map(|(i, t)| (t.id.clone(), (i as i64 + 1, (i % 4 != 0).then(|| 1955 + (i % 70) as u16), 0))).collect();
    Lib { db, store, tracks, session, dates, dir }
}

/// Every page of `listing` joined: the track ids (for the album grid, its leads) the page source shows, and the total.
fn listed(store: &OrbisStore, listing: Listing) -> (u64, Vec<String>) {
    let info = store.open_listing(&listing).unwrap();
    (info.total, (0..).map(|p| store.track_page(info.id, p).unwrap()).take_while(|page| !page.is_empty()).flatten().collect())
}

fn tracks_of(store: &OrbisStore, q: LibraryQuery) -> Vec<String> {
    listed(store, Listing::Tracks(q)).1
}

#[test]
fn albums_match_old_grouping() {
    let lib = library("grid");
    assert_eq!(lib.tracks.len(), 2_000);
    let mut cyc = AlbumSort::ByAdded;
    for exp in
        [AlbumSort::ByRelease, AlbumSort::ByArtist, AlbumSort::ByTitle, AlbumSort::ByTracks, AlbumSort::ByFormat, AlbumSort::ByRating, AlbumSort::ByAdded]
    {
        cyc = cyc.next();
        assert_eq!(cyc, exp);
    }
    let filters = [
        ("all", false, ""),
        ("fav", true, ""),
        ("q_viet", false, "đồi"),
        ("q_artist", false, "miles"),
        ("q_genre", false, "nhạc"),
        ("q_format", false, "dsf"),
        ("fav_q", true, "  blue  "),
    ];
    let (liked, ratings) = (&lib.session.liked, &lib.session.ratings);
    for (fname, fav_only, query) in filters {
        for sort in SORTS {
            let old = filter_and_sort_albums(&lib.tracks, liked, fav_only, query, sort, ratings, &lib.dates);
            let q = AlbumQuery { fav_only, query: query.into(), sort };
            let (total, leads) = listed(&lib.store, Listing::Albums(q.clone()));
            assert_eq!(total as usize, old.len(), "{fname}/{sort:?}: count");
            assert_eq!(leads, old.iter().map(|g| g.lead.id.clone()).collect::<Vec<_>>(), "{fname}/{sort:?}: cards");
            // Play: every album's tracks, album by album, each in library order.
            let rows: Vec<i64> = lib.db.fill_queue_albums(&q, |_| true).unwrap().iter().map(|e| e.row).collect();
            let flat: Vec<String> = old.iter().flat_map(|g| g.tracks.iter().map(|t| t.id.clone())).collect();
            assert_eq!(lib.db.ids_for_rows(&rows).unwrap(), flat, "{fname}/{sort:?}: play order");
        }
    }
    assert!(filter_and_sort_albums(&lib.tracks, liked, false, "", AlbumSort::ByRelease, ratings, &lib.dates).len() > 10, "a real grid");
}

/// A card is drawn from its lead's catalog row: its key, names and cover are the old card's. The page's album count is
/// the old one.
#[test]
fn cards_and_album_pages_match_old_groups() {
    let lib = library("pages");
    let old = filter_and_sort_albums(&lib.tracks, &[], false, "", AlbumSort::ByTitle, &lib.session.ratings, &lib.dates);
    let (_, leads) = listed(&lib.store, Listing::Albums(AlbumQuery { sort: AlbumSort::ByTitle, ..Default::default() }));
    let rows = lib.store.rows(&leads).unwrap();
    assert_eq!(rows.len(), old.len());
    for (row, g) in rows.iter().zip(&old) {
        assert_eq!((row.cluster_key(), &row.album, &row.artist, &row.cover_path), (g.key.clone(), &g.lead.album, &g.lead.artist, &g.lead.cover_path));
        // The album page (hero, Play, Remove): the old group's tracks in library order, the first one leading.
        let ids: Vec<String> = g.tracks.iter().map(|t| t.id.clone()).collect();
        assert_eq!(tracks_of(&lib.store, album_tracks_query(&g.key)), ids, "{}", g.key);
    }
    assert_eq!(lib.store.library_facets().unwrap().albums as usize, album_index_groups(&lib.tracks).len());
}

/// The album page's table: every sort both ways and its filters, as the old in-memory table listed them.
#[test]
fn album_table_matches_old_rows() {
    use TrackSortColumn::{Album, Artist, Duration, Format, Genre, Index, Plays, Rating, Title};
    let lib = library("table");
    let (s, tracks) = (&lib.session, &lib.tracks);
    let old = |st: &TracksViewState| -> Vec<String> {
        st.visible_indices(tracks, &s.liked, &s.ratings, &s.play_counts).iter().map(|&i| tracks[i].id.clone()).collect()
    };
    let page = || TracksViewState { only_album: Some("milesdavis::kindofblue".into()), ..TracksViewState::album_page() };
    for col in [Index, Title, Duration, Artist, Album, Format, Genre, Rating, Plays] {
        for asc in [true, false] {
            let st = TracksViewState { sort_col: col, sort_asc: asc, ..page() };
            let want = old(&st);
            assert!(!want.is_empty());
            assert_eq!(tracks_of(&lib.store, st.to_query()), want, "{col:?}/{asc}");
        }
    }
    let mut hires = page();
    hires.focus_format = Some("hires".into());
    let filtered = [
        TracksViewState { favorites_only: true, ..page() },
        hires,
        TracksViewState { min_rating: 3, ..page() },
        TracksViewState { title_query: "ng".into(), ..page() },
    ];
    for st in filtered {
        assert_eq!(tracks_of(&lib.store, st.to_query()), old(&st), "{:?}", st.to_query());
    }
}

/// Editions (CD / Hi-Res / DSD / Lossy) are grouped by album key in the catalog as the old in-memory grouping did.
#[test]
fn album_editions_match_old_grouping() {
    let lib = library("editions");
    let tracks = &lib.tracks;
    let local_single = tracks.iter().find(|t| t.album.eq_ignore_ascii_case("local library")).unwrap();
    let empty_single = tracks.iter().find(|t| t.album.trim().is_empty()).unwrap();
    assert!(!local_single.has_album() && !empty_single.has_album());
    assert_eq!(
        (tracks_in_album(tracks, &local_single.id).len(), tracks_in_album(tracks, &empty_single.id).len(), tracks_in_album(tracks, "nope").len()),
        (1, 1, 0)
    );
    let mut old: BTreeMap<(String, String), Vec<(u32, String)>> = BTreeMap::new();
    for t in tracks.iter().filter(|t| t.has_album()) {
        old.entry((t.cluster_key(), edition_label_for(t))).or_default().push((t.sample_rate, t.id.clone()));
    }
    for list in old.values_mut() {
        list.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    }
    let labels = old.keys().map(|(_, l)| l.as_str()).collect::<Vec<_>>().join(",");
    assert!(["CD", "Hi-Res", "DSD"].iter().all(|kind| labels.contains(kind)), "{labels}");
    let mut new = BTreeMap::new();
    for ck in old.keys().map(|(ck, _)| ck).collect::<std::collections::BTreeSet<_>>() {
        for ed in lib.db.list_album_editions(Some(ck.as_str())).unwrap() {
            new.insert((ed.cluster_key.clone(), ed.edition_label.clone()), ed.track_ids);
        }
    }
    let old_ids: BTreeMap<_, Vec<String>> = old.into_iter().map(|(k, list)| (k, list.into_iter().map(|(_, id)| id).collect())).collect();
    assert_eq!(new, old_ids);
}
