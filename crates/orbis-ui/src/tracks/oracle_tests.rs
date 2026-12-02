#![allow(clippy::unwrap_used)]

//! The Tracks page as it showed before it read the catalog page by page: the arrays below were recorded from the old
//! in-memory filter and sort, and the paged SQL listing must give the same rows, counts and Focus chips.

use super::query_equivalence_tests::{Library, fixture, library_of, query_ids};
use super::state::{TrackSortColumn, TracksViewState};
use crate::genre_catalog::resolve_track_genre;
use crate::rating::track_key;
use orbis_types::library_query::{LibraryQuery, QuerySort};
use orbis_types::{LibraryFacets, PersistedSession};
use std::collections::BTreeMap;

const ANH_TITLES: [&str; 5] = ["Anh Còn Nợ Em", "Thành phố buồn", "Bức Tranh", "Thanh Xuân", "Ánh Trăng"];

const SORTS: [(&str, TrackSortColumn); 9] = [
    ("index", TrackSortColumn::Index),
    ("title", TrackSortColumn::Title),
    ("duration", TrackSortColumn::Duration),
    ("artist", TrackSortColumn::Artist),
    ("album", TrackSortColumn::Album),
    ("format", TrackSortColumn::Format),
    ("genre", TrackSortColumn::Genre),
    ("rating", TrackSortColumn::Rating),
    ("plays", TrackSortColumn::Plays),
];

const FILTERS: [&str; 5] = ["none", "liked", "anh", "flac", "rate3"];

/// 2,000 tracks (every 23rd retitled with Vietnamese "anh" words), every 7th liked plus one offline, ratings and plays.
fn oracle_library(tag: &str) -> Library {
    let mut tracks = fixture(2_000);
    for (i, tr) in tracks.iter_mut().enumerate() {
        if i % 23 == 0 {
            tr.title = ANH_TITLES[(i / 23) % ANH_TITLES.len()].into();
        }
    }
    let mut session = PersistedSession { liked: tracks.iter().step_by(7).map(|t| t.id.clone()).collect(), ..Default::default() };
    session.liked.push("gone-offline".into());
    for (i, t) in tracks.iter().enumerate() {
        if i % 6 != 0 {
            session.ratings.insert(track_key(&t.id), (i % 6) as u8);
        }
        if i % 4 != 0 {
            session.play_counts.insert(t.id.clone(), ((i * 3) % 19 + 1) as u32);
        }
    }
    library_of(tag, tracks, session)
}

fn make_view(filter: &str, sort: TrackSortColumn, asc: bool) -> TracksViewState {
    match filter {
        "none" => TracksViewState { sort_col: sort, sort_asc: asc, ..Default::default() },
        "liked" => TracksViewState { favorites_only: true, sort_col: sort, sort_asc: asc, ..Default::default() },
        "anh" => TracksViewState { title_query: "anh".into(), sort_col: sort, sort_asc: asc, ..Default::default() },
        "flac" => TracksViewState { focus_format: Some("FLAC".into()), sort_col: sort, sort_asc: asc, ..Default::default() },
        "rate3" => TracksViewState { min_rating: 3, sort_col: sort, sort_asc: asc, ..Default::default() },
        other => panic!("unknown filter {other}"),
    }
}

fn digest_ids(ids: &[String]) -> String {
    let mut h = blake3::Hasher::new();
    for id in ids {
        h.update(id.as_bytes());
        h.update(b"\n");
    }
    h.finalize().to_hex()[..16].to_string()
}

fn sort_by_name(name: &str) -> TrackSortColumn {
    SORTS.iter().find(|(n, _)| *n == name).unwrap().1
}

