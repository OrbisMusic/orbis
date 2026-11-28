use crate::assets::OrbisAssets;
use crate::remote_bridge::RemoteConnectSession;
use crate::responsive::{FULL_WIN_MIN_H, FULL_WIN_MIN_W};
use crate::state::OrbisApp;
use gpui::{
    App, AppContext, Application, Bounds, TitlebarOptions, WindowBackgroundAppearance,
    WindowBounds, WindowOptions, actions, point, px, size,
};

actions!(orbis, [Quit]);

pub fn run_orbis_gui() {
    launch_gui(None);
}

pub fn run_orbis_gui_remote(session: RemoteConnectSession) {
    launch_gui(Some(session));
}

fn launch_gui(remote_session: Option<RemoteConnectSession>) {
    let mut pending = remote_session;
    Application::new()
        .with_assets(OrbisAssets)
        .run(move |cx: &mut App| {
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
            let _ = cx.open_window(opts, |_, cx| {
                cx.new(|cx| {
                    let mut app = OrbisApp::new_with_remote(cx, session);
                    app.remote_bridge.start_local_uds();
                    app
                })
            });
            cx.on_window_closed(|cx| cx.quit()).detach();
            cx.on_action(|_: &Quit, cx| cx.quit());
            cx.bind_keys([gpui::KeyBinding::new("cmd-q", Quit, None)]);
            cx.activate(true);
        });
}
