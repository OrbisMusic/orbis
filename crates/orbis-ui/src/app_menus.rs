#[path = "layout_menu.rs"]
mod layout_menu;
use crate::i18n::t;
use crate::state::OrbisApp;
use gpui::{App, KeyBinding, Keystroke, Menu, MenuItem, SystemMenuType, WindowHandle, actions};
use layout_menu::SwitchLayoutMenu;
use orbis_types::LocaleId;
use std::collections::BTreeMap;
use std::time::Instant;

actions!(orbis_menu, [AppAbout, CheckUpdates, HideApp, HideOtherApps, ShowAllApps, QuitApp, OpenRemotePair, ResetDeckMenu, WindowMinimize, WindowZoom,]);

/// Every editable shortcut (`crate::shortcuts::CATALOG`) runs through this one action, so menu items
/// show whatever chord the user bound.
#[derive(Clone, PartialEq, Debug, gpui::Action)]
#[action(namespace = orbis, no_json)]
pub struct RunShortcut {
    pub id: String,
}

fn sc(label: &str, id: &str) -> MenuItem {
    MenuItem::action(label.to_string(), RunShortcut { id: id.into() })
}

/// Builds and sets the native macOS menu bar for Orbis Music (`Orbis`, `File`, `Song`, `View`, `Controls`, `Window`, `Help`).
pub fn set_localized_menus(cx: &mut App, loc: LocaleId) {
    cx.set_menus(vec![
        Menu {
            name: "Orbis".into(),
            items: vec![
                MenuItem::action(t(loc, "menu.bar.about"), AppAbout),
                MenuItem::action(t(loc, "menu.bar.check_updates"), CheckUpdates),
                MenuItem::separator(),
                sc(t(loc, "menu.bar.settings"), "nav.settings"),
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
                sc(t(loc, "modal.profile_import"), "app.import"),
                sc(t(loc, "modal.create_playlist_title"), "app.new_playlist"),
                MenuItem::separator(),
                sc(t(loc, "cmdk.title"), "app.command_palette"),
                sc(t(loc, "nav.search"), "nav.search"),
            ],
        },
        Menu {
            name: t(loc, "menu.bar.song").into(),
            items: vec![
                sc(t(loc, "modal.fidelity_title"), "app.signal_path"),
                sc(t(loc, "menu.lens_radio"), "app.lens"),
                MenuItem::action(t(loc, "menu.remote_pairing"), OpenRemotePair),
                MenuItem::separator(),
                sc(t(loc, "menu.bar.toggle_fav"), "playback.like"),
            ],
        },
        Menu {
            name: t(loc, "menu.bar.view").into(),
            items: vec![
                sc(t(loc, "menu.bar.back"), "nav.back"),
                sc(t(loc, "menu.bar.forward"), "nav.forward"),
                MenuItem::separator(),
                sc(t(loc, "menu.bar.bookmark_page"), "app.bookmark"),
                sc(t(loc, "nav.bookmarks"), "nav.bookmarks"),
                MenuItem::separator(),
                sc(t(loc, "nav.home"), "nav.home"),
                sc(t(loc, "nav.albums"), "nav.albums"),
                sc(t(loc, "nav.tracks"), "nav.tracks"),
                sc(t(loc, "nav.artists"), "nav.artists"),
                sc(t(loc, "nav.genres"), "nav.genres"),
                sc(t(loc, "nav.live_radio"), "nav.live_radio"),
                MenuItem::separator(),
                sc(t(loc, "menu.bar.toggle_mode"), "app.appearance"),
                sc(t(loc, "shortcut.mini_player"), "app.mini_player"),
                sc(t(loc, "widgets.cmd_edit"), "app.widgets"),
                MenuItem::action(t(loc, "modal.slot_reset"), ResetDeckMenu),
            ],
        },
        Menu {
            name: t(loc, "menu.bar.controls").into(),
            items: vec![
                sc(t(loc, "shortcut.play"), "playback.toggle"),
                sc(t(loc, "menu.bar.next"), "playback.next"),
                sc(t(loc, "menu.bar.prev"), "playback.prev"),
                MenuItem::separator(),
                sc(t(loc, "shortcuts.volume_up"), "playback.volume_up"),
                sc(t(loc, "shortcuts.volume_down"), "playback.volume_down"),
                MenuItem::separator(),
                sc(t(loc, "settings.shuffle"), "playback.shuffle"),
                sc(t(loc, "settings.repeat"), "playback.repeat"),
                sc(t(loc, "shortcut.mute"), "playback.mute"),
                MenuItem::separator(),
                crate::sleep_timer::submenu(loc),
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
                sc(t(loc, "shortcut.mini_player"), "app.mini_player"),
            ],
        },
        Menu {
            name: t(loc, "menu.bar.help").into(),
            items: vec![
                MenuItem::action(t(loc, "menu.bar.about"), AppAbout),
                sc(t(loc, "modal.shortcuts_title"), "app.shortcuts"),
                MenuItem::action(t(loc, "menu.bar.check_updates"), CheckUpdates),
            ],
        },
    ]);
}

