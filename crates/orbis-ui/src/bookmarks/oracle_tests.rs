#![allow(clippy::unwrap_used)]

//! A bookmark to an album, an artist or a genre page reads its tracks from the catalog now: the query must answer
//! what the in-memory scan of the library found.

use super::library_page_query;
use crate::artists::state::artist_key;
use crate::nav_history::NavLocation;
use crate::tracks::query_equivalence_tests::{fixture, library_of, query_ids};
use orbis_types::Track;

#[test]
fn bookmarks_match_old_selection() {
    let tracks = fixture(2_000);
    let lib = library_of("bookmarks", tracks.clone(), Default::default());
    type Case = (String, Box<dyn Fn(&Track) -> bool>);
    let cases: [Case; 5] = [
        (
            format!("albums/{}", tracks[0].cluster_key()),
            Box::new({
                let key = tracks[0].cluster_key();
                move |t| t.cluster_key() == key
            }),
        ),
        (
            format!("artists/{}", artist_key(&tracks[0].artist)),
            Box::new({
                let key = artist_key(&tracks[0].artist);
                move |t| artist_key(&t.artist) == key
            }),
        ),
        ("artists/nobody".into(), Box::new(|t| artist_key(&t.artist) == "nobody")),
        ("albums/missing-album".into(), Box::new(|t| t.cluster_key() == "missing-album")),
        ("genres/jazz".into(), Box::new(|t| crate::genre_catalog::resolve_track_genre(t).eq_ignore_ascii_case("jazz"))),
    ];
    for (route, old) in &cases {
        let loc = NavLocation::parse(route).unwrap();
        let q = library_page_query(&loc).unwrap();
        let want: Vec<String> = tracks.iter().filter(|t| old(t)).map(|t| t.id.clone()).collect();
        assert_eq!(query_ids(&lib, &q), want, "{route}");
    }
    assert!(library_page_query(&NavLocation::parse("home").unwrap()).is_none());
}
