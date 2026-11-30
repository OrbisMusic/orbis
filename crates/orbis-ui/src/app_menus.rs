#[path = "layout_menu.rs"]
mod layout_menu;
use layout_menu::{NextLayoutMenu, SwitchLayoutMenu};
use crate::i18n::t;
use crate::state::{ActiveNav, ModalKind, OrbisApp};
use gpui::{App, KeyBinding, Menu, MenuItem, SystemMenuType, WindowHandle, actions};
use std::time::Instant;
use orbis_types::LocaleId;

actions!(orbis_menu, [
    AppAbout,
    CheckUpdates,
    OpenSettings,
    HideApp,
    HideOtherApps,
    ShowAllApps,
    QuitApp,
    ImportMusicMenu,
    NewPlaylistMenu,
    OpenCommandPalette,
    OpenSearchPage,
    ShowSignalPath,
    OpenFacetLens,
    EditDesktopWidgets,
    OpenRemotePair,
    ToggleFavCurrent,
    NavHome,
    NavAlbums,
    NavTracks,
    NavArtists,
    NavGenres,
    NavLiveRadio,
    ToggleAppearance,
    ToggleMiniPlayer,
    ResetDeckMenu,
    MenuTogglePlay,
    MenuNextTrack,
    MenuPrevTrack,
    MenuToggleShuffle,
    MenuCycleRepeat,
    MenuToggleMute,
    WindowMinimize,
    WindowZoom,
    ShowShortcuts,
    NavBack,
    NavForward,
    ToggleBookmark,
    NavBookmarks,
]);

/// Builds and sets the native macOS menu bar for Orbis Music (`Orbis`, `File`, `Song`, `View`, `Controls`, `Window`, `Help`).
pub fn set_localized_menus(cx: &mut App, loc: LocaleId) {
    cx.set_menus(vec![
        Menu {
            name: "Orbis".into(),
            items: vec![
                MenuItem::action(t(loc, "menu.bar.about"), AppAbout),
                MenuItem::action(t(loc, "menu.bar.check_updates"), CheckUpdates),
                MenuItem::separator(),
                MenuItem::action(t(loc, "menu.bar.settings"), OpenSettings),
                MenuItem::separator(),
                MenuItem::os_submenu(t(loc, "menu.bar.services"), SystemMenuType::Services),
                MenuItem::separator(),
                MenuItem::action(t(loc, "menu.bar.hide"), HideApp),
                MenuItem::action(t(loc, "menu.bar.hide_others"), HideOtherApps),
                MenuItem::action(t(loc, "menu.bar.show_all"), ShowAllApps),
                MenuItem::separator(),
                MenuItem::action(t(loc, "menu.bar.quit"), QuitApp),
            ],
        },
        Menu {
            name: t(loc, "menu.bar.file").into(),
            items: vec![
                MenuItem::action(t(loc, "modal.profile_import"), ImportMusicMenu),
                MenuItem::action(t(loc, "modal.create_playlist_title"), NewPlaylistMenu),
                MenuItem::separator(),
                MenuItem::action(t(loc, "cmdk.title"), OpenCommandPalette),
                MenuItem::action(t(loc, "nav.search"), OpenSearchPage),
            ],
        },
        Menu {
            name: t(loc, "menu.bar.song").into(),
            items: vec![
                MenuItem::action(t(loc, "modal.fidelity_title"), ShowSignalPath),
                MenuItem::action(t(loc, "menu.lens_radio"), OpenFacetLens),
                MenuItem::action(t(loc, "menu.remote_pairing"), OpenRemotePair),
                MenuItem::separator(),
                MenuItem::action(t(loc, "menu.bar.toggle_fav"), ToggleFavCurrent),
            ],
        },
        Menu {
            name: t(loc, "menu.bar.view").into(),
            items: vec![
                MenuItem::action(t(loc, "menu.bar.back"), NavBack),
                MenuItem::action(t(loc, "menu.bar.forward"), NavForward),
                MenuItem::separator(),
                MenuItem::action(t(loc, "menu.bar.bookmark_page"), ToggleBookmark),
                MenuItem::action(t(loc, "nav.bookmarks"), NavBookmarks),
                MenuItem::separator(),
                MenuItem::action(t(loc, "nav.home"), NavHome),
                MenuItem::action(t(loc, "nav.albums"), NavAlbums),
                MenuItem::action(t(loc, "nav.tracks"), NavTracks),
                MenuItem::action(t(loc, "nav.artists"), NavArtists),
                MenuItem::action(t(loc, "nav.genres"), NavGenres),
                MenuItem::action(t(loc, "nav.live_radio"), NavLiveRadio),
                MenuItem::separator(),
                MenuItem::action(t(loc, "menu.bar.toggle_mode"), ToggleAppearance),
                MenuItem::action(t(loc, "shortcut.mini_player"), ToggleMiniPlayer),
                MenuItem::action(t(loc, "widgets.cmd_edit"), EditDesktopWidgets),
                MenuItem::action(t(loc, "modal.slot_reset"), ResetDeckMenu),
            ],
        },
        Menu {
            name: t(loc, "menu.bar.controls").into(),
            items: vec![
                MenuItem::action(t(loc, "shortcut.play"), MenuTogglePlay),
                MenuItem::action(t(loc, "menu.bar.next"), MenuNextTrack),
                MenuItem::action(t(loc, "menu.bar.prev"), MenuPrevTrack),
                MenuItem::separator(),
                MenuItem::action(t(loc, "settings.shuffle"), MenuToggleShuffle),
                MenuItem::action(t(loc, "settings.repeat"), MenuCycleRepeat),
                MenuItem::action(t(loc, "shortcut.mute"), MenuToggleMute),
            ],
        },
        Menu {
            name: t(loc, "menu.bar.window").into(),
            items: vec![
                layout_menu::layout_submenu(loc),
                MenuItem::separator(),
                MenuItem::action(t(loc, "menu.bar.minimize"), WindowMinimize),
                MenuItem::action(t(loc, "menu.bar.zoom"), WindowZoom),
                MenuItem::separator(),
                MenuItem::action(t(loc, "shortcut.mini_player"), ToggleMiniPlayer),
            ],
        },
        Menu {
            name: t(loc, "menu.bar.help").into(),
            items: vec![
                MenuItem::action(t(loc, "menu.bar.about"), AppAbout),
                MenuItem::action(t(loc, "modal.shortcuts_title"), ShowShortcuts),
                MenuItem::action(t(loc, "menu.bar.check_updates"), CheckUpdates),
            ],
        },
    ]);
}

