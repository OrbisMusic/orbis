#![allow(clippy::unwrap_used)]

//! The Genres page as it showed before it read the catalog page by page: the old in-memory grouping (kept as a test-only
//! oracle in `library_logic/genres.rs`) and the SQL genre cards and genre facts must agree on the 2,000-track fixture.

use crate::detail_page::build_detail_page;
use crate::genre_catalog::{GENRE_ENCYCLOPEDIA, lookup_genre_meta, resolve_track_genre};
use crate::library_logic::{GenreSort, genre_index_groups};
use crate::tracks::query_equivalence_tests::{Library, library_of};
use orbis_types::library_query::{CANONICAL_GENRES, GenreCards, GroupRow, Listing};
use orbis_types::{PersistedSession, Track};

const EXTRA_GENRES: [&str; 32] = [
    "EDM",
    "Lo-Fi",
    "V-Pop",
    "OST",
    "Hip-Hop",
    "R&B",
    "Pop",
    "Rock",
    "Blues",
    "Classical",
    "Ambient",
    "Latin",
    "Dance / House",
    "Funk",
    "Indie",
    "Metal",
    "Folk",
    "Country",
    "Lossless",
    "Audio",
    "Unknown",
    "Misc",
    "",
    "   ",
    "Jazz; Bossa Nova",
    "Electronic; Ambient",
    "Nhạc Trẻ",
    "nhạc trẻ",
    "Cải Lương",
    "City Pop",
    "Post-Rock",
    "Đờn Ca Tài Tử",
];

const EXTRA_TITLES: [&str; 8] =
    ["Ngủ ngon", "Hương Sen", "Đồi Cỏ Non", "Sự kiện hội trường", "Elektronomia - Fire", "2PAC - Ambitionz", "Bond - Victory", "So What"];

const EXTRA_ARTISTS: [&str; 6] = ["Miles Davis & John Coltrane", "Various Artists", "", "Đen Vâu", "Unknown Artist", "Nils Frahm"];

const EXTRA_ALBUMS: [&str; 6] = ["Kind of Blue", "Local Library", "", "Unknown Album", "Đêm Nhạc Việt", "Kind of Blue (Remaster)"];

fn oracle_tracks() -> (Vec<Track>, Vec<Track>) {
    let mut mixed = crate::tracks::query_equivalence_tests::fixture(2_000);
    for (i, tr) in mixed.iter_mut().enumerate().skip(500) {
        tr.genre = EXTRA_GENRES[(i * 7) % EXTRA_GENRES.len()].into();
        tr.title = EXTRA_TITLES[(i * 5) % EXTRA_TITLES.len()].into();
        tr.artist = EXTRA_ARTISTS[(i * 3) % EXTRA_ARTISTS.len()].into();
        tr.album = EXTRA_ALBUMS[(i * 11) % EXTRA_ALBUMS.len()].into();
        if i % 5 == 0 {
            tr.cover_path = None;
        }
    }
    let seed_only = mixed
        .iter()
        .map(|t| {
            let mut c = t.clone();
            if let Some(rest) = c.id.strip_prefix("local-") {
                c.id = format!("seed-{rest}");
            }
            c
        })
        .collect();
    (mixed, seed_only)
}

fn cards(lib: &Library, c: GenreCards) -> Vec<GroupRow> {
    let info = lib.store.open_listing(&Listing::Genres(c)).unwrap();
    let rows: Vec<GroupRow> = (0..).map(|p| lib.store.group_page(info.id, p).unwrap()).take_while(|page| !page.is_empty()).flatten().collect();
    assert_eq!(info.total, rows.len() as u64, "{c:?}");
    rows
}

#[test]
fn encyclopedia_names_are_the_canonical_genres() {
    assert!(GENRE_ENCYCLOPEDIA.iter().map(|g| g.name).eq(CANONICAL_GENRES));
}

#[test]
fn genres_match_old_grouping() {
    let (mixed, seed_only) = oracle_tracks();
    assert_eq!(mixed.len(), 2_000);
    assert!(lookup_genre_meta("Jazz").is_some());
    assert!(lookup_genre_meta("Nhạc Trẻ").is_none());
    let sample = &mixed[500..540];
    assert!(sample.iter().any(|t| t.genre == "Jazz; Bossa Nova" && resolve_track_genre(t) == "Jazz"));
    assert!(sample.iter().any(|t| t.genre == "Cải Lương" && resolve_track_genre(t) == "Cải Lương"));

    for (ds_name, ds) in [("mixed", &mixed), ("seed", &seed_only)] {
        let lib = library_of(&format!("genres-{ds_name}"), ds.clone(), PersistedSession::default());
        for sort in [GenreSort::ByAlbums, GenreSort::Alphabetical] {
            for include_all in [false, true] {
                let old = genre_index_groups(ds, sort, include_all);
                let new = cards(&lib, GenreCards { by_albums: sort == GenreSort::ByAlbums, include_all });
                let what = format!("{ds_name}/{sort:?}/{include_all}");
                assert_eq!(new.len(), old.len(), "{what}: group count");
                for (n, o) in new.iter().zip(&old) {
                    let lead = o.lead.map(|i| ds[i].id.as_str()).unwrap_or("");
                    let want = (o.name.as_str(), o.tracks.len() as u64, o.album_count as u64, lead);
                    assert_eq!((n.name.as_str(), n.track_count, n.album_count, n.lead_id.as_str()), want, "{what}");
                }
            }
        }

        // Every genre's page: size, cover, first track, and the first albums with their tracks.
        let liked = |_: &str| false;
        for g in genre_index_groups(ds, GenreSort::ByAlbums, true).iter().filter(|g| !g.tracks.is_empty()).take(40) {
            let page = build_detail_page(ds, &g.tracks, liked);
            let facts = lib.store.genre_facts(&g.name, 6).unwrap();
            assert_eq!((facts.tracks, facts.albums), (g.tracks.len() as u64, page.albums.len() as u64), "{ds_name}/{}", g.name);
            assert_eq!(facts.first_id.as_deref(), Some(ds[g.tracks[0]].id.as_str()), "{}", g.name);
            assert_eq!(facts.cover.as_ref(), g.lead.and_then(|i| ds[i].cover_path.as_ref()), "{}", g.name);
            assert_eq!(facts.cards.len(), page.albums.len().min(6), "{}", g.name);
            for (card, album) in facts.cards.iter().zip(&page.albums) {
                let lead = &ds[album.lead];
                assert_eq!((card.key.as_str(), card.lead.id.as_str(), &*card.track_ids), (album.key.as_str(), lead.id.as_str(), &*album.ids), "{}", g.name);
                assert_eq!((&card.lead.album, &card.lead.artist, &card.lead.cover_path), (&lead.album, &lead.artist, &lead.cover_path));
            }
        }
        // A genre the library lacks has no facts: the page shows its "no tracks yet" hint.
        assert_eq!(lib.store.genre_facts("No Such Genre", 6).unwrap(), orbis_types::GenreFacts::default());
    }
}
