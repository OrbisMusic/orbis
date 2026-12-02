use orbis_control::OrbisCore;
use orbis_deck::{DeckSandbox, DeckStore, DeckTheme};
use orbis_library::ArtworkStore;
use orbis_types::{ColorMode, DeckThemeId, DspConfig, LensCriteria, OrbisCommand, OrbisResponse, PlaybackPolicy, QueueEdit, QueueFill, Track, VolumeMode};
use orbis_ui::core_facade::CoreAudioFacade;
use orbis_ui::deck_materializer::apply_deck_theme;
use orbis_ui::shell_host::tree_has_slot;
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

fn replace(facade: &CoreAudioFacade, ids: &[&str], pos: u64, autoplay: bool) -> orbis_types::CoreSnapshot {
    let ids = ids.iter().map(|s| s.to_string()).collect();
    match facade.send(OrbisCommand::ReplaceQueue { fill: QueueFill::Ids { ids, pos, shuffle_seed: None }, autoplay, start_sec: 0.0 }) {
        OrbisResponse::Snapshot(s) => s,
        other => panic!("expected a snapshot, got {other:?}"),
    }
}

fn snap(facade: &CoreAudioFacade, cmd: OrbisCommand) -> orbis_types::CoreSnapshot {
    match facade.send(cmd) {
        OrbisResponse::Snapshot(s) => s,
        other => panic!("expected a snapshot, got {other:?}"),
    }
}

fn cur(s: &orbis_types::CoreSnapshot) -> String {
    s.current_track.as_ref().map(|t| t.id.clone()).unwrap_or_default()
}

