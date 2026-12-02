#![allow(clippy::unwrap_used)]

use super::cache::OfflineMatches;
use super::offline_section::local_query;
use crate::tracks::query_equivalence_tests::{Library, library_of, query_ids};
use orbis_types::{PersistedSession, SearchHitKind};

const ANH_TITLES: [&str; 5] = ["Anh Còn Nợ Em", "Thành phố buồn", "Bức Tranh", "Thanh Xuân", "Ánh Trăng"];

fn oracle_library() -> Library {
    let mut tracks = crate::tracks::query_equivalence_tests::fixture(2_000);
    for (i, tr) in tracks.iter_mut().enumerate() {
        if i % 23 == 0 {
            tr.title = ANH_TITLES[(i / 23) % ANH_TITLES.len()].into();
        }
    }
    library_of("search-oracle", tracks, PersistedSession::default())
}

fn digest_strs<'a>(items: impl IntoIterator<Item = &'a str>) -> String {
    let mut h = blake3::Hasher::new();
    for s in items {
        h.update(s.as_bytes());
        h.update(b"\n");
    }
    h.finalize().to_hex()[..16].to_string()
}

/// The section as the page builds it: the section read (hits, albums, artists), then the text listing without the hits.
fn run_search_case(lib: &Library, name: &str) -> (usize, usize, String, String, String, String) {
    let (query, hits): (&str, Vec<(SearchHitKind, &str)>) = match name {
        "anh" => ("anh", vec![]),
        "anh_ws" => ("  Anh  ", vec![]),
        "so_what" => ("so what", vec![]),
        "miles" => ("miles", vec![]),
        "dat" => ("đạt", vec![]),
        "kind_blue" => ("kind of blue", vec![]),
        "jazz" => ("jazz", vec![]),
        "anh_hits" => (
            "anh",
            vec![
                (SearchHitKind::Track, "local-5"),
                (SearchHitKind::Track, "seed-0"),
                (SearchHitKind::Album, "local-1"),
                (SearchHitKind::Track, "missing-9999"),
            ],
        ),
        "none_zzz" => ("zzzz-no-hit", vec![]),
        other => panic!("unknown search case {other}"),
    };
    let q = query.trim().to_lowercase();
    let hit_ids: Vec<String> = hits.iter().filter(|(kind, _)| *kind == SearchHitKind::Track).map(|(_, id)| (*id).to_string()).collect();
    let listed = query_ids(lib, &local_query(&q));
    let m = OfflineMatches::of(lib.store.search_section(&q, &hit_ids).unwrap());
    let mut ids: Vec<&str> = m.hits.iter().map(|t| t.id.as_str()).collect();
    ids.extend(listed.iter().map(String::as_str).filter(|id| !m.hits.iter().any(|t| t.id == *id)));
    assert_eq!(m.track_total(listed.len() as u64), ids.len() as u64, "{name}: the count the page shows");
    let digest = digest_strs(ids.iter().copied());
    let first20 = ids.iter().take(20).copied().collect::<Vec<_>>().join(",");
    let albums = m.albums.iter().map(|a| format!("{}={}", a.key, a.lead_id)).collect::<Vec<_>>().join(";");
    (ids.len(), ids.len() + m.albums.len(), digest, first20, albums, m.artists.join(";"))
}

const CASES: [&str; 9] = ["anh", "anh_ws", "so_what", "miles", "dat", "kind_blue", "jazz", "anh_hits", "none_zzz"];

