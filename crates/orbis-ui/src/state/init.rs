use super::boot::Boot;
use super::{ActiveNav, OrbisApp, SIDEBAR_MIN_WIDTH, SettingsTab};
use crate::album_logic::AlbumSort;
use crate::artists::ArtistsViewState;
use crate::composers::ComposersViewState;
use crate::compositions::CompositionsViewState;
use crate::core_facade::CoreAudioFacade;
use crate::core_sync::EngineUiState;
use crate::favorites::FavoritesViewState;
use crate::history::HistoryViewState;
use crate::i18n::tf;
use crate::library_logic::GenreSort;
use crate::listen_later::ListenLaterViewState;
use crate::mini_player::MiniPlayerState;
use crate::output_picker::OutputPickerState;
use crate::playlist::PlaylistViewState;
use crate::queue::QueueUiState;
use crate::radio::{LiveRadioPlayer, RadioViewState};
use crate::responsive::LayoutMetrics;
use crate::search::SearchViewState;
use crate::settings::ai_state::AiEngineUiState;
use crate::shell_state::ShellHostState;
use crate::toast::ToastKind;
use crate::tracks::TracksViewState;
use crate::user_tags::UserTagsViewState;
use gpui::Context;
use orbis_deck::HomeHotWatcher;
use orbis_remote::PairingManager;
use std::sync::Arc;
use std::time::Instant;