/// The UI's queue operations as the core now runs them, on a 2,000-track queue; expected values follow the old
/// Vec rules (queue/ops.rs before Phase 3).
#[test]
fn queue_commands_keep_the_old_vec_behaviour_on_a_big_queue() {
    let dir = std::env::temp_dir().join(format!("orbis-ui-queue-parity-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let wav = dir.join("t.wav");
    write_test_wav(&wav, 8_000, 30);
    let ids: Vec<String> = (0..2000).map(|i| format!("t{i:04}")).collect();
    let tracks: Vec<Track> = ids
        .iter()
        .map(|id| Track {
            id: id.clone(),
            title: id.clone(),
            album: format!("Album {}", &id[..3]),
            artist: "A".into(),
            genre: "Jazz".into(),
            duration: 30.0,
            sample_rate: 8_000,
            bit_depth: 16,
            format: "WAV".into(),
            is_lossy: false,
            is_dsd: false,
            wave: Vec::new(),
            cover_path: None,
            audio_path: wav.clone(),
        })
        .collect();
    let facade = CoreAudioFacade::from_handle(OrbisCore::start(&dir, tracks).unwrap(), false);
    let all: Vec<&str> = ids.iter().map(String::as_str).collect();

    let s = replace(&facade, &all, 10, true);
    assert_eq!((s.queue_len, s.slot, cur(&s).as_str(), s.upcoming.len()), (2000, 10, "t0010", 50));
    assert_eq!(s.remaining_secs, 1989.0 * 30.0);
    // Next / Prev wrap (manual steps).
    assert_eq!(snap(&facade, OrbisCommand::Next).slot, 11);
    assert_eq!(snap(&facade, OrbisCommand::QueueJump { slot: 0, autoplay: true }).slot, 0);
    assert_eq!(snap(&facade, OrbisCommand::Prev).slot, 1999, "prev at the first row wraps to the last");
    // Remove the current row: the next one plays, play state kept; undo brings it back.
    snap(&facade, OrbisCommand::QueueJump { slot: 5, autoplay: true });
    let s = snap(&facade, OrbisCommand::QueueEdit { edit: QueueEdit::Remove { positions: vec![5] } });
    assert_eq!((s.queue_len, s.slot, cur(&s).as_str(), s.playing), (1999, 5, "t0006", true));
    let s = snap(&facade, OrbisCommand::QueueEdit { edit: QueueEdit::Undo });
    assert_eq!((s.queue_len, cur(&s).as_str()), (2000, "t0005"));
    // Play next: right after the current row.
    let s = snap(&facade, OrbisCommand::QueueEdit { edit: QueueEdit::InsertNext { id: "t1500".into() } });
    assert_eq!((s.queue_len, s.upcoming[0].as_str()), (2001, "t1500"));
    // Shuffle on: the current track leads; off: back at its base position.
    let s = snap(&facade, OrbisCommand::QueueEdit { edit: QueueEdit::Reshuffle { seed: 42 } });
    assert_eq!((s.slot, cur(&s).as_str(), s.queue_len), (0, "t0005", 2001));
    let s = snap(&facade, OrbisCommand::QueueEdit { edit: QueueEdit::Unshuffle });
    assert_eq!((s.slot, cur(&s).as_str(), s.upcoming[0].as_str()), (5, "t0005", "t1500"));
    // Appends reach the core (the old enqueue_playlist never synced).
    let s = snap(&facade, OrbisCommand::QueueEdit { edit: QueueEdit::Append { ids: vec!["t0001".into(), "t0002".into()] } });
    assert_eq!(s.queue_len, 2003);
    // Orbit Radio at the end of the queue (repeat Off): five picks appended, the UI then jumps to the first.
    let s = snap(&facade, OrbisCommand::QueueEdit { edit: QueueEdit::AppendRadio { count: 5 } });
    assert_eq!(s.queue_len, 2008);
    let s = snap(&facade, OrbisCommand::QueueJump { slot: 2003, autoplay: true });
    assert_eq!((s.slot, s.upcoming.len()), (2003, 4));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn core_facade_drives_queue_editions_lens_search_decks_and_dop_interlock() {
    let dir = std::env::temp_dir().join(format!("orbis-ui-core-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    let tracks = sample_tracks(&dir);
    let core = OrbisCore::start(&dir, tracks).expect("OrbisCore starts");
    let facade = CoreAudioFacade::from_handle(core, false);

    // 1. SetQueue & EnqueueNext policy preserves currently playing slot.
    replace(&facade, &["tr-flac"], 0, true);
    if let OrbisResponse::Snapshot(snap) = facade.send(OrbisCommand::PlayTrack { track_id: "tr-dsd".into(), policy: PlaybackPolicy::EnqueueNext }) {
        assert_eq!((snap.queue_len, snap.upcoming.clone()), (2, vec!["tr-dsd".to_string()]));
        assert_eq!(snap.slot, 0);
    } else {
        panic!("expected Snapshot response for PlayTrack");
    }

    // 2. Hardware-safe DoP interlock blocks software volume & non-identity DSP on DSD Fixed mode.
    replace(&facade, &["tr-dsd"], 0, false);
    let _ = facade.send(OrbisCommand::SetVolumeMode { mode: VolumeMode::Fixed });
    assert!(matches!(
        facade.send(OrbisCommand::SetVolume { volume: 40 }),
        OrbisResponse::Error { ref code, .. } if code == "dop_volume_locked"
    ));
    assert!(matches!(
        facade.send(OrbisCommand::ApplyDsp { config: DspConfig::warm_late_night() }),
        OrbisResponse::Error { ref code, .. } if code == "dop_dsp_locked"
    ));

    // 3. SeaQuery Lens & Tantivy Search work through CoreAudioFacade.
    let lens = facade.send(OrbisCommand::QueryLens { criteria: LensCriteria { include_formats: vec!["FLAC".into()], limit: 20, ..Default::default() } });
    assert!(matches!(lens, OrbisResponse::Lens(r) if r.total_tracks >= 1));

    let search = facade.send(OrbisCommand::Search { query: "Miles".into(), limit: 10 });
    assert!(matches!(search, OrbisResponse::Search(hits) if !hits.is_empty()));

    // 4. Editions listing + Deck switching & safe reset.
    assert!(matches!(facade.send(OrbisCommand::ListEditions { cluster_key: None }), OrbisResponse::Editions(_)));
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
    assert_ne!(themed.accent, base.accent, "deck theme accent must override base palette");
    let custom = DeckTheme { accent_hex: 0xFF8800, ..Default::default() };
    let custom_pal = apply_deck_theme(base, "custom-deck", &custom, false);
    assert!(custom_pal.accent.r > 0.95 && custom_pal.accent.g > 0.5 && custom_pal.accent.b < 0.05);

    let js = r#"function render(s) { return { type: "text", value: "Deck: " + s.trackTitle }; }"#;
    let res = DeckSandbox::default().render_widget(js, r#"{"trackTitle":"Blue Hour"}"#);
    assert!(!res.tripped);
    assert!(matches!(res.node, orbis_deck::VirtualNode::Text { ref value, .. } if value == "Deck: Blue Hour"));

    // 2. vImage-accelerated 320px thumbnail generation + graceful nonexistent fallback.
    let src_png = dir.join("cover_src.png");
    let img = image::RgbaImage::from_fn(400, 400, |x, y| image::Rgba([(x % 255) as u8, (y % 255) as u8, 180, 255]));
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
    assert!(art.used_bytes() <= 48 * 1024 * 1024, "LRU exceeded 48MB cap: {}", art.used_bytes());

    // 4. Recursive DeckLayout sidebar detection & TagEditorState diff generation.
    let studio = orbis_deck::studio_reference_layout_v2();
    assert!(tree_has_slot(&studio.root, orbis_deck::NativeSlot::Sidebar));
    let bar: orbis_deck::LayoutTree = serde_json::from_str(
        r#"{"root":{"kind":"column","children":[{"kind":"block","content":{"native":"player_bar"}},{"kind":"block","hidden":true,"content":{"native":"sidebar"}}]}}"#,
    )
    .unwrap();
    assert!(!tree_has_slot(&bar.root, orbis_deck::NativeSlot::Sidebar));

    let sample = sample_tracks(&dir)[0].clone();
    let mut ed = TagEditorState::from_track(&sample);
    assert!(ed.build_patch(&sample).is_none());
    ed.title = "So What (Remastered)".into();
    let patch = ed.build_patch(&sample).expect("title change produces patch");
    assert_eq!(patch.title.as_deref(), Some("So What (Remastered)"));
    assert!(patch.artist.is_none());

    let _ = std::fs::remove_dir_all(&dir);
}
