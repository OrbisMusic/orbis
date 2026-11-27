pub mod actions;
pub mod album_detail;
pub mod album_logic;
pub mod albums;
pub mod assets;
pub mod avatar_menu;
pub mod cover;
pub mod deck_materializer;
pub mod genre_art;
pub mod genre_catalog;
pub mod genres;
pub mod hero;
pub mod i18n;
pub mod keymap;
pub mod lens_drawer;
pub mod library_logic;
pub mod menubar;
pub mod modals;
pub mod output_picker;
pub mod peq_canvas;
pub mod play_morph;
pub mod player_bar;
pub mod queue;
pub mod remote_pair_modal;
pub mod settings;
pub mod shelf;
pub mod sidebar;
pub mod state;
pub mod theme;
pub mod toast;
pub mod topbar;
pub mod track_list;
pub mod tracks;
pub mod vu_spectrum_canvas;
pub mod wave_canvas;

use albums::render_albums_page;
use assets::OrbisAssets;
use avatar_menu::render_avatar_menu;
use genres::render_genres_page;
use gpui::{
    App, Application, Bounds, Context, CursorStyle, Focusable, InteractiveElement, IntoElement,
    MouseButton, MouseMoveEvent, ParentElement, Render, StatefulInteractiveElement, Styled,
    TitlebarOptions, Window, WindowBackgroundAppearance, WindowBounds, WindowOptions, actions, div,
    point, prelude::*, px, size,
};
use hero::render_hero;
use modals::render_modal;
use output_picker::render_output_picker;
use player_bar::render_player_bar;
use queue::render_queue_page;
use settings::render_settings_page;
use shelf::render_shelf;
use sidebar::render_sidebar;
use state::{ActiveNav, OrbisApp, SIDEBAR_MAX_WIDTH, SIDEBAR_MIN_WIDTH};
use theme::Palette;
use toast::render_toaster;
use topbar::{render_titlebar, render_topbar};
use track_list::render_up_next;
use tracks::render_tracks_page;
use vu_spectrum_canvas::render_spectrum_canvas;
use std::time::Instant;

actions!(orbis, [Quit]);

impl Focusable for OrbisApp {
    fn focus_handle(&self, _cx: &App) -> gpui::FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for OrbisApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.focus_handle.is_focused(window) {
            window.focus(&self.focus_handle);
        }
        let p = Palette::from_theme(self.session.theme, self.session.color_mode);
        let slots = self.session.slots;
        let blur_on = slots.show_sidebar && slots.sidebar_blur;
        if self.applied_blur != blur_on {
            self.applied_blur = blur_on;
            window.set_background_appearance(if blur_on {
                WindowBackgroundAppearance::Blurred
            } else {
                WindowBackgroundAppearance::Opaque
            });
        }
        if self.output_picker.step().1 {
            window.request_animation_frame();
        }
        let now = Instant::now();
        if self.toasts.step(now) {
            window.request_animation_frame();
        }
        let loc = self.session.locale;
        let active_modal = self.modal.clone();
        let meter_snap = if slots.show_vu_strip { Some(self.audio.meter_snapshot()) } else { None };

        div()
            .id("orbis-root")
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::handle_key_down))
            .when(self.resizing_sidebar, |el| el.cursor(CursorStyle::ResizeLeftRight))
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _, cx| {
                if this.resizing_sidebar {
                    this.sidebar_width = f32::from(ev.position.x).clamp(SIDEBAR_MIN_WIDTH, SIDEBAR_MAX_WIDTH);
                    cx.notify();
                }
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, cx| {
                if this.resizing_sidebar { this.resizing_sidebar = false; cx.notify(); }
            }))
            .on_mouse_up_out(MouseButton::Left, cx.listener(|this, _, _, cx| {
                if this.resizing_sidebar { this.resizing_sidebar = false; cx.notify(); }
            }))
            .relative().size_full().text_color(p.ink).flex().flex_col().overflow_hidden()
            .child(
                div()
                    .flex_1().min_h(px(0.0)).w_full().flex()
                    .when(slots.show_sidebar, |el| el.child(render_sidebar(self, p, cx)))
                    .child(
                        div()
                            .id("main-scroll").flex_1().min_w(px(0.0)).h_full().bg(p.canvas).overflow_y_scroll().px(px(36.0))
                            .when(self.nav == ActiveNav::Settings, |el| el.child(render_settings_page(self, p, cx)))
                            .when(self.nav == ActiveNav::Genres, |el| el.child(render_genres_page(self, p, cx)))
                            .when(self.nav == ActiveNav::Queue, |el| el.child(render_queue_page(self, p, cx)))
                            .when(self.nav == ActiveNav::Albums, |el| el.child(render_albums_page(self, p, cx)))
                            .when(self.nav == ActiveNav::Tracks, |el| el.child(render_tracks_page(self, p, cx)))
                            .when(!matches!(self.nav, ActiveNav::Settings | ActiveNav::Genres | ActiveNav::Queue | ActiveNav::Albums | ActiveNav::Tracks), |el| {
                                el.child(render_topbar(p, loc))
                                    .when_some(meter_snap, |el, snap| el.child(div().mb(px(14.0)).child(render_spectrum_canvas(snap, 48, p))))
                                    .when(slots.show_hero, |el| el.child(render_hero(self, p, cx)))
                                    .when(slots.show_shelf, |el| el.child(render_shelf(self, p, cx)))
                                    .when(slots.show_up_next, |el| el.child(render_up_next(self, p, cx)))
                            }),
                    ),
            )
            .child(render_player_bar(self, p, cx))
            .child(render_titlebar(self, p, cx))
            .when(slots.show_sidebar, |el| el.child(render_output_picker(self, p, cx)))
            .when(self.avatar_menu_open, |el| el.child(render_avatar_menu(self, p, cx)))
            .when_some(active_modal, |el, m| el.child(render_modal(self, &m, p, cx)))
            .when(!self.toasts.is_empty(), |el| el.child(render_toaster(self, p, now, cx)))
    }
}

pub fn run_orbis_gui() {
    launch_gui(None);
}

pub fn run_orbis_gui_remote(remote_host: String) {
    launch_gui(Some(remote_host));
}

fn launch_gui(remote_host: Option<String>) {
    Application::new().with_assets(OrbisAssets).run(move |cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(1360.0), px(860.0)), cx);
        let host_copy = remote_host.clone();
        let _ = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("Orbis Music".into()),
                    appears_transparent: true,
                    traffic_light_position: Some(point(px(16.0), px(12.0))),
                }),
                window_background: WindowBackgroundAppearance::Blurred,
                focus: true,
                ..Default::default()
            },
            |_, cx| cx.new(|cx| OrbisApp::new_with_remote(cx, host_copy)),
        );
        cx.on_window_closed(|cx| cx.quit()).detach();
        cx.on_action(|_: &Quit, cx| cx.quit());
        cx.bind_keys([gpui::KeyBinding::new("cmd-q", Quit, None)]);
        cx.activate(true);
    });
}