const GOLDEN: &str = "\
anh|52|58|9b8d99e03be96b3d|seed-0,local-46,seed-69,local-115,local-161,local-184,local-230,seed-276,local-299,seed-345,local-391,local-414,local-460,local-506,local-529,local-575,seed-621,local-644,seed-690,local-736|milesdavis::kindofblue=seed-0;unknownartist::nhạctrẻ2=local-46;bond::kindofblue=seed-69;::a=local-115;đạt::nhạctrẻ2=local-184;bond::zed=local-230|
anh_ws|52|58|9b8d99e03be96b3d|seed-0,local-46,seed-69,local-115,local-161,local-184,local-230,seed-276,local-299,seed-345,local-391,local-414,local-460,local-506,local-529,local-575,seed-621,local-644,seed-690,local-736|milesdavis::kindofblue=seed-0;unknownartist::nhạctrẻ2=local-46;bond::kindofblue=seed-69;::a=local-115;đạt::nhạctrẻ2=local-184;bond::zed=local-230|
so_what|425|431|eeff3dd400595a58|local-4,seed-6,local-13,seed-15,local-22,seed-24,local-31,seed-33,local-40,seed-42,local-49,seed-51,local-58,seed-60,local-67,local-76,seed-78,local-85,seed-87,local-94|unknownartist::nhạctrẻ2=local-4;bond::kindofblue=seed-6;bond::a=local-13;milesdavis::kindofblue=seed-15;milesdavis::nhạctrẻ2=local-22;::kindofblue=seed-24|
miles|572|576|0d517903d82baf6b|seed-0,local-1,local-7,local-8,local-14,seed-15,seed-21,local-22,local-28,local-29,local-35,seed-36,local-42,local-43,local-49,local-50,local-56,seed-57,local-63,local-64|milesdavis::kindofblue=seed-0;milesdavis::a=local-1;milesdavis::zed=local-8;milesdavis::nhạctrẻ2=local-22|Miles Davis
dat|286|290|a305c42ffce82307|local-2,seed-9,local-16,local-23,seed-30,local-37,local-44,seed-51,local-58,local-65,local-72,local-79,local-86,local-93,local-100,local-107,local-114,local-121,local-128,local-135|đạt::zed=local-2;đạt::kindofblue=seed-9;đạt::nhạctrẻ2=local-16;đạt::a=local-37|Đạt
kind_blue|667|673|db08064aa5674742|seed-0,seed-3,seed-6,seed-9,seed-12,seed-15,seed-18,seed-21,seed-24,seed-27,seed-30,seed-33,seed-36,seed-39,seed-42,seed-45,seed-48,seed-51,seed-54,seed-57|milesdavis::kindofblue=seed-0;::kindofblue=seed-3;bond::kindofblue=seed-6;đạt::kindofblue=seed-9;zeta::kindofblue=seed-12;unknownartist::kindofblue=seed-18|
jazz|334|340|789dbe038104d0be|seed-0,seed-6,seed-12,seed-18,seed-24,seed-30,seed-36,seed-42,seed-48,seed-54,seed-60,seed-66,seed-72,seed-78,seed-84,seed-90,seed-96,seed-102,seed-108,seed-114|milesdavis::kindofblue=seed-0;bond::kindofblue=seed-6;zeta::kindofblue=seed-12;unknownartist::kindofblue=seed-18;::kindofblue=seed-24;đạt::kindofblue=seed-30|
anh_hits|53|59|7916e032cffd17a4|local-5,seed-0,local-46,seed-69,local-115,local-161,local-184,local-230,seed-276,local-299,seed-345,local-391,local-414,local-460,local-506,local-529,local-575,seed-621,local-644,local-690|milesdavis::kindofblue=seed-0;unknownartist::nhạctrẻ2=local-46;bond::kindofblue=seed-69;::a=local-115;đạt::nhạctrẻ2=local-184;bond::zed=local-230|
none_zzz|0|0|af1349b9f5f9a1a6|||
";

#[test]
fn search_local_matches_old_order() {
    let lib = oracle_library();
    let lines: Vec<&str> = GOLDEN.lines().filter(|l| !l.is_empty()).collect();
    assert_eq!(lines.len(), CASES.len());
    for line in lines {
        let p: Vec<&str> = line.split('|').collect();
        assert_eq!(p.len(), 7, "bad golden row: {line}");
        let (name, exp_total, exp_sec, exp_digest, exp_first20, exp_albums, exp_artists) =
            (p[0], p[1].parse::<usize>().unwrap(), p[2].parse::<usize>().unwrap(), p[3], p[4], p[5], p[6]);
        let (total, sec_total, digest, first20, albums, artists) = run_search_case(&lib, name);
        assert_eq!(total, exp_total, "{name}: total");
        assert_eq!(sec_total, exp_sec, "{name}: section total");
        assert_eq!(digest, exp_digest, "{name}: digest");
        assert_eq!(first20, exp_first20, "{name}: first 20");
        assert_eq!(albums, exp_albums, "{name}: albums");
        assert_eq!(artists, exp_artists, "{name}: artists");
    }
}