const GOLDEN: &str = "\
none|index|true|2000|334927853fe5ed6d|seed-0,local-1,local-2,seed-3,local-4,local-5,seed-6,local-7,local-8,seed-9,local-10,local-11,seed-12,local-13,local-14,seed-15,local-16,local-17,seed-18,local-19
none|index|false|2000|6939f381364392d4|local-1999,seed-1998,local-1997,local-1996,seed-1995,local-1994,local-1993,seed-1992,local-1991,local-1990,seed-1989,local-1988,local-1987,local-1986,local-1985,local-1984,seed-1983,local-1982,local-1981,local-1980
none|title|true|2000|8ed1bda5426e5928|seed-3,seed-12,seed-21,seed-30,seed-39,seed-48,seed-57,seed-66,seed-75,seed-84,seed-93,seed-102,seed-111,seed-120,seed-129,seed-147,seed-156,seed-165,seed-174,seed-183
none|title|false|2000|ad923a1775cae0cd|local-8,local-17,local-26,local-35,local-44,local-53,local-62,local-71,local-80,local-89,local-98,local-107,local-116,local-125,local-134,local-143,local-152,local-170,local-179,local-188
none|duration|true|2000|9f2d3f7cc910d48c|seed-0,local-13,local-26,seed-39,local-52,local-65,seed-78,local-91,local-104,seed-117,local-130,local-143,seed-156,local-169,local-182,seed-195,local-208,local-221,seed-234,local-247
none|duration|false|2000|ba66c0ad196938a0|seed-12,local-25,local-38,seed-51,local-64,local-77,seed-90,local-103,local-116,seed-129,local-142,local-155,local-168,local-181,local-194,local-207,local-220,local-233,local-246,local-259
none|artist|true|2000|1a164d59ab60aabf|local-115,local-73,local-199,local-325,local-451,local-577,local-703,local-829,local-955,local-1207,local-1333,local-1459,local-1585,local-1711,local-1837,local-1963,local-1081,local-31,local-157,local-283
none|artist|false|2000|070816a6566188dd|local-44,local-170,local-296,local-422,local-548,local-674,local-800,local-926,local-1052,local-1178,local-1304,local-1430,local-1556,local-1682,local-1808,local-1934,local-1472,local-86,local-212,local-338
none|album|true|2000|b3b2e604f2238f94|local-115,local-805,local-1495,local-1,local-19,local-37,local-55,local-73,local-91,local-109,local-127,local-145,local-163,local-181,local-199,local-217,local-235,local-271,local-289,local-307
none|album|false|2000|237a085333584ac6|local-8,local-26,local-44,local-62,local-80,local-98,local-116,local-134,local-152,local-170,local-188,local-206,local-224,local-242,local-260,local-278,local-296,local-314,local-332,local-350
none|format|true|2000|d2cb7938be3f3f18|local-4,seed-9,local-14,local-19,seed-24,local-29,local-34,seed-39,local-44,local-49,seed-54,local-59,local-64,seed-69,local-74,local-79,seed-84,local-89,local-94,seed-99
none|format|false|2000|46018d3449355fbb|local-2,local-7,seed-12,local-17,local-22,seed-27,local-32,local-37,local-42,local-47,local-52,seed-57,local-62,local-67,local-72,local-77,local-82,seed-87,local-92,local-97
none|genre|true|2000|41d58e2f471bbb49|local-115,local-230,local-805,local-1495,local-1,local-19,local-37,local-55,local-73,local-91,local-109,local-127,local-145,local-163,local-181,local-199,local-217,local-235,local-271,local-289
none|genre|false|2000|36cb2b23329f9bd9|local-16,local-34,local-52,local-70,local-88,local-106,local-124,local-142,local-160,local-178,local-196,local-214,local-232,local-250,local-268,local-286,local-304,local-340,local-358,local-376
none|rating|true|2000|77b4a339ba2e0623|local-5,local-11,local-17,local-23,local-29,local-35,local-41,local-47,local-53,local-59,local-65,local-71,local-77,local-83,local-89,local-95,local-101,local-107,local-113,local-119
none|rating|false|2000|d9af9129dcedb615|local-1,local-7,local-13,local-19,local-25,local-31,local-37,local-43,local-49,local-55,local-61,local-67,local-73,local-79,local-85,local-91,local-97,local-103,local-109,local-115
none|plays|true|2000|72cc365b15a3b834|seed-6,local-25,seed-63,local-82,local-101,local-139,local-158,seed-177,local-215,seed-234,local-253,seed-291,local-310,local-329,local-367,local-386,seed-405,local-443,local-462,local-481
none|plays|false|2000|5c759c1de7ba069c|seed-0,local-4,local-8,seed-12,local-16,local-20,seed-24,local-28,local-32,seed-36,local-40,local-44,seed-48,local-52,local-56,seed-60,local-64,local-68,seed-72,local-76
liked|index|true|286|e2df0f41da7e9111|seed-0,local-7,local-14,seed-21,local-28,local-35,seed-42,local-49,local-56,seed-63,local-70,local-77,seed-84,local-91,local-98,seed-105,local-112,local-119,seed-126,local-133
liked|index|false|286|49f367656f367eca|seed-1995,local-1988,local-1981,seed-1974,local-1967,local-1960,seed-1953,local-1946,local-1939,seed-1932,local-1925,local-1918,seed-1911,local-1904,local-1897,local-1890,local-1883,local-1876,local-1869,local-1862
liked|title|true|286|5fd6fb1ad2623e44|seed-21,seed-84,seed-147,seed-210,seed-273,seed-336,seed-399,seed-462,seed-525,seed-588,seed-651,seed-714,seed-777,seed-840,seed-903,seed-1029,seed-1092,seed-1155,seed-1218,seed-1281
liked|title|false|286|c3efd5b1ad521349|local-35,local-98,local-224,local-287,local-350,local-413,local-476,local-539,local-602,local-665,local-728,local-791,local-854,local-917,local-980,local-1043,local-1106,local-1169,local-1232,local-1295
liked|duration|true|286|d0ddaaa16a646f93|seed-0,local-91,local-182,seed-273,local-364,local-455,seed-546,local-637,local-728,local-819,local-910,local-1001,local-1092,local-1183,local-1274,local-1365,local-1456,local-1547,local-1638,local-1729
liked|duration|false|286|fd2db14bd0b03ac7|local-77,seed-168,local-259,local-350,seed-441,local-532,local-623,seed-714,local-805,local-896,local-987,local-1078,local-1169,local-1260,local-1351,local-1442,local-1533,local-1624,local-1715,local-1806
liked|artist|true|286|075652097f41041f|local-805,local-91,local-217,local-343,local-469,local-595,local-721,local-847,local-973,local-1099,local-1225,local-1351,local-1477,local-1603,local-1729,local-1855,local-1981,local-1771,local-49,local-175
liked|artist|false|286|ecd0bce3b26d4011|local-98,local-224,local-350,local-476,local-602,local-728,local-854,local-980,local-1106,local-1232,local-1358,local-1484,local-1736,local-1862,local-1988,local-14,local-140,local-266,local-392,local-518
liked|album|true|286|075652097f41041f|local-805,local-91,local-217,local-343,local-469,local-595,local-721,local-847,local-973,local-1099,local-1225,local-1351,local-1477,local-1603,local-1729,local-1855,local-1981,local-1771,local-49,local-175
liked|album|false|286|ecd0bce3b26d4011|local-98,local-224,local-350,local-476,local-602,local-728,local-854,local-980,local-1106,local-1232,local-1358,local-1484,local-1736,local-1862,local-1988,local-14,local-140,local-266,local-392,local-518
liked|format|true|286|2b160df8c8de6163|local-14,local-49,seed-84,local-119,local-154,seed-189,local-224,local-259,seed-294,local-329,local-364,seed-399,local-434,local-469,seed-504,local-539,local-574,seed-609,local-644,local-679
liked|format|false|286|ce5a9f34ba014f0e|local-7,seed-42,local-77,local-112,seed-147,local-182,local-217,seed-252,local-287,local-322,seed-357,local-392,local-427,seed-462,local-497,local-532,seed-567,local-602,local-637,seed-672
liked|genre|true|286|18b56b4e066d2e7b|local-805,local-91,local-217,local-343,local-469,local-595,local-721,local-847,local-973,local-1099,local-1225,local-1351,local-1477,local-1603,local-1729,local-1855,local-1981,local-1771,local-49,local-175
liked|genre|false|286|a757fe6ec49b151a|local-70,local-196,local-448,local-574,local-700,local-826,local-952,local-1078,local-1204,local-1330,local-1456,local-1582,local-1708,local-1834,local-1960,local-322,local-1288,local-112,local-238,local-364
liked|rating|true|286|4450eaa5f9f11445|local-35,local-77,local-119,local-161,local-203,local-245,local-287,local-329,local-371,local-413,local-455,local-497,local-539,local-581,local-623,local-665,local-707,local-749,local-791,local-833
liked|rating|false|286|1ffa1cae5bd38020|local-7,local-49,local-91,local-133,local-175,local-217,local-259,local-301,local-343,local-385,local-427,local-469,local-511,local-553,local-595,local-637,local-679,local-721,local-763,local-805
liked|plays|true|286|f1f74e9b356aa4da|seed-63,local-329,seed-462,local-595,seed-861,local-994,local-1127,local-1393,local-1526,seed-1659,local-1925,seed-126,local-259,seed-525,local-658,local-791,local-1057,local-1190,seed-1323,local-1589
liked|plays|false|286|3b0d6a5a2a520c9c|seed-0,local-28,local-56,seed-84,local-112,local-140,seed-168,local-196,local-224,seed-252,local-280,local-308,seed-336,local-364,local-392,seed-420,local-448,local-476,seed-504,local-532
anh|index|true|52|9b8d99e03be96b3d|seed-0,local-46,seed-69,local-115,local-161,local-184,local-230,seed-276,local-299,seed-345,local-391,local-414,local-460,local-506,local-529,local-575,seed-621,local-644,seed-690,local-736
anh|index|false|52|2995f37009eba2cc|local-1955,local-1909,local-1886,local-1840,seed-1794,local-1771,seed-1725,local-1679,seed-1656,local-1610,local-1564,local-1541,local-1495,seed-1449,local-1426,seed-1380,local-1334,local-1311,local-1265,local-1219
anh|title|true|52|f86ec25a317398d0|seed-0,local-115,local-230,seed-345,local-460,local-575,seed-690,local-805,local-920,seed-1035,local-1150,local-1265,seed-1380,local-1495,local-1610,seed-1725,local-1840,local-1955,local-46,local-161
anh|title|false|52|9ed28fa59bb4001b|seed-69,local-184,local-299,seed-414,local-529,local-644,seed-759,local-874,local-989,local-1104,local-1219,local-1334,local-1449,local-1564,local-1679,seed-1794,local-1909,local-46,local-161,seed-276
anh|duration|true|52|16d5fe252186698c|seed-0,local-299,local-1196,local-1495,seed-1794,local-391,seed-690,local-989,local-1886,local-184,local-1081,seed-1380,local-1679,seed-276,local-575,local-874,local-1771,seed-69,seed-966,local-1265
anh|duration|false|52|ddd82446453a8e35|local-506,local-805,seed-1104,local-115,seed-414,seed-1311,local-1610,local-1909,seed-621,local-920,local-1219,local-230,local-529,local-1426,seed-1725,local-736,local-1035,local-1334,local-46,seed-345
anh|artist|true|52|ba2ae12a5e155d18|local-115,local-1081,seed-276,seed-1725,seed-759,local-1564,local-920,local-1886,local-391,seed-1035,seed-69,local-1679,local-1840,local-874,local-230,local-1196,local-805,local-1771,local-1219,seed-0
anh|artist|false|52|57d100bd6336eb05|local-506,local-184,local-1150,local-989,local-1955,seed-1311,seed-345,seed-1794,local-1426,local-460,local-299,local-1265,seed-621,seed-1104,local-1909,local-1334,local-46,local-851,seed-1656,seed-690
anh|album|true|52|8f587144b0044a06|local-115,local-805,local-1495,local-391,local-1081,local-1771,local-529,local-1219,local-1909,seed-0,seed-690,seed-1380,seed-276,seed-966,seed-1656,seed-414,local-1104,local-1794,seed-345,seed-1035
anh|album|false|52|580aecf15225bf0d|local-644,local-1334,local-506,local-1196,local-1886,local-230,local-920,local-1610,local-184,local-874,local-1564,local-46,local-736,local-1426,local-460,local-1150,local-1840,local-299,local-989,local-1679
anh|format|true|52|18d427bf34d335d3|seed-69,local-184,local-299,seed-414,local-529,local-644,seed-759,local-874,local-989,seed-1104,local-1219,local-1334,local-1449,local-1564,local-1679,seed-1794,local-1909,seed-0,local-115,local-230
anh|format|false|52|62c5b9b3620e43f8|local-46,local-161,seed-276,local-391,local-506,seed-621,local-736,local-851,seed-966,local-1081,local-1196,seed-1311,local-1426,local-1541,seed-1656,local-1771,local-1886,seed-0,local-115,local-230
anh|genre|true|52|92753c1c5916f45f|local-115,local-230,local-805,local-1495,local-391,local-1081,local-1196,local-1771,local-529,local-1219,local-1679,local-1909,seed-0,local-575,seed-690,seed-1380,local-1610,local-161,seed-276,seed-966
anh|genre|false|52|76ed75062cb5e703|local-184,local-299,local-874,local-989,local-1334,local-1564,local-46,local-506,local-736,local-851,local-1426,local-1886,local-460,local-920,local-1150,local-1265,local-1840,local-1955,seed-69,seed-759
anh|rating|true|52|4d329d73aaebf5e5|local-161,local-299,local-575,local-851,local-989,local-1265,local-1541,local-1679,local-1955,local-46,local-184,local-460,local-736,local-874,local-1150,local-1426,local-1564,local-1840,seed-69,seed-345
anh|rating|false|52|64ba62a171ab2836|local-115,local-391,local-529,local-805,local-1081,local-1219,local-1495,local-1771,local-1909,local-230,local-506,local-644,local-920,local-1196,local-1334,local-1610,local-1886,seed-69,seed-345,seed-621
anh|plays|true|52|5792b38455098e0d|seed-690,seed-69,local-506,seed-759,local-575,seed-1449,local-1886,local-391,local-1265,local-1081,local-1955,local-1334,local-1771,local-1150,local-529,seed-966,seed-345,local-1219,local-161,seed-1035
anh|plays|false|52|64b5329eac14f0d4|seed-0,local-184,seed-276,local-460,local-644,local-736,local-920,seed-1104,local-1196,local-1380,local-1564,local-1656,local-1840,local-874,seed-1311,seed-621,local-1495,local-805,local-1679,local-115
flac|index|true|800|1e1af627d62b60ad|seed-0,seed-3,local-5,local-8,local-10,local-13,seed-15,seed-18,local-20,local-23,local-25,local-28,seed-30,seed-33,local-35,local-38,local-40,local-43,seed-45,seed-48
flac|index|false|800|d2acbc86c1370c86|seed-1998,seed-1995,local-1993,local-1990,local-1988,local-1985,seed-1983,seed-1980,local-1978,local-1975,local-1973,local-1970,seed-1968,seed-1965,local-1963,local-1960,local-1958,local-1955,seed-1953,local-1950
flac|title|true|800|92401cee890f5218|seed-3,seed-30,seed-48,seed-75,seed-93,seed-120,seed-165,seed-183,seed-210,seed-228,seed-255,seed-273,seed-300,seed-318,seed-363,seed-390,seed-408,seed-435,seed-453,seed-480
flac|title|false|800|7fe2d8cba1dbd41d|local-8,local-35,local-53,local-80,local-98,local-125,local-143,local-170,local-188,local-215,local-233,local-260,local-278,local-305,local-323,local-350,local-395,local-413,local-440,local-458
flac|duration|true|800|96cd6afc2649fb53|seed-0,local-13,local-65,seed-78,local-130,local-143,seed-195,local-208,local-260,seed-273,local-325,local-338,seed-390,local-403,local-455,seed-468,local-520,local-533,seed-585,local-598
flac|duration|false|800|dbabb81054bf29c8|local-25,local-38,seed-90,local-103,local-155,seed-168,local-220,local-233,seed-285,local-298,local-350,seed-363,local-415,local-428,seed-480,local-493,local-545,seed-558,local-610,local-623
flac|artist|true|800|12e6844029e0cc28|local-115,local-73,local-325,local-703,local-955,local-1333,local-1585,local-1963,local-283,local-535,local-913,local-1165,local-1543,local-1795,local-493,local-745,local-1123,local-1375,local-1753,seed-318
flac|artist|false|800|65abba8148cc1ce6|local-170,local-548,local-800,local-1178,local-1430,local-1808,local-338,local-590,local-968,local-1220,local-1598,local-1850,local-128,local-380,local-758,local-1010,local-1388,local-1640,local-268,local-520
flac|album|true|800|c0db9ae4297fbeae|local-115,local-805,local-1495,local-55,local-73,local-145,local-163,local-235,local-325,local-343,local-415,local-433,local-505,local-523,local-595,local-613,local-685,local-703,local-775,local-793
flac|album|false|800|530f21fbb998a012|local-8,local-80,local-98,local-170,local-188,local-260,local-278,local-350,local-440,local-458,local-530,local-548,local-620,local-638,local-710,local-728,local-800,local-818,local-890,local-908
flac|format|true|800|eecf9d635a88f06f|seed-3,local-8,local-13,seed-18,local-23,local-28,seed-33,local-38,local-43,seed-48,local-53,local-58,seed-63,local-68,local-73,seed-78,local-83,local-88,seed-93,local-98
flac|format|false|800|3692825493cb5e97|seed-0,local-5,local-10,seed-15,local-20,local-25,seed-30,local-35,local-40,seed-45,local-50,local-55,seed-60,local-65,local-70,seed-75,local-80,local-85,seed-90,local-95
flac|genre|true|800|729b26ae9d725116|local-115,local-230,local-805,local-1495,local-55,local-73,local-145,local-163,local-235,local-325,local-343,local-415,local-433,local-505,local-523,local-595,local-613,local-685,local-703,local-775
flac|genre|false|800|428e920a0f450a77|local-70,local-88,local-160,local-178,local-250,local-268,local-340,local-358,local-430,local-448,local-520,local-538,local-610,local-628,local-700,local-718,local-790,local-808,local-880,local-898
flac|rating|true|800|9c918f3864448f45|local-5,local-23,local-35,local-53,local-65,local-83,local-95,local-113,local-125,local-143,local-155,local-173,local-185,local-203,local-215,local-233,local-245,local-263,local-275,local-293
flac|rating|false|800|b112749823acaf75|local-13,local-25,local-43,local-55,local-73,local-85,local-103,local-115,local-133,local-145,local-163,local-175,local-193,local-205,local-223,local-235,local-253,local-265,local-283,local-295
flac|plays|true|800|17ba7c2603c9d215|local-25,seed-63,local-158,local-215,local-253,local-310,seed-405,local-443,local-538,local-595,seed-633,seed-690,local-785,local-823,seed-918,seed-975,local-1013,local-1070,local-1165,seed-1203
flac|plays|false|800|b20c56ceda237425|seed-0,local-8,local-20,local-28,local-40,seed-48,seed-60,local-68,local-80,local-88,local-100,seed-108,seed-120,local-128,local-140,local-148,local-160,seed-168,seed-180,local-188
rate3|index|true|999|705b11d91022de5b|seed-3,local-4,local-5,seed-9,local-10,local-11,seed-15,local-16,local-17,seed-21,local-22,local-23,seed-27,local-28,local-29,seed-33,local-34,local-35,seed-39,local-40
rate3|index|false|999|b4ac89b6e2758189|local-1997,local-1996,seed-1995,local-1991,local-1990,seed-1989,local-1985,local-1984,seed-1983,local-1979,local-1978,seed-1977,local-1973,local-1972,seed-1971,local-1967,local-1966,seed-1965,local-1961,local-1960
rate3|title|true|999|84d79a5e0da9ba47|seed-3,seed-21,seed-39,seed-57,seed-75,seed-93,seed-111,seed-129,seed-147,seed-165,seed-183,seed-201,seed-219,seed-237,seed-255,seed-273,seed-291,seed-309,seed-327,seed-363
rate3|title|false|999|761e43143ffb76ec|local-17,local-35,local-53,local-71,local-89,local-107,local-125,local-143,local-179,local-197,local-215,local-233,local-251,local-269,local-287,local-305,local-323,local-341,local-359,local-377
rate3|duration|true|999|524bf130395f6663|seed-39,local-52,local-65,seed-117,local-130,local-143,seed-195,local-208,local-221,seed-273,local-286,local-299,seed-351,local-364,local-377,seed-429,local-442,local-455,seed-507,local-520
rate3|duration|false|999|b18212f32e7cbd08|seed-51,local-64,local-77,seed-129,local-142,local-155,seed-207,local-220,local-233,seed-285,local-298,local-311,seed-363,local-376,local-389,seed-441,local-454,local-467,seed-519,local-532
rate3|artist|true|999|b0b36ef6c80a10db|seed-3,seed-129,seed-255,seed-381,seed-507,seed-633,seed-885,seed-1011,seed-1137,seed-1263,seed-1389,seed-1515,seed-1641,seed-1767,seed-1893,seed-1725,seed-45,seed-171,seed-297,seed-423
rate3|artist|false|999|838e811b87849437|local-16,local-142,local-268,local-394,local-520,local-646,local-772,local-898,local-1024,local-1276,local-1402,local-1528,local-1654,local-1780,local-1906,local-184,local-58,local-310,local-436,local-562
rate3|album|true|999|85d7f89b072f5d73|seed-3,seed-21,seed-39,seed-57,seed-75,seed-93,seed-111,seed-129,seed-147,seed-165,seed-183,seed-201,seed-219,seed-237,seed-255,seed-273,seed-291,seed-309,seed-327,seed-363
rate3|album|false|999|cefddb92cb66c8bb|local-16,local-34,local-52,local-70,local-88,local-106,local-124,local-142,local-160,local-178,local-196,local-214,local-232,local-250,local-268,local-286,local-304,local-340,local-358,local-376
rate3|format|true|999|acfac6126bd2ed1b|local-4,seed-9,local-29,local-34,seed-39,local-59,local-64,seed-69,local-89,local-94,seed-99,local-119,local-124,seed-129,local-149,local-154,seed-159,local-179,local-184,seed-189
rate3|format|false|999|328c7287bf73a062|local-17,local-22,seed-27,local-47,local-52,seed-57,local-77,local-82,seed-87,local-107,local-112,seed-117,local-137,local-142,seed-147,local-167,local-172,seed-177,local-197,local-202
rate3|genre|true|999|efba3b923381fb58|local-83,local-209,local-335,local-461,local-587,local-839,local-965,local-1091,local-1217,local-1343,local-1469,local-1595,local-1721,local-1847,local-1973,local-1679,local-713,local-41,local-167,local-293
rate3|genre|false|999|9342b1fc11b494a2|local-16,local-34,local-52,local-70,local-88,local-106,local-124,local-142,local-160,local-178,local-196,local-214,local-232,local-250,local-268,local-286,local-304,local-340,local-358,local-376
rate3|rating|true|999|b15930304fcb2b59|local-5,local-11,local-17,local-23,local-29,local-35,local-41,local-47,local-53,local-59,local-65,local-71,local-77,local-83,local-89,local-95,local-101,local-107,local-113,local-119
rate3|rating|false|999|b9d27aea12610e6e|seed-3,seed-9,seed-15,seed-21,seed-27,seed-33,seed-39,seed-45,seed-51,seed-57,seed-63,seed-69,seed-75,seed-81,seed-87,seed-93,seed-99,seed-105,seed-111,seed-117
rate3|plays|true|999|94291936b5d146e6|seed-63,local-82,local-101,seed-177,local-215,seed-291,local-310,local-329,seed-405,local-443,seed-519,local-538,local-557,seed-633,local-671,seed-747,local-766,local-785,seed-861,local-899
rate3|plays|false|999|e491bef11c519169|local-4,local-16,local-28,local-40,local-52,local-64,local-76,local-88,local-100,local-112,local-124,local-136,local-148,local-160,local-172,local-184,local-196,local-208,local-220,local-232
";

