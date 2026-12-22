use super::*;

#[test]
fn ai_identity_reads_recognised_recording_and_skips_placeholders() {
    let raw = r#"```json
{"identified":{"artist":"Bond","title":"Viva!","album":"Born"},"release_year":2000}
```"#;
    assert_eq!(ai_identity(raw), Some(("Bond".into(), "Viva!".into(), Some("Born".into()))));
    assert_eq!(ai_identity(r#"{"identified":{"artist":"Bond","title":"Viva!","album":null}}"#), Some(("Bond".into(), "Viva!".into(), None)));
    assert_eq!(ai_identity(r#"{"identified":{"artist":"...","title":"Viva!"}}"#), None);
    assert_eq!(ai_identified_name(r#"{"identified_name":"Bond","tagline":"x"}"#), Some("Bond".into()));
    assert_eq!(ai_identified_name(r#"{"identified_name":null}"#), None);
    assert_eq!(ai_identified_name(r#"{"identified_name":"..."}"#), None);
    assert_eq!(
        ai_identified_release(r#"{"album":{"identified":{"artist":"Bond","album":"Explosive: The Best of Bond"}},"tracks":[]}"#),
        Some(("Bond".into(), "Explosive: The Best of Bond".into()))
    );
    assert_eq!(ai_identified_release(r#"{"identified":{"artist":"Bond","album":null}}"#), None);
    assert_eq!(ai_identity(r#"{"release_year":2000}"#), None);
}

#[test]
fn catalog_credits_put_album_credits_everywhere_and_recording_credits_on_their_track() {
    let tr = |id: &str| Track {
        id: id.into(),
        title: id.into(),
        album: String::new(),
        artist: String::new(),
        genre: String::new(),
        duration: 300.0,
        sample_rate: 44_100,
        bit_depth: 16,
        format: "FLAC".into(),
        is_lossy: false,
        is_dsd: false,
        wave: vec![],
        cover_path: None,
        audio_path: std::path::PathBuf::new(),
    };
    let mc = |name: &str, role: &str| MetadataCredit { name: name.into(), role: role.into(), instrument: None };
    let ot = |title: &str, credits| OnlineTrack { title: title.into(), duration_secs: Some(300.0), credits, ..Default::default() };
    let rel = OnlineRelease {
        credits: vec![mc("Teo Macero", "producer"), mc("Someone", "photography")],
        tracks: vec![ot("So What", vec![mc("Fred Plaut", "recording")]), ot("Blue in Green", vec![mc("Bill Evans", "performer"), mc("Gil Evans", "arranger")])],
        ..Default::default()
    };
    let got = catalog_credits(&rel, &[tr("So What"), tr("Blue in Green")]);
    let has = |tid: &str, who: &str, role| got.iter().any(|c| c.track_id == tid && c.person == who && c.role == role);
    assert!(has("So What", "Teo Macero", CreditRole::Producer) && has("Blue in Green", "Teo Macero", CreditRole::Producer));
    assert!(has("So What", "Fred Plaut", CreditRole::Engineer) && !has("Blue in Green", "Fred Plaut", CreditRole::Engineer));
    assert!(has("Blue in Green", "Bill Evans", CreditRole::Soloist) && !has("So What", "Bill Evans", CreditRole::Soloist));
    assert!(has("Blue in Green", "Gil Evans", CreditRole::Arranger) && !has("Blue in Green", "Gil Evans", CreditRole::Composer));
    assert!(!got.iter().any(|c| c.person == "Someone"));
}

#[test]
fn ai_tracklist_drops_placeholders_and_pins_library_tracks() {
    let tr = |id: &str, title: &str| Track {
        id: id.into(),
        title: title.into(),
        album: String::new(),
        artist: String::new(),
        genre: String::new(),
        duration: 300.0,
        sample_rate: 44_100,
        bit_depth: 16,
        format: "FLAC".into(),
        is_lossy: false,
        is_dsd: false,
        wave: vec![],
        cover_path: None,
        audio_path: std::path::PathBuf::new(),
    };
    let e = |n: u16, title: &str| OnlineTrackInfo { track_id: "bogus".into(), title: title.into(), track_number: Some(n), disc_number: Some(1), isrc: None };
    let mut album = AlbumMetadata { tracklist: vec![e(1, "..."), e(1, "Giấc Mơ Có Thật"), e(8, "Quên Một Cuộc Tình")], ..Default::default() };
    link_ai_tracklist(&mut album, &[tr("q", "Quên Một Cuộc Tình")]);
    let got: Vec<(&str, &str)> = album.tracklist.iter().map(|e| (e.title.as_str(), e.track_id.as_str())).collect();
    assert_eq!(got, [("Giấc Mơ Có Thật", ""), ("Quên Một Cuộc Tình", "q")]);

    // A catalog hit whose song lookup failed keeps the AI tracklist instead of wiping it.
    apply_release(&mut album, &OnlineRelease::default(), None, &[tr("q", "Quên Một Cuộc Tình")]);
    assert_eq!(album.tracklist.len(), 2);
}

#[tokio::test]
async fn builtin_provider_rejects_foreign_host() {
    let res =
        call_metadata_api(AiApiProvider::OpenAi, "https://evil.example.com/v1/chat/completions", "m", Some("sk-secret"), "s", "u", Duration::from_secs(1))
            .await;
    assert!(res.is_err_and(|e| e.to_string().contains("api.openai.com")));
}
