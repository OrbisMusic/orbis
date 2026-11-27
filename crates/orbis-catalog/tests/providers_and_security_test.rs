use orbis_catalog::providers::{archive, openverse, rank_items, wikimedia};
use orbis_catalog::security::{build_download_path, is_allowed_host, sanitize_component, validate_allowed_url};
use orbis_catalog::{AudioFormat, OnlineSource};
use std::path::Path;

#[test]
fn url_allowlist_blocks_ssrf_http_ip_and_credentials() {
    assert!(validate_allowed_url("https://archive.org/download/item/track.flac").is_ok());
    assert!(validate_allowed_url("https://dn721703.ca.archive.org/0/items/x/a.flac").is_ok());
    assert!(validate_allowed_url("https://prod-1.storage.jamendo.com/?trackid=1&format=mp32").is_ok());
    assert!(validate_allowed_url("https://upload.wikimedia.org/wikipedia/commons/a/b/c.ogg").is_ok());

    assert!(validate_allowed_url("http://archive.org/download/x.flac").is_err(), "plain HTTP must fail");
    assert!(validate_allowed_url("https://127.0.0.1/secret").is_err(), "loopback IP must fail");
    assert!(validate_allowed_url("https://169.254.169.254/latest/meta-data").is_err(), "metadata IP must fail");
    assert!(validate_allowed_url("https://evil.example.com/track.mp3").is_err(), "unlisted host must fail");
    assert!(validate_allowed_url("https://archive.org.evil.com/x.flac").is_err(), "suffix spoof must fail");
    assert!(validate_allowed_url("https://user:pass@archive.org/x.flac").is_err(), "credentials must fail");
    assert!(!is_allowed_host("localhost"));
}

#[test]
fn path_sanitizer_neutralizes_traversal_and_illegal_chars() {
    let base = Path::new("/tmp/orbis-dl");
    let path = build_download_path(base, "../../etc", "passwd/..\\root", "a:b*c?d<e>f|g", Some(3), "FLAC")
        .expect("safe download path");
    assert!(path.starts_with(base), "path must remain inside base dir: {path:?}");
    let s = path.to_string_lossy();
    assert!(!s.contains(".."), "no parent traversal allowed: {s}");
    assert!(s.ends_with(".flac"));
    assert_eq!(sanitize_component("...", "Fallback"), "Fallback");
}

#[test]
fn archive_search_and_metadata_pair_lossless_master_with_light_preview() {
    let search_json = r#"{
        "response": {
            "docs": [
                {
                    "identifier": "MusopenCollectionAsFlac",
                    "title": "Musopen Bach Goldberg",
                    "creator": ["Shelley Katz", "Musopen"],
                    "licenseurl": "https://creativecommons.org/publicdomain/mark/1.0/",
                    "collection": ["musopen", "audio_music"],
                    "format": ["Flac", "VBR MP3", "Ogg Vorbis"]
                },
                {
                    "identifier": "mp3-only-item",
                    "title": "Demo Song",
                    "creator": "Indie Band",
                    "collection": "netlabels",
                    "format": ["VBR MP3"]
                }
            ]
        }
    }"#;
    let all = archive::parse_search_json(search_json, false).expect("parse archive search");
    assert_eq!(all.len(), 2);
    assert_eq!(all[0].format, AudioFormat::Flac);
    assert_eq!(all[0].license.label, "Public Domain");
    assert!(all[0].is_release);
    assert!(all[0].download_url.is_none());

    let lossless = archive::parse_search_json(search_json, true).expect("parse lossless only");
    assert_eq!(lossless.len(), 1);

    let meta_json = r#"{
        "metadata": { "title": "Goldberg Variations", "creator": "J.S. Bach" },
        "files": [
            { "name": "01 Aria.flac", "format": "24bit Flac", "length": "04:52", "size": "28400000", "track": "1/32", "title": "Aria" },
            { "name": "01 Aria.mp3", "format": "VBR MP3", "length": "292.0", "size": "4800000", "track": "1" },
            { "name": "cover.jpg", "format": "JPEG" }
        ]
    }"#;
    let tracks = archive::parse_release_metadata(meta_json, "MusopenCollectionAsFlac").expect("parse meta");
    assert_eq!(tracks.len(), 1);
    assert_eq!(tracks[0].format, AudioFormat::Flac24);
    assert_eq!(tracks[0].preview_format, AudioFormat::Mp3);
    assert_eq!(tracks[0].track_num, Some(1));
    assert_eq!(tracks[0].duration_sec, Some(292.0));
    assert!(tracks[0].download_url.ends_with("/01%20Aria.flac"));
    assert!(tracks[0].preview_url.ends_with("/01%20Aria.mp3"));
}

#[test]
fn openverse_and_wikimedia_parsers_clean_metadata_and_rank_lossless_higher() {
    let ov_json = r#"{
        "results": [{
            "id": "1a799f3d",
            "title": "Jingle Jazz",
            "creator": "Quantum Jazz",
            "duration": 538000,
            "thumbnail": "https://api.openverse.org/v1/audio/1a799f3d/thumb/",
            "url": "https://prod-1.storage.jamendo.com/?trackid=355482&format=mp32",
            "license": "by-sa",
            "license_version": "3.0",
            "filetype": "mp32",
            "genres": ["jazz"],
            "audio_set": { "title": "Hand In Space" }
        }]
    }"#;
    let mut items = openverse::parse_search_json(ov_json).expect("parse openverse");
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].source, OnlineSource::Jamendo);
    assert_eq!(items[0].album, "Hand In Space");
    assert_eq!(items[0].duration_sec, Some(538.0));
    assert_eq!(items[0].license.label, "CC BY-SA 3.0");

    let wm_json = r#"{
        "query": { "pages": { "99": {
            "pageid": 99,
            "index": 1,
            "title": "File:Jazz_Nocturne_Master.flac",
            "imageinfo": [{
                "url": "https://upload.wikimedia.org/wikipedia/commons/a/b/Jazz_Nocturne_Master.flac",
                "size": 18200000,
                "duration": 210.5,
                "mime": "audio/flac",
                "extmetadata": {
                    "Artist": { "value": "<a href=\"x\">Clara &amp; Ensemble</a>" },
                    "LicenseShortName": { "value": "CC BY-SA 4.0" }
                }
            }]
        }}}
    }"#;
    let wm_items = wikimedia::parse_search_json(wm_json, true).expect("parse wikimedia");
    assert_eq!(wm_items.len(), 1);
    assert_eq!(wm_items[0].title, "Jazz Nocturne Master");
    assert_eq!(wm_items[0].artist, "Clara & Ensemble");
    assert_eq!(wm_items[0].format, AudioFormat::Flac);

    items.extend(wm_items);
    rank_items(&mut items, "jazz");
    assert_eq!(items[0].format, AudioFormat::Flac, "lossless matching query should outrank lossy");
}
