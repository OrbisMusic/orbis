#![allow(clippy::unwrap_used)]

use crate::album_logic::AlbumDates;
use crate::mix_engine::{MixInputs, MixSection, build_mixes, mix_section};
use orbis_types::{LocaleId, PlayHistoryEntry, Track};
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;

const TRACK_COUNT: usize = 2_000;
const DAY: u64 = 86_400;
const NOW: u64 = 1_800_000_000;

const ARTISTS: [&str; 18] =
    ["A0", "A1", "A2", "A3", "A4", "A5", "A6", "A7", "A8", "A9", "Đạt", "Miles Davis", "Nils Frahm", "Vela North", "Zeta", "Alpha", "Unknown Artist", ""];

const GENRES: [&str; 10] = ["Jazz", "Classical", "Electronic", "Rock", "Ambient", "Pop", "Folk", "Hip-Hop", "Indie / Alternative", ""];

fn oracle_tracks() -> Vec<Track> {
    (0..TRACK_COUNT)
        .map(|i| Track {
            id: format!("t{i}"),
            title: format!("Song {i}"),
            album: format!("Album {}", i / 4),
            artist: ARTISTS[i % ARTISTS.len()].into(),
            genre: GENRES[(i * 3) % GENRES.len()].into(),
            duration: 180.0 + (i % 120) as f64,
            sample_rate: if i % 4 == 0 { 96_000 } else { 44_100 },
            bit_depth: if i % 4 == 0 { 24 } else { 16 },
            format: "FLAC".into(),
            is_lossy: false,
            is_dsd: false,
            wave: Vec::new(),
            cover_path: None,
            audio_path: PathBuf::from(format!("/x/{i}.flac")),
        })
        .collect()
}

fn digest_ids(ids: &[String]) -> String {
    let mut h = blake3::Hasher::new();
    for id in ids {
        h.update(id.as_bytes());
        h.update(b"\n");
    }
    h.finalize().to_hex()[..16].to_string()
}

fn section_tag(s: MixSection) -> &'static str {
    match s {
        MixSection::Daylist => "Daylist",
        MixSection::Daily => "Daily",
        MixSection::Top => "Top",
        MixSection::Discover => "Discover",
        MixSection::TimeCapsule => "TimeCapsule",
        MixSection::Moods => "Moods",
        MixSection::Other => "Other",
    }
}