/// Binds keyboard equivalents BEFORE `set_menus` and wires every macOS menu item to the live `OrbisApp` window.
pub fn install_app_menus(cx: &mut App, handle: WindowHandle<OrbisApp>, loc: LocaleId) {
    cx.bind_keys([
        KeyBinding::new("cmd-q", QuitApp, None),
        KeyBinding::new("cmd-h", HideApp, None),
        KeyBinding::new("alt-cmd-h", HideOtherApps, None),
        KeyBinding::new("cmd-,", OpenSettings, None),
        KeyBinding::new("cmd-k", OpenCommandPalette, None),
        KeyBinding::new("cmd-f", OpenSearchPage, None),
        KeyBinding::new("cmd-shift-m", ToggleMiniPlayer, None),
        KeyBinding::new("cmd-shift-r", ResetDeckMenu, None),
        KeyBinding::new("cmd-shift-l", NextLayoutMenu, None),
        KeyBinding::new("cmd-m", WindowMinimize, None),
        KeyBinding::new("cmd-[", NavBack, None),
        KeyBinding::new("cmd-]", NavForward, None),
        KeyBinding::new("cmd-d", ToggleBookmark, None),
        KeyBinding::new("cmd-shift-b", NavBookmarks, None),
    ]);

    set_localized_menus(cx, loc);

    cx.on_action(move |a: &SwitchLayoutMenu, cx| {
        let id = a.id.clone();
        cx.defer(move |cx| {
            let _ = handle.update(cx, |app, _, cx| app.switch_layout_from_menu(Some(id), cx));
        });
    });
    cx.on_action(move |_: &NextLayoutMenu, cx| {
        cx.defer(move |cx| {
            let _ = handle.update(cx, |app, _, cx| app.switch_layout_from_menu(None, cx));
        });
    });
    cx.on_action(|_: &QuitApp, cx| cx.quit());
    cx.on_action(|_: &HideApp, cx| cx.hide());
    cx.on_action(|_: &HideOtherApps, cx| cx.hide_other_apps());
    cx.on_action(|_: &ShowAllApps, cx| cx.unhide_other_apps());
    // Batched persist_dirty state must reach disk on cmd-q (app quit) and on window close (entity release).
    let _ = handle.update(cx, |_, _, cx| {
        cx.on_app_quit(|app, _| { app.flush_persist_if_due(Instant::now(), true); async {} }).detach();
        cx.on_release(|app, _| app.flush_persist_if_due(Instant::now(), true)).detach();
    });

    macro_rules! on_app {
        ($act:ty, |$app:ident, $win:ident, $cx:ident| $body:block) => {
            // Keyboard-triggered actions arrive while the window is mid-update; a direct
            // `handle.update` would fail silently, so run after the current dispatch.
            cx.on_action(move |_: &$act, cx| {
                cx.defer(move |cx| {
                    let _ = handle.update(cx, |$app, $win, $cx| {
                        $body
                        $cx.notify();
                    });
                });
            });
        };
    }

    on_app!(AppAbout, |app, _w, _cx| { app.open_about_modal(); });
    on_app!(CheckUpdates, |app, _w, cx| { app.check_for_updates(true, cx); });
    on_app!(OpenSettings, |app, _w, _cx| { if app.nav == ActiveNav::Settings { app.go_home(); } else { app.open_settings(); } });
    on_app!(ImportMusicMenu, |app, _w, cx| { app.import_library_folders(cx); });
    on_app!(NewPlaylistMenu, |app, _w, _cx| { app.input_text.clear(); app.modal = Some(ModalKind::NewPlaylist(None)); });
    on_app!(OpenCommandPalette, |app, _w, _cx| { app.open_command_palette(); });
    on_app!(OpenSearchPage, |app, _w, cx| { app.open_search(None, cx); });
    on_app!(ShowSignalPath, |app, _w, _cx| { app.modal = Some(ModalKind::FidelityLedger); });
    on_app!(EditDesktopWidgets, |app, _w, cx| { app.enter_widget_edit(); app.apply_widget_edit(cx); });
    on_app!(OpenFacetLens, |app, _w, _cx| { app.refresh_lens(); app.modal = Some(ModalKind::FacetLens); });
    on_app!(OpenRemotePair, |app, _w, _cx| { app.open_remote_pair(); });
    on_app!(ToggleFavCurrent, |app, _w, _cx| { if let Some(id) = app.current_track().map(|t| t.id.clone()) { app.toggle_like(&id); } });
    on_app!(NavHome, |app, _w, _cx| { app.go_home(); });
    on_app!(NavAlbums, |app, _w, _cx| { app.open_albums(); });
    on_app!(NavTracks, |app, _w, _cx| { app.open_tracks(); });
    on_app!(NavArtists, |app, _w, _cx| { app.open_artists(); });
    on_app!(NavGenres, |app, _w, _cx| { app.open_genres(); });
    on_app!(NavLiveRadio, |app, _w, _cx| { app.reset_overlays(); app.nav = ActiveNav::LiveRadio; });
    on_app!(ToggleAppearance, |app, _w, _cx| { app.toggle_color_mode(); });
    on_app!(ToggleMiniPlayer, |app, _w, _cx| { app.toggle_mini_player(); });
    on_app!(ResetDeckMenu, |app, _w, _cx| { let _ = app.reset_workspace_safe(); });
    on_app!(MenuTogglePlay, |app, _w, _cx| { app.toggle_play(); });
    on_app!(MenuNextTrack, |app, _w, _cx| { app.move_track(1, false); });
    on_app!(MenuPrevTrack, |app, _w, _cx| { app.move_track(-1, false); });
    on_app!(MenuToggleShuffle, |app, _w, _cx| { app.toggle_shuffle(); });
    on_app!(MenuCycleRepeat, |app, _w, _cx| { let next = app.session.repeat.next(); app.session.repeat = next; app.mark_persist_dirty(); app.notify_toast(crate::i18n::repeat_toast(app.session.locale, next)); });
    on_app!(MenuToggleMute, |app, _w, _cx| { app.toggle_mute(); });
    on_app!(WindowMinimize, |_app, win, _cx| { win.minimize_window(); });
    on_app!(WindowZoom, |_app, win, _cx| { win.zoom_window(); });
    on_app!(NavBack, |app, _w, cx| { app.go_back(cx); });
    on_app!(NavForward, |app, _w, cx| { app.go_forward(cx); });
    on_app!(ToggleBookmark, |app, _w, _cx| { app.toggle_bookmark_current(); });
    on_app!(NavBookmarks, |app, _w, _cx| { app.open_bookmarks(); });
    on_app!(ShowShortcuts, |app, _w, _cx| { app.modal = Some(ModalKind::Shortcuts); });
}

