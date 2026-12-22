use crate::assets::OrbisAssets;
use crate::remote_bridge::RemoteConnectSession;
use crate::responsive::{FULL_WIN_MIN_H, FULL_WIN_MIN_W};
use crate::state::OrbisApp;
use gpui::{App, AppContext, Application, Bounds, TitlebarOptions, WindowBackgroundAppearance, WindowBounds, WindowOptions, point, px, size};

pub fn run_orbis_gui() {
    launch_gui(None);
}
pub fn run_orbis_gui_remote(session: RemoteConnectSession) {
    launch_gui(Some(session));
}

fn launch_gui(remote_session: Option<RemoteConnectSession>) {
    let mut pending = remote_session;
    let application = Application::new().with_assets(OrbisAssets);
    application.on_reopen(crate::desktop_widgets::lifecycle::on_reopen);
    application.run(move |cx: &mut App| {
        let italic = std::borrow::Cow::Borrowed(&include_bytes!("../assets/fonts/PlayfairDisplay-Italic.ttf")[..]);
        if let Err(e) = cx.text_system().add_fonts(vec![italic]) {
            eprintln!("[orbis] Playfair Display not loaded, mix titles fall back to the UI font: {e}");
        }
        let bounds = Bounds::centered(None, size(px(1360.0), px(860.0)), cx);
        let boot = match OrbisApp::boot(pending.take()) {
            Ok(boot) => boot,
            Err(e) => {
                eprintln!("[orbis] could not start: {e:#}");
                cx.quit();
                return;
            }
        };
        let titlebar =
            TitlebarOptions { title: Some("Orbis Music".into()), appears_transparent: true, traffic_light_position: Some(point(px(16.0), px(12.0))) };
        let opts = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(FULL_WIN_MIN_W), px(FULL_WIN_MIN_H))),
            titlebar: Some(titlebar),
            window_background: WindowBackgroundAppearance::Blurred,
            focus: true,
            // Shown below: with the Classic Amp skin this window is its library, which starts hidden.
            show: false,
            ..Default::default()
        };
        if let Ok(win_handle) = cx.open_window(opts, |_, cx| {
            cx.new(|cx| {
                let mut app = OrbisApp::new(cx, boot);
                app.remote_bridge.start_local_uds();
                app
            })
        }) {
            let loc = win_handle.read_with(cx, |app, _| app.session.locale).unwrap_or(orbis_types::LocaleId::En);
            crate::app_menus::install_app_menus(cx, win_handle, loc);
            let any = win_handle.into();
            let _ = win_handle.update(cx, |app, window, cx| {
                if !app.amp.is_on() {
                    crate::desktop_widgets::window_ctl::order_front(window);
                }
                app.desktop_widgets.main_window = Some(any);
                app.sync_desktop_widgets(cx);
            });
            crate::desktop_widgets::lifecycle::install(win_handle, cx);
            crate::spotlight::install(win_handle, cx);
        } else {
            cx.on_window_closed(|cx| cx.quit()).detach();
        }
        cx.activate(true);
    });
}