/// Binds keyboard equivalents BEFORE `set_menus` and wires every macOS menu item to the live `OrbisApp` window.
pub fn install_app_menus(cx: &mut App, handle: WindowHandle<OrbisApp>, loc: LocaleId) {
    bind_all_keys(cx, &BTreeMap::new());

    set_localized_menus(cx, loc);

    cx.on_action(move |a: &SwitchLayoutMenu, cx| {
        let id = a.id.clone();
        cx.defer(move |cx| {
            let _ = handle.update(cx, |app, _, cx| app.switch_layout_from_menu(Some(id), cx));
        });
    });
    cx.on_action(|_: &QuitApp, cx| cx.quit());
    cx.on_action(|_: &HideApp, cx| cx.hide());
    cx.on_action(|_: &HideOtherApps, cx| cx.hide_other_apps());
    cx.on_action(|_: &ShowAllApps, cx| cx.unhide_other_apps());
    // Batched persist_dirty state must reach disk on cmd-q (app quit) and on window close (entity release).
    let _ = handle.update(cx, |_, _, cx| {
        cx.on_app_quit(|app, _| {
            app.flush_persist_if_due(Instant::now(), true);
            // The core saves the queue a second after a change; quitting must not lose that second.
            if !app.remote_bridge.is_remote_client() {
                let _ = app.audio.send(orbis_types::OrbisCommand::FlushQueue);
            }
            async {}
        })
        .detach();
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

    on_app!(AppAbout, |app, _w, _cx| {
        app.open_about_modal();
    });
    on_app!(CheckUpdates, |app, _w, cx| {
        app.check_for_updates(true, cx);
    });
    on_app!(OpenRemotePair, |app, _w, _cx| {
        app.open_remote_pair();
    });
    on_app!(ResetDeckMenu, |app, _w, _cx| {
        let _ = app.reset_workspace_safe();
    });
    on_app!(WindowMinimize, |_app, win, _cx| {
        win.minimize_window();
    });
    on_app!(WindowZoom, |_app, win, _cx| {
        win.zoom_window();
    });
    cx.on_action(move |a: &crate::sleep_timer::SetSleepTimer, cx| {
        let minutes = a.minutes;
        cx.defer(move |cx| {
            let _ = handle.update(cx, |app, _w, cx| {
                app.set_sleep_timer(minutes, cx);
                cx.notify();
            });
        });
    });
    cx.on_action(move |a: &RunShortcut, cx| {
        let id = a.id.clone();
        cx.defer(move |cx| {
            let _ = handle.update(cx, |app, _w, cx| {
                app.run_shortcut(&id, cx);
                cx.notify();
            });
        });
    });
    // Recording a shortcut must see chords before they fire their bindings; also hides the ⌘ hints on any key.
    let _ = handle.update(cx, |_, window, cx| {
        let entity = cx.entity().downgrade();
        cx.intercept_keystrokes(move |ev, _w, cx| {
            if entity.update(cx, |app, cx| app.intercept_keystroke(&ev.keystroke, cx)).unwrap_or(false) {
                cx.stop_propagation();
            }
        })
        .detach();
        // ⌘-tab away never delivers the ⌘ release; drop the hint state when the window deactivates.
        cx.observe_window_activation(window, |app, window, cx| {
            if !window.is_window_active() {
                app.on_modifiers(gpui::Modifiers::default(), cx);
            }
        })
        .detach();
    });
}

/// Fixed system chords plus every bound catalog shortcut. Caret/clipboard chords yield to a focused text field.
pub fn bind_all_keys(cx: &mut App, overrides: &BTreeMap<String, String>) {
    cx.clear_key_bindings();
    cx.bind_keys([
        KeyBinding::new("cmd-q", QuitApp, None),
        KeyBinding::new("cmd-h", HideApp, None),
        KeyBinding::new("alt-cmd-h", HideOtherApps, None),
        KeyBinding::new("cmd-shift-r", ResetDeckMenu, None),
        KeyBinding::new("cmd-m", WindowMinimize, None),
    ]);
    cx.bind_keys(crate::shortcuts::bindings(overrides).into_iter().filter(|(_, c)| Keystroke::parse(c).is_ok()).map(|(id, chord)| {
        let ctx = crate::shortcuts::is_text_chord(&chord).then_some("!editing");
        KeyBinding::new(&chord, RunShortcut { id: id.into() }, ctx)
    }));
}