const GOLDEN: &str = "\
daylist|Daylist|Friday early morning|Electronic mid-tempo|40|9c4b81338c348ed6|t84,t234,t48,t204,t210,t42,t54,t228,t222,t108,t12,t224,t91,t24,t273,t119,t72,t238,t7,t266
genre:Pop / Rock|Daily|Daily Mix|1|40|6868382bc93762e8|t1001,t973,t1435,t1743,t1631,t413,t763,t721,t105,t1533,t1673,t455,t301,t245,t1141,t343,t1785,t231,t1085,t35
genre:Electronic|Daily|Daily Mix|2|40|720872d4ce8524e3|t594,t114,t1764,t1374,t774,t1524,t54,t24,t144,t984,t1134,t1194,t444,t414,t924,t504,t84,t1584,t564,t1974
genre:Ambient|Daily|Daily Mix|3|40|19fd220b96cd60d7|t528,t1908,t1878,t1398,t1518,t108,t78,t228,t168,t1008,t1428,t1938,t1698,t1638,t1848,t258,t18,t138,t798,t1098
genre:Folk|Daily|Daily Mix|4|40|2173afab776a22e0|t1722,t432,t42,t12,t1512,t1632,t1932,t912,t72,t1302,t462,t1692,t222,t1792,t112,t1652,t322,t602,t812,t1332
genre:Indie / Alternative|Daily|Daily Mix|5|40|5e012479a6794597|t276,t576,t1176,t1116,t1036,t66,t36,t1806,t406,t1316,t1596,t126,t6,t1106,t616,t1526,t1456,t1946,t1666,t1386
genre:Jazz|Daily|Daily Mix|6|40|4f24908511dc4b8d|t230,t1260,t1960,t40,t560,t100,t1400,t1890,t980,t83,t210,t490,t1330,t420,t1540,t630,t110,t1610,t770,t1253
repeat|Top|On|Repeat|40|110cdbf63e454844|t20,t10,t40,t110,t1,t21,t50,t70,t80,t100,t11,t31,t41,t51,t61,t71,t81,t91,t111,t2
rediscover|Top|Repeat|Rewind|40|25857022c35df567|t251,t207,t234,t228,t238,t218,t240,t213,t219,t253,t216,t225,t254,t233,t242,t246,t222,t256,t245,t247
favorites|Top|Favorites|Mix|40|016f2f5eced32d54|t294,t1848,t1302,t1974,t168,t252,t84,t924,t1344,t882,t1554,t1722,t1764,t204,t1092,t1512,t1428,t264,t546,t504
discover|Discover|Discover|Weekly|40|7223674e17f81234|t1139,t612,t1877,t1494,t604,t937,t1124,t596,t672,t372,t1967,t1647,t558,t696,t1892,t751,t1484,t1571,t568,t397
fresh|Discover|Release|Radar|40|b40d97097a0fbde6|t1691,t1999,t1998,t1844,t153,t1075,t1384,t614,t767,t615,t460,t1229,t1074,t1382,t152,t1692,t305,t922,t151,t1536
decade:1970|TimeCapsule|70s|Rewind|40|e386c171cd3c67f6|t6,t954,t114,t1064,t672,t504,t1680,t228,t1071,t1176,t1854,t560,t392,t511,t112,t1407,t567,t1344,t168,t1512
decade:1980|TimeCapsule|80s|Rewind|40|7c073b340439d3e1|t684,t798,t1470,t126,t354,t1248,t234,t1524,t1302,t72,t350,t1074,t18,t744,t518,t1358,t1190,t1750,t1974,t1414
decade:1990|TimeCapsule|90s|Rewind|40|763120d664e5c806|t252,t84,t1932,t804,t756,t525,t588,t420,t864,t1148,t357,t1092,t1533,t1428,t414,t1421,t1036,t1197,t861,t1764
decade:2000|TimeCapsule|2000s|Rewind|40|517da4a7c2d195dd|t1038,t1824,t1099,t371,t1434,t1878,t1603,t1939,t648,t651,t1379,t1211,t483,t204,t1884,t1827,t259,t1547,t144,t203
decade:2010|TimeCapsule|2010s|Rewind|40|d33fc5c00647fea7|t324,t714,t1104,t102,t216,t384,t1728,t1218,t546,t1890,t48,t1050,t1225,t882,t210,t266,t1442,t658,t1610,t497
decade:2020|TimeCapsule|2020s|Rewind|40|d76ddda751d15535|t612,t1788,t558,t1506,t1170,t1284,t162,t498,t1674,t1842,t1116,t894,t108,t1002,t222,t54,t834,t1398,t1566,t1338
slow|Moods|Slow|Burn|40|5b61c35b402f4747|t924,t714,t798,t228,t42,t1218,t294,t1764,t1806,t48,t1428,t1092,t1554,t756,t84,t78,t1638,t1344,t168,t252
energy|Moods|High|Voltage|40|91363a92620127b7|t1820,t1001,t1442,t875,t1946,t245,t1400,t1883,t203,t812,t266,t35,t728,t119,t182,t1085,t1526,t917,t602,t1253
";

