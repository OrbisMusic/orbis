use orbis_control::OrbisCore;
use orbis_deck::{DeckSandbox, DeckStore, DeckTheme};
use orbis_library::ArtworkStore;
use orbis_types::{
    ColorMode, DeckThemeId, DspConfig, LensCriteria, OrbisCommand, OrbisResponse, PlaybackPolicy,
    Track, VolumeMode,
};
use orbis_ui::core_facade::CoreAudioFacade;
use orbis_ui::deck_layout_host::layout_has_sidebar;
use orbis_ui::deck_materializer::apply_deck_theme;
use orbis_ui::tag_editor_modal::TagEditorState;
use orbis_ui::theme::Palette;
use orbis_ui::thumb_cache::resolve_thumbnail;
use std::path::PathBuf;

fn write_test_wav(path: &std::path::Path, sr: u32, secs: u32) {
    let samples = (sr * secs * 2) as usize;
    let data_bytes = (samples * 2) as u32;
    let mut out = Vec::with_capacity(44 + data_bytes as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_bytes).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16_u32.to_le_bytes());
    out.extend_from_slice(&1_u16.to_le_bytes()); // PCM
    out.extend_from_slice(&2_u16.to_le_bytes()); // stereo
    out.extend_from_slice(&sr.to_le_bytes());
    out.extend_from_slice(&(sr * 4).to_le_bytes());
    out.extend_from_slice(&4_u16.to_le_bytes());
    out.extend_from_slice(&16_u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_bytes.to_le_bytes());
    out.resize(44 + data_bytes as usize, 0);
    std::fs::write(path, out).expect("write test wav");
}

fn sample_tracks(dir: &std::path::Path) -> Vec<Track> {
    let wav = dir.join("so_what.wav");
    write_test_wav(&wav, 48_000, 2);
    vec![
        Track {
            id: "tr-flac".into(),
            title: "So What".into(),
            album: "Kind of Blue".into(),
            artist: "Miles Davis".into(),
            genre: "Jazz".into(),
            duration: 540.0,
            sample_rate: 96_000,
            bit_depth: 24,
            format: "FLAC".into(),
            is_lossy: false,
            is_dsd: false,
            wave: vec![120; 32],
            cover_path: None,
            audio_path: wav,
        },
        Track {
            id: "tr-dsd".into(),
            title: "Blue in Green".into(),
            album: "Kind of Blue (DSD64)".into(),
            artist: "Miles Davis".into(),
            genre: "Jazz".into(),
            duration: 320.0,
            sample_rate: 2_822_400,
            bit_depth: 1,
            format: "DSD64".into(),
            is_lossy: false,
            is_dsd: true,
            wave: vec![90; 32],
            cover_path: None,
            audio_path: dir.join("missing-dsd.dsf"),
        },
    ]
}