#[test]
fn tracks_match_old_order() {
    let lib = oracle_library("oracle");
    let lines: Vec<&str> = GOLDEN.lines().filter(|l| !l.is_empty()).collect();
    assert_eq!(lines.len(), FILTERS.len() * SORTS.len() * 2);
    for line in lines {
        let p: Vec<&str> = line.split('|').collect();
        assert_eq!(p.len(), 6, "bad golden row: {line}");
        let (filter, sname, asc, total, digest, first20) = (p[0], p[1], p[2].parse::<bool>().unwrap(), p[3].parse::<usize>().unwrap(), p[4], p[5]);
        let view = make_view(filter, sort_by_name(sname), asc);
        let ids = query_ids(&lib, &view.to_query());
        assert!(total > 0 && ids.len() == total, "{filter}/{sname}/{asc}: count");
        assert_eq!(digest_ids(&ids), digest, "{filter}/{sname}/{asc}: digest");
        assert_eq!(ids.iter().take(20).cloned().collect::<Vec<_>>().join(","), first20, "{filter}/{sname}/{asc}: first 20");
    }
}

#[test]
fn focus_facets_match_old_counts() {
    let lib = oracle_library("facets");
    // The old Focus panel: formats upper-cased by name; the 10 biggest resolved genres, then by name.
    let mut formats = BTreeMap::<String, u64>::new();
    let mut genre_counts = BTreeMap::<String, u64>::new();
    for tr in &lib.tracks {
        *formats.entry(tr.format.to_uppercase()).or_default() += 1;
        *genre_counts.entry(resolve_track_genre(tr)).or_default() += 1;
    }
    let mut genres: Vec<(String, u64)> = genre_counts.into_iter().collect();
    genres.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    genres.truncate(10);
    let albums = crate::library_logic::album_index_groups(&lib.tracks).len() as u64;
    let old = LibraryFacets { total: lib.tracks.len() as u64, formats: formats.into_iter().collect(), genres, albums };
    assert_eq!(lib.store.library_facets().unwrap(), old);
}

#[test]
fn detail_tab_lists_the_old_album_siblings() {
    let lib = oracle_library("siblings");
    for seed in [&lib.tracks[1], &lib.tracks[805], &lib.tracks[1999]] {
        let old: Vec<String> = lib.tracks.iter().filter(|t| t.cluster_key() == seed.cluster_key()).map(|t| t.id.clone()).collect();
        let q = LibraryQuery { album_key: Some(seed.cluster_key()), sort: QuerySort::Index, ..LibraryQuery::default() };
        assert_eq!(super::detail_tabs::album_query(seed), q);
        assert_eq!(query_ids(&lib, &q), old, "{}", seed.id);
    }
}