#[test]
fn mixes_match_old_selection() {
    let tracks = oracle_tracks();
    let liked: Vec<String> = (0..TRACK_COUNT).step_by(7).map(|i| format!("t{i}")).collect();
    let mut ratings = BTreeMap::new();
    for i in (0..TRACK_COUNT).step_by(6) {
        ratings.insert(format!("t:t{i}"), ((i % 5) + 1) as u8);
    }

    let mut history = Vec::new();
    let mut hid = 1_u64;
    for i in 0..120 {
        for k in 0..3_u64 {
            history.push(PlayHistoryEntry {
                id: hid,
                track_id: format!("t{i}"),
                played_at_unix: NOW - (i % 10) as u64 * DAY - k * 3_600,
                played_pct: if i % 15 == 0 { 20 } else { 90 },
                duration: 200.0,
            });
            hid += 1;
        }
    }
    for i in 200..260 {
        for k in 0..3_u64 {
            history.push(PlayHistoryEntry {
                id: hid,
                track_id: format!("t{i}"),
                played_at_unix: NOW - (120 + (i - 200) as u64) * DAY - k * 3_600,
                played_pct: 85,
                duration: 200.0,
            });
            hid += 1;
        }
    }
    for i in 200..205 {
        history.push(PlayHistoryEntry { id: hid, track_id: format!("t{i}"), played_at_unix: NOW - 3 * DAY, played_pct: 90, duration: 200.0 });
        hid += 1;
    }
    for i in 260..280 {
        for k in 0..3_u64 {
            history.push(PlayHistoryEntry { id: hid, track_id: format!("t{i}"), played_at_unix: NOW - 400 * DAY - k * 3_600, played_pct: 95, duration: 200.0 });
            hid += 1;
        }
    }

    let dates: AlbumDates =
        (0..TRACK_COUNT).map(|i| (format!("t{i}"), (((i * 13) % TRACK_COUNT) as i64, (i % 11 != 0).then(|| 1970 + (i % 56) as u16), 0))).collect();
    let measured: HashMap<String, (Option<f32>, Option<String>)> = (0..TRACK_COUNT)
        .map(|i| {
            let bpm = match i % 3 {
                0 => 72.0 + (i % 20) as f32,
                1 => 100.0 + (i % 20) as f32,
                _ => 126.0 + (i % 30) as f32,
            };
            (format!("t{i}"), (Some(bpm), None))
        })
        .collect();
    let nonces = BTreeMap::from([("favorites".to_string(), 2), ("daylist".to_string(), 1)]);

    let inp = MixInputs {
        tracks: &tracks,
        liked: &liked,
        ratings: &ratings,
        history: &history,
        dates: &dates,
        measured: &measured,
        now_unix: NOW,
        utc_offset_secs: 0,
        nonces: &nonces,
        locale: LocaleId::En,
    };

    let mixes = build_mixes(&inp);
    assert_eq!(mixes, build_mixes(&inp), "build_mixes must be deterministic for fixed inputs");

    if GOLDEN.is_empty() {
        let mut out = String::new();
        for m in &mixes {
            let first20 = m.ids.iter().take(20).cloned().collect::<Vec<_>>().join(",");
            out.push_str(&format!("{}|{}|{}|{}|{}|{}|{first20}\n", m.key, section_tag(mix_section(&m.key)), m.first, m.last, m.ids.len(), digest_ids(&m.ids),));
        }
        panic!("GOLDEN:\n{out}");
    }

    let lines: Vec<&str> = GOLDEN.lines().filter(|l| !l.is_empty()).collect();
    assert_eq!(mixes.len(), lines.len(), "mix count");
    for (m, line) in mixes.iter().zip(lines) {
        let parts: Vec<&str> = line.split('|').collect();
        assert_eq!(parts.len(), 7, "bad golden row: {line}");
        let (exp_key, exp_sec, exp_first, exp_last, exp_total, exp_digest, exp_first20) =
            (parts[0], parts[1], parts[2], parts[3], parts[4].parse::<usize>().unwrap(), parts[5], parts[6]);
        assert_eq!(m.key, exp_key, "mix key");
        assert_eq!(section_tag(mix_section(&m.key)), exp_sec, "{exp_key}: section");
        assert_eq!(m.first, exp_first, "{exp_key}: first");
        assert_eq!(m.last, exp_last, "{exp_key}: last");
        assert_eq!(m.ids.len(), exp_total, "{exp_key}: total");
        assert_eq!(digest_ids(&m.ids), exp_digest, "{exp_key}: digest");
        assert_eq!(m.ids.iter().take(20).cloned().collect::<Vec<_>>().join(","), exp_first20, "{exp_key}: first 20");
    }
}
