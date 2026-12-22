//! What closing a window does once widgets can outlive the main window.

use super::window_ctl;
use crate::state::OrbisApp;
use gpui::{AnyWindowHandle, App, WindowHandle};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloseAction {
    Quit,
    HideMain,
}

/// Closing the main window quits only when no widget would be left behind and no Spotlight hotkey listens.
pub fn quit_policy(widget_count: usize, spotlight: bool) -> CloseAction {
    if widget_count == 0 && !spotlight { CloseAction::Quit } else { CloseAction::HideMain }
}

/// Wires main-window close, app quit and Dock reopen for a session that may keep widgets alive.
pub fn install(main: WindowHandle<OrbisApp>, cx: &mut App) {
    let main_any: AnyWindowHandle = main.into();
    let _ = main.update(cx, |_, window, cx| {
        let app = cx.entity();
        window.on_window_should_close(cx, move |window, cx| match quit_policy(app.read(cx).desktop_widgets.count(), crate::spotlight::hotkey_active()) {
            CloseAction::HideMain => {
                app.update(cx, |a, _| {
                    a.visualizer.open = false;
                    a.visualizer.fullscreen = false;
                    #[cfg(all(target_os = "macos", feature = "visualizer"))]
                    {
                        a.visualizer.stage = None;
                    }
                });
                window_ctl::order_out(window);
                false
            }
            CloseAction::Quit => true,
        });
    });
    cx.on_window_closed(move |cx| {
        if !cx.windows().contains(&main_any) {
            cx.quit();
        }
    })
    .detach();
    MAIN.with(|m| m.set(Some(main_any)));
}

thread_local! {
    static MAIN: std::cell::Cell<Option<AnyWindowHandle>> = const { std::cell::Cell::new(None) };
}

/// Dock-icon reopen handler; register on `Application` before `run`.
pub fn on_reopen(cx: &mut App) {
    if let Some(main) = MAIN.with(|m| m.get()) {
        // The Classic Amp skin's own windows come back with the app; its library stays hidden until asked for.
        if main.downcast::<OrbisApp>().and_then(|h| h.read(cx).ok()).is_some_and(|a| a.amp.is_on()) {
            cx.activate(true);
            return;
        }
        show_main(main, cx);
    }
}

/// Brings the (possibly hidden) main window back.
pub fn show_main(main: AnyWindowHandle, cx: &mut App) {
    let _ = main.update(cx, |_, window, _| window_ctl::order_front(window));
    cx.activate(true);
}
