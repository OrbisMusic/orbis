use super::{ActiveNav, OrbisApp, SIDEBAR_MIN_WIDTH, SettingsTab};
use crate::album_logic::AlbumSort;
use crate::artists::ArtistsViewState;
use crate::composers::ComposersViewState;
use crate::compositions::CompositionsViewState;
use crate::core_facade::CoreAudioFacade;
use crate::core_sync::EngineUiState;
use crate::favorites::FavoritesViewState;
use crate::history::HistoryViewState;
use crate::i18n::{t, tf};
use crate::library_logic::GenreSort;
use crate::listen_later::ListenLaterViewState;
use crate::menubar::MenuBarMarquee;
use crate::mini_player::MiniPlayerState;
use crate::output_picker::OutputPickerState;
use crate::playlist::PlaylistViewState;
use crate::queue::QueueUiState;
use crate::radio::{LiveRadioPlayer, RadioViewState};
use crate::remote_bridge::{RemoteBridge, RemoteConnectSession};
use crate::responsive::LayoutMetrics;
use crate::search::SearchViewState;
use crate::settings::ai_state::AiEngineUiState;
use crate::shell_state::ShellHostState;
use crate::toast::{ToastKind, ToastQueue};
use crate::tracks::TracksViewState;
use crate::user_tags::UserTagsViewState;
use gpui::Context;
use orbis_control::OrbisCore;
use orbis_db::{OrbisDb, OrbisStore};
use orbis_deck::HomeHotWatcher;
use orbis_remote::PairingManager;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