impl OrbisApp {
    /// The window's root state from a successful [`OrbisApp::boot`].
    pub(crate) fn new(cx: &mut Context<'_, Self>, boot: Boot) -> Self {
        let Boot { mut toasts, catalog, decks_dir, mixes, mirrored, session, user_profile, is_remote, remote_bridge } = boot;
        let history_view = HistoryViewState::from_existing(&session.play_history);

        let mut audio = CoreAudioFacade::from_handle(remote_bridge.core_handle(), is_remote);
        audio.bind_ui(cx);
        if !is_remote {
            audio.sync_dsp(session.dsp.clone(), session.volume_mode, session.volume, session.muted);
            // Nothing is queued yet, so the DoP interlock cannot refuse the saved chain here.
            if !session.au_chain.slots.is_empty() {
                audio.dispatch(orbis_types::OrbisCommand::SetAuChain { chain: session.au_chain.clone() });
            }
        }
        // The core restored its own queue; show it, and resume the current track where it was left.
        // The first frame already shows the queue (from the facade's boot snapshot); only the jump that loads the track
        // answers later.
        let mut queue = crate::queue::view::QueueView::default();
        if let Some(s) = audio.take_boot_snapshot() {
            queue.apply(&s);
            let elapsed = session.elapsed;
            if s.queue_len > 0 {
                audio.request(orbis_types::OrbisCommand::QueueJump { slot: s.slot as u64, autoplay: false }, move |app, resp, cx| {
                    if let orbis_types::OrbisResponse::Snapshot(s) = resp {
                        app.apply_queue_snapshot(&s, cx);
                        if elapsed > 0.0 {
                            app.audio.seek(elapsed);
                        }
                    }
                });
            }
        }
        let writes = super::StoreSink(remote_bridge.core_handle());
        // `LocalCatalog::attach` gave a core that serves no catalog reads this Mac's readers; if they cannot start,
        // every read answers `None` and the pages draw placeholders.
        let queries = remote_bridge.core_handle().queries().unwrap_or_else(|| orbis_types::QueryHandle(async_channel::bounded(1).0));
        let reads = catalog.window_reads();
        let remote_db = Some(catalog.writer());
        drop(catalog);

        let (wake_tx, wake_rx) = async_channel::bounded(1);
        let core_events = remote_bridge.core_handle().subscribe_events();
        crate::frame_loop::spawn_event_loop(cx, core_events, wake_tx.clone(), wake_rx);
        // Tests (`render_tests`) open headless windows: no AppKit, network or user files from here.
        if !cfg!(test) {
            crate::media_remote::install(wake_tx.clone());
            cx.spawn(async move |this, cx| {
                let _ = this.update(cx, |app, cx| app.spawn_startup_tasks(cx));
            })
            .detach();
        }
        if !is_remote && !session.au_chain.slots.is_empty() {
            OrbisApp::poll_au_status(cx);
        }

        let orbis_control::CatalogReads { album_meta, artist_meta, track_meta, classical_graph, user_tags } = reads;
        let mut engine_ui = EngineUiState::init(crate::metadata_actions::MetadataUiState::from_reads(album_meta, artist_meta, track_meta), &decks_dir);
        let (home, rescued) = if cfg!(test) { (None, Vec::new()) } else { crate::workspace_sync::startup_sync(&format!("{:?}", session.theme)) };
        if !rescued.is_empty() {
            let files = rescued.join(", ");
            toasts.push(ToastKind::Blank, tf(session.locale, "toast.rescued_edits", &[("files", &files)]));
        }
        let mut shell = ShellHostState::open(home, session.color_mode.is_light());
        let wake = wake_tx.clone();
        shell.watcher = shell.home.as_ref().and_then(|h| {
            HomeHotWatcher::start_with_wake(h, move || {
                let _ = wake.try_send(());
            })
            .ok()
        });
        if shell.home.is_some() {
            engine_ui.theme_metrics = crate::theme_metrics::ThemeMetrics::from_resolved(&shell.workspace.theme, shell.zoom);
        }
        let user_tags_view = UserTagsViewState { tags: user_tags, ..Default::default() };
        let (artist_col, album_col) = (session.artist_page_show_artist_col, session.album_page_show_album_col);
        let mut app = Self {
            focus_handle: cx.focus_handle(),
            writes,
            pages: crate::library_view::LibraryPages::new(&queries),
            queries,
            audio,
            classical_graph,
            tracks_rev: 0,
            liked_rev: 0,
            stats_rev: 0,
            mixes,
            mixes_stamp: None,
            session,
            wizard: crate::wizard::WizardState::from_profile(&user_profile, !is_remote && !user_profile.onboarding_completed),
            user_profile,
            nav: ActiveNav::Home,
            settings_tab: SettingsTab::General,
            genre_sort: GenreSort::ByAlbums,
            genre_only_library: false,
            selected_genre: None,
            genre_bio_expanded: false,
            album_sort: AlbumSort::ByAdded,
            shelf_sort: AlbumSort::ByAdded,
            album_fav_only: false,
            album_focus_open: false,
            album_focus_format: None,
            album_focus_genre: None,
            album_min_rating: 0,
            album_filter: String::new(),
            album_filter_active: false,
            album_grid_window: Default::default(),
            selected_album: None,
            album_about: None,
            nav_history: Default::default(),
            liked_set_cache: Default::default(),
            artists_view: {
                let mut v = ArtistsViewState::default();
                v.table.columns.artist = artist_col;
                v
            },
            modal: None,
            karaoke_open: false,
            visualizer: Default::default(),
            karaoke_glide_at: None,
            karaoke_manual_until: None,
            karaoke_offset: None,
            karaoke_hovered: false,
            karaoke_controls_alpha: 0.0,
            karaoke_peek_until: None,
            wave_probe: None,
            current_wave: None,
            region_views: Default::default(),
            counters: Default::default(),
            avatar_menu_open: false,
            notif_open: false,
            avatar_submenu: None,
            open_select: None,
            select_hot: false,
            focus_anim_seq: 0,
            focus_closing: None,
            output_picker: OutputPickerState::default(),
            vol_ui: Default::default(),
            rating_hover: None,
            mini_player: MiniPlayerState::default(),
            spotlight: Default::default(),
            desktop_widgets: Default::default(),
            queue_ui: QueueUiState::default(),
            queue,
            tracks_view: TracksViewState::default(),
            album_table: {
                let mut t = TracksViewState::album_page();
                t.columns.album = album_col;
                t
            },
            genre_table: TracksViewState::genre_page(),
            playlist_table: TracksViewState::playlist_page(),
            mix_table: TracksViewState::playlist_page(),
            hovered_track_row: None,
            favorites_view: FavoritesViewState::default(),
            history_view,
            listen_later_view: ListenLaterViewState::default(),
            composers_view: ComposersViewState::default(),
            compositions_view: CompositionsViewState::default(),
            radio_view: RadioViewState::default(),
            radio_player: LiveRadioPlayer::default(),
            user_tags_view,
            search_view: SearchViewState::default(),
            playlist_view: PlaylistViewState::default(),
            ai_ui: AiEngineUiState::default(),
            engine_ui,
            shell,
            input_text: String::new(),
            lens_filter: String::new(),
            active_deck_id: "studio-reference".into(),
            exclusive_mode: false,
            resync_delay_ms: 50,
            remote_auth: Arc::new(PairingManager::new(remote_db)),
            remote_port: 47_675,
            remote_bridge,
            shelf_offset: 0,
            shelf_wheel_accum: 0.0,
            carousel_drag: None,
            hero_settle: None,
            shelf_settle: None,
            carousel_seq: 0,
            mfy_menu: None,
            detail_menu: None,
            menu_hot: None,
            shelf_step_px: 0.0,
            toasts,
            dock_icon: Default::default(),
            spectro: Default::default(),
            spectro_drawer: Default::default(),
            wave_bounds: None,
            vol_bounds: None,
            wave_dragging: false,
            sidebar_width: SIDEBAR_MIN_WIDTH,
            resizing_sidebar: false,
            compact_sidebar_open: false,
            layout: LayoutMetrics::default(),
            applied_blur: true,
            importing: false,
            backup_ui: Default::default(),
            wake_tx,
            sleep_timer: None,
            ui_socket: None,
            persist_dirty: false,
            last_persist: Instant::now(),
            applied_shortcuts: None,
            shortcut_rec: None,
            shortcut_rec_error: None,
            cmd_down_at: None,
            held_mods: Default::default(),
        };
        app.start_ui_socket(cx);
        // Each write that changed what the library shows reports the keys its overlay moved: idempotent, the new key's own data wins.
        cx.spawn(async move |this, cx| {
            while let Ok(mut moved) = mirrored.recv().await {
                // A scan sends one notice per batch: the ones already waiting repaint once.
                while let Ok(more) = mirrored.try_recv() {
                    moved.albums.extend(more.albums);
                    moved.artists.extend(more.artists);
                }
                if this.update(cx, |app, cx| app.display_mirrored(&moved, cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
        app
    }
}
