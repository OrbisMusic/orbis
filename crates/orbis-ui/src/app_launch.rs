use crate::assets::OrbisAssets;
use crate::remote_bridge::RemoteConnectSession;
use crate::responsive::{FULL_WIN_MIN_H, FULL_WIN_MIN_W};
use crate::state::OrbisApp;
use gpui::{App, AppContext, Application, Bounds, TitlebarOptions, WindowBackgroundAppearance, WindowBounds, WindowOptions, point, px, size};

pub fn run_orbis_gui() { launch_gui(None); }
pub fn run_orbis_gui_remote(session: RemoteConnectSession) { launch_gui(Some(session)); }

fn launch_gui(remote_session: Option<RemoteConnectSession>) {
    let mut pending = remote_session;
    let application = Application::new().with_assets(OrbisAssets);
    application.on_reopen(crate::desktop_widgets::lifecycle::on_reopen);
    application.run(move |cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(1360.0), px(860.0)), cx);
        let session = pending.take();
        let titlebar = TitlebarOptions {
            title: Some("Orbis Music".into()),
            appears_transparent: true,
            traffic_light_position: Some(point(px(16.0), px(12.0))),
        };
        let opts = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(FULL_WIN_MIN_W), px(FULL_WIN_MIN_H))),
            titlebar: Some(titlebar),
            window_background: WindowBackgroundAppearance::Blurred,
            focus: true,
            ..Default::default()
        };
        if let Ok(win_handle) = cx.open_window(opts, |_, cx| {
            cx.new(|cx| { let mut app = OrbisApp::new_with_remote(cx, session); app.remote_bridge.start_local_uds(); app })
        }) {
            let loc = win_handle.read_with(cx, |app, _| app.session.locale).unwrap_or(orbis_types::LocaleId::En);
            crate::app_menus::install_app_menus(cx, win_handle, loc);
            let any = win_handle.into();
            let _ = win_handle.update(cx, |app, _, cx| {
                app.desktop_widgets.main_window = Some(any);
                app.sync_desktop_widgets(cx);
                if std::env::var_os("ORBIS_WIDGETS_DEMO").is_some() && app.desktop_widgets.count() == 0 {
                    let disp = crate::desktop_widgets::manager::live_displays(cx);
                    if let Some((uuid, ..)) = disp.first() {
                        for (k, s) in [(crate::desktop_widgets::model::WidgetKind::NowPlaying, crate::desktop_widgets::model::WidgetSize::M), (crate::desktop_widgets::model::WidgetKind::Vu, crate::desktop_widgets::model::WidgetSize::S)] {
                            app.desktop_widgets.add(k, s, uuid, None, (12, 6));
                        }
                        app.sync_desktop_widgets(cx);
                    }
                }
            });
            crate::desktop_widgets::lifecycle::install(win_handle, cx);
        } else {
            cx.on_window_closed(|cx| cx.quit()).detach();
        }
        cx.activate(true);
    });
}