impl OrbisApp {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self::new_with_remote(cx, None)
    }

    pub fn new_with_remote(cx: &mut Context<Self>, remote_session: Option<RemoteConnectSession>) -> Self {
        let mut toasts = ToastQueue::new();
        let mut db_fallback = false;
        let store = match OrbisStore::open_default() {
            Ok(s) => s,
            Err(_) => {
                db_fallback = true;
                let fallback = std::env::temp_dir().join(format!("orbis-fallback-{}.sqlite", std::process::id()));
                OrbisStore::open(&fallback, OrbisStore::app_support_dir()).expect("sqlite fallback must open")
            }
        };
        let (mut tracks, mixes) = store.load_catalog();
        let album_dates = std::sync::Arc::new(store.track_added_and_year());
        let mut renames = crate::metadata_actions::Renames::default();
        crate::metadata_actions::apply_online_overlay(
            &mut tracks,
            &store.load_all_album_metadata(),
            &store.load_all_track_metadata(),
            &store.load_all_artist_metadata(),
            &mut renames,
        );
        // The catalog's display mirror is written off the UI thread.
        let display_sync = (!db_fallback).then(|| {
            crate::display_sync::DisplaySync::spawn(
                || OrbisStore::open_default().inspect_err(|e| eprintln!("orbis: catalog worker could not open the db: {e}")).ok(),
                |store, shown| Ok(store.sync_display(shown)?),
                std::time::Duration::from_secs(2),
            )
        });
        let tracks = std::sync::Arc::new(tracks);
        if let Some(sync) = &display_sync {
            sync.submit(&tracks);
        }
        let track_index: HashMap<String, usize> = tracks.iter().enumerate().map(|(i, t)| (t.id.clone(), i)).collect();
        let ids: Vec<String> = tracks.iter().map(|t| t.id.clone()).collect();
        let session = store.load_session(&ids);
        orbis_db::separators::set_extra_separators(&session.extra_separators);
        if db_fallback {
            toasts.push(ToastKind::Error, t(session.locale, "toast.db_fallback"));
        }
        let history_view = HistoryViewState::from_existing(&session.play_history);
        crate::theme::sync_native_appearance(session.color_mode);

        let app_dir = OrbisStore::app_support_dir();
        let is_remote = remote_session.is_some();
        let remote_bridge = match remote_session {
            Some(sess) => {
                toasts.push(ToastKind::Blank, tf(session.locale, "toast.remote_connected", &[("endpoint", &sess.endpoint)]));
                RemoteBridge::from_remote(sess)
            }
            None => {
                let core = OrbisCore::start(&app_dir, std::sync::Arc::clone(&tracks)).expect("OrbisCore must start");
                RemoteBridge::local(core)
            }
        };

        let mut audio = CoreAudioFacade::from_handle(remote_bridge.core_handle(), is_remote);
        if !is_remote {
            audio.sync_dsp(session.dsp.clone(), session.volume_mode, session.volume, session.muted);
            // Nothing is queued yet, so the DoP interlock cannot refuse the saved chain here.
            if !session.au_chain.slots.is_empty() {
                let _ = audio.set_au_chain(session.au_chain.clone());
            }
        }
        // The core restored its own queue; show it, and resume the current track where it was left.
        let mut queue = crate::queue::view::QueueView::default();
        if !is_remote && let orbis_types::OrbisResponse::Snapshot(s) = audio.send(orbis_types::OrbisCommand::GetSnapshot) {
            if s.queue_len > 0
                && let orbis_types::OrbisResponse::Snapshot(s) = audio.send(orbis_types::OrbisCommand::QueueJump { slot: s.slot as u64, autoplay: false })
            {
                audio.apply_snapshot(&s);
                queue.apply(&s);
                if session.elapsed > 0.0 {
                    audio.seek(session.elapsed);
                }
            } else {
                queue.apply(&s);
            }
        }
        let remote_db = OrbisDb::open(&app_dir.join("orbis.sqlite")).ok();

        let (wake_tx, wake_rx) = async_channel::bounded(1);
        let core_events = remote_bridge.core_handle().subscribe_events();
        crate::frame_loop::spawn_event_loop(cx, core_events, wake_tx.clone(), wake_rx);
        crate::media_remote::install(wake_tx.clone());
        if !is_remote && !session.au_chain.slots.is_empty() {
            OrbisApp::poll_au_status(cx);
        }

        cx.spawn(async move |this, cx| {
            let _ = this.update(cx, |app, cx| app.spawn_startup_tasks(cx));
        })
        .detach();

        let mut engine_ui = EngineUiState::init(&store);
        let (home, rescued) = crate::workspace_sync::startup_sync(&format!("{:?}", session.theme));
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
        let classical_graph = store.load_classical_graph();
        let user_tags_view = UserTagsViewState { tags: store.load_user_tags(), ..Default::default() };
        let mut app = Self {
            focus_handle: cx.focus_handle(),
            store,
            audio,
            tracks,
            track_index,
            classical_graph,
            tracks_rev: 0,
            display_sync,
            display_synced_rev: 0,
            liked_rev: 0,
            stats_rev: 0,
            mixes,
            mixes_bg: Default::default(),
            mixes_stamp: None,
            session,
            nav: ActiveNav::Home,
            settings_tab: SettingsTab::General,
            genre_sort: GenreSort::ByAlbums,
            genre_only_library: false,
            selected_genre: None,
            genre_bio_expanded: false,
            album_sort: AlbumSort::ByAdded,
            shelf_sort: AlbumSort::ByAdded,
            album_dates,
            album_cache: Default::default(),
            album_fav_only: false,
            album_filter: String::new(),
            album_filter_active: false,
            album_grid_window: Default::default(),
            selected_album: None,
            album_about: None,
            nav_history: Default::default(),
            page_info_cache: Default::default(),
            artist_groups_cache: Default::default(),
            genre_groups_cache: Default::default(),
            detail_page_cache: Default::default(),
            liked_set_cache: Default::default(),
            listen_later_cache: Default::default(),
            top_artists_cache: Default::default(),
            artists_view: ArtistsViewState::default(),
            modal: None,
            karaoke_open: false,
            visualizer: Default::default(),
            karaoke_glide_at: None,
            wave_probe: None,
            current_wave: None,
            slot_views: Default::default(),
            avatar_menu_open: false,
            notif_open: false,
            avatar_submenu: None,
            open_select: None,
            select_hot: false,
            output_picker: OutputPickerState::default(),
            vol_ui: Default::default(),
            rating_hover: None,
            mini_player: MiniPlayerState::default(),
            spotlight: Default::default(),
            desktop_widgets: Default::default(),
            queue_ui: QueueUiState::default(),
            queue,
            tracks_view: TracksViewState::default(),
            album_table: TracksViewState::album_page(),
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
            mfy_menu: None,
            detail_menu: None,
            menu_hot: None,
            shelf_step_px: 0.0,
            toasts,
            menubar: MenuBarMarquee::new(),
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
        // Renames from profiles saved before this launch: idempotent, the new key's own data wins.
        app.carry_renamed(&renames);
        app
    }
}