#[test]
fn core_facade_drives_queue_editions_lens_search_decks_and_dop_interlock() {
    let dir = std::env::temp_dir().join(format!("orbis-ui-core-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    let tracks = sample_tracks(&dir);
    let core = OrbisCore::start(&dir, tracks).expect("OrbisCore starts");
    let mut facade = CoreAudioFacade::from_handle(core, false);

    // 1. SetQueue & EnqueueNext policy preserves currently playing slot.
    facade.set_queue(vec!["tr-flac".into()], 0, true, 0.0);
    if let OrbisResponse::Snapshot(snap) = facade.send(OrbisCommand::PlayTrack {
        track_id: "tr-dsd".into(),
        policy: PlaybackPolicy::EnqueueNext,
    }) {
        assert_eq!(
            snap.queue_ids,
            vec!["tr-flac".to_string(), "tr-dsd".to_string()]
        );
        assert_eq!(snap.slot, 0);
    } else {
        panic!("expected Snapshot response for PlayTrack");
    }

    // 2. Hardware-safe DoP interlock blocks software volume & non-identity DSP on DSD Fixed mode.
    facade.set_queue(vec!["tr-dsd".into()], 0, false, 0.0);
    let _ = facade.send(OrbisCommand::SetVolumeMode {
        mode: VolumeMode::Fixed,
    });
    assert!(matches!(
        facade.send(OrbisCommand::SetVolume { volume: 40 }),
        OrbisResponse::Error { ref code, .. } if code == "dop_volume_locked"
    ));
    assert!(matches!(
        facade.send(OrbisCommand::ApplyDsp { config: DspConfig::warm_late_night() }),
        OrbisResponse::Error { ref code, .. } if code == "dop_dsp_locked"
    ));

    // 3. SeaQuery Lens & Tantivy Search work through CoreAudioFacade.
    let lens = facade.send(OrbisCommand::QueryLens {
        criteria: LensCriteria {
            include_formats: vec!["FLAC".into()],
            limit: 20,
            ..Default::default()
        },
    });
    assert!(matches!(lens, OrbisResponse::Lens(r) if r.total_tracks >= 1));

    let search = facade.send(OrbisCommand::Search {
        query: "Miles".into(),
        limit: 10,
    });
    assert!(matches!(search, OrbisResponse::Search(hits) if !hits.is_empty()));

    // 4. Editions listing + Deck switching & safe reset.
    assert!(matches!(
        facade.send(OrbisCommand::ListEditions { cluster_key: None }),
        OrbisResponse::Editions(_)
    ));
    assert!(matches!(
        facade.send(OrbisCommand::SwitchDeck { deck_id: "analog-vu-rack".into() }),
        OrbisResponse::Snapshot(s) if s.active_deck == "analog-vu-rack"
    ));
    assert!(matches!(
        facade.send(OrbisCommand::ResetDeckSafe),
        OrbisResponse::Snapshot(s) if s.active_deck == "studio-reference"
    ));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn deck_materializer_theme_sandbox_vimage_and_lru_eviction_work() {
    let dir = std::env::temp_dir().join(format!("orbis-ui-deck-thumb-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    // 1. DeckStore + apply_deck_theme + rquickjs sandbox render.
    let store = DeckStore::open(&dir).expect("DeckStore opens");
    let bundle = store.load("analog-vu-rack");
    let base = Palette::from_theme(DeckThemeId::ObsidianLavender, ColorMode::Dark);
    let themed = apply_deck_theme(base, "analog-vu-rack", &bundle.theme, false);
    assert_ne!(
        themed.accent, base.accent,
        "deck theme accent must override base palette"
    );
    let custom = DeckTheme {
        accent_hex: 0xFF8800,
        ..Default::default()
    };
    let custom_pal = apply_deck_theme(base, "custom-deck", &custom, false);
    assert!(custom_pal.accent.r > 0.95 && custom_pal.accent.g > 0.5 && custom_pal.accent.b < 0.05);

    let js = r#"function render(s) { return { type: "text", value: "Deck: " + s.trackTitle }; }"#;
    let res = DeckSandbox::default().render_widget(js, r#"{"trackTitle":"Blue Hour"}"#);
    assert!(!res.tripped);
    assert!(
        matches!(res.node, orbis_deck::VirtualNode::Text { ref value, .. } if value == "Deck: Blue Hour")
    );

    // 2. vImage-accelerated 320px thumbnail generation + graceful nonexistent fallback.
    let src_png = dir.join("cover_src.png");
    let img = image::RgbaImage::from_fn(400, 400, |x, y| {
        image::Rgba([(x % 255) as u8, (y % 255) as u8, 180, 255])
    });
    img.save(&src_png).expect("write test png");
    let thumb = resolve_thumbnail(&src_png, false);
    assert!(thumb.exists());
    let decoded = image::open(&thumb).expect("decode thumb");
    assert!(decoded.width() <= 320 && decoded.height() <= 320);

    let missing = PathBuf::from("/nonexistent/orbis_cover.png");
    assert_eq!(resolve_thumbnail(&missing, false), missing);

    // 3. ArtworkStore enforces 48MB LRU eviction cap.
    let mut art = ArtworkStore::new(&dir.join("lru")).expect("ArtworkStore opens");
    let chunk = vec![0xAB_u8; 10 * 1024 * 1024]; // 10 MiB each
    for i in 0..6 {
        art.insert_lru(format!("k{i}"), chunk.clone());
    }
    assert!(
        art.used_bytes() <= 48 * 1024 * 1024,
        "LRU exceeded 48MB cap: {}",
        art.used_bytes()
    );

    // 4. Recursive DeckLayout sidebar detection & TagEditorState diff generation.
    assert!(layout_has_sidebar(&store.load("studio-reference").layout));
    assert!(!layout_has_sidebar(&store.load("compact-bar").layout));
    let right_dock_json = r#"{"id":"personal/right","name":"Right","root":{"kind":"split","id":"r","direction":"vertical","ratio":0.8,"visible":true,"children":[{"kind":"dock","id":"d","side":"right","size_px":240,"visible":true,"child":{"kind":"slot","id":"s","slot":"sidebar","visible":true}}]}}"#;
    assert!(layout_has_sidebar(
        &orbis_deck::DeckLayout::from_json_or_safe(right_dock_json)
    ));

    let sample = sample_tracks(&dir)[0].clone();
    let mut ed = TagEditorState::from_track(&sample);
    assert!(ed.build_patch(&sample).is_none());
    ed.title = "So What (Remastered)".into();
    let patch = ed
        .build_patch(&sample)
        .expect("title change produces patch");
    assert_eq!(patch.title.as_deref(), Some("So What (Remastered)"));
    assert!(patch.artist.is_none());

    let _ = std::fs::remove_dir_all(&dir);
}
