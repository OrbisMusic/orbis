pub mod actions;
pub mod ai_actions;
pub mod album_card;
pub mod album_detail;
pub mod album_logic;
pub mod albums;
pub mod assets;
pub mod avatar_menu;
pub mod cmd_k_palette;
pub mod core_facade;
pub mod core_sync;
pub mod cover;
pub mod deck_materializer;
pub mod device_actions;
pub mod favorites;
pub mod genre_art;
pub mod genre_catalog;
pub mod genre_data;
pub mod genre_detail;
pub mod genres;
pub mod hero;
pub mod history;
pub mod i18n;
pub mod keymap;
pub mod lens_drawer;
pub mod library_logic;
pub mod listen_later;
pub mod menubar;
pub mod mini_player;
pub mod modals;
pub mod nav_state;
pub mod output_picker;
pub mod peq_canvas;
pub mod play_morph;
pub mod player_bar;
pub mod playlist;
pub mod queue;
pub mod remote_bridge;
pub mod remote_pair_modal;
pub mod responsive;
pub mod settings;
pub mod shelf;
pub mod sidebar;
pub mod state;
pub mod theme;
pub mod thumb_cache;
pub mod toast;
pub mod topbar;
pub mod track_list;
pub mod tracks;
pub mod vu_spectrum_canvas;
pub mod wave_canvas;

pub use remote_bridge::RemoteConnectSession;

use albums::render_albums_page;
use assets::OrbisAssets;
use avatar_menu::render_avatar_menu;
use deck_materializer::{apply_deck_theme, render_deck_stage_widgets};
use favorites::render_favorites_page;
use genres::render_genres_page;
use gpui::{
    App, Application, Bounds, Context, CursorStyle, Focusable, InteractiveElement, IntoElement,
    MouseButton, MouseMoveEvent, ParentElement, Render, StatefulInteractiveElement, Styled,
    TitlebarOptions, Window, WindowBackgroundAppearance, WindowBounds, WindowOptions, actions, div,
    point, prelude::*, px, size,
};
use hero::render_hero;
use history::render_history_page;
use listen_later::render_listen_later_page;
use mini_player::render_mini_player;
use modals::render_modal;
use output_picker::render_output_picker;
use player_bar::render_player_bar;
use playlist::render_playlist_page;
use queue::render_queue_page;
use responsive::{FULL_WIN_MIN_H, FULL_WIN_MIN_W, LayoutMetrics, SIDEBAR_COLLAPSE_W};
use settings::render_settings_page;
use shelf::render_shelf;
use sidebar::render_sidebar;
use state::{ActiveNav, OrbisApp, SIDEBAR_MAX_WIDTH, SIDEBAR_MIN_WIDTH};
use std::time::Instant;
use theme::Palette;
use toast::render_toaster;
use topbar::{render_titlebar, render_topbar};
use track_list::render_up_next;
use tracks::render_tracks_page;
use vu_spectrum_canvas::render_spectrum_canvas;

actions!(orbis, [Quit]);

impl Focusable for OrbisApp {
    fn focus_handle(&self, _cx: &App) -> gpui::FocusHandle { self.focus_handle.clone() }
}

impl Render for OrbisApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.focus_handle.is_focused(window) { window.focus(&self.focus_handle); }
        let base_p = Palette::from_theme(self.session.theme, self.session.color_mode);
        let p = apply_deck_theme(base_p, &self.active_deck_id, &self.engine_ui.deck_bundle.theme, self.session.color_mode.is_light());
        let slots = self.session.slots;
        let vp = window.viewport_size();
        let (vw, vh) = (f32::from(vp.width), f32::from(vp.height));
        if vw >= SIDEBAR_COLLAPSE_W && self.compact_sidebar_open { self.compact_sidebar_open = false; }
        let compact_deck = self.active_deck_id == "compact-bar";
        self.layout = LayoutMetrics::compute(vw, vh, slots.show_sidebar && !compact_deck, self.sidebar_width, self.compact_sidebar_open);
        let blur_on = self.mini_player.active || (self.layout.sidebar_shown() && slots.sidebar_blur);
        if self.applied_blur != blur_on {
            self.applied_blur = blur_on;
            window.set_background_appearance(if blur_on { WindowBackgroundAppearance::Blurred } else { WindowBackgroundAppearance::Opaque });
        }
        if self.output_picker.step().1 { window.request_animation_frame(); }
        let now = Instant::now();
        if self.toasts.step(now) { window.request_animation_frame(); }

        let loc = self.session.locale;
        let active_modal = self.modal.clone();
        let live_meter = self.audio.meter_snapshot();
        let meter_snap = slots.show_vu_strip.then(|| live_meter.clone());
        let deck_widgets = render_deck_stage_widgets(self, &live_meter, p, cx);
        let mini_active = self.mini_player.active;

        let root = div()
            .id("orbis-root")
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::handle_key_down))
            .when(self.resizing_sidebar, |el| el.cursor(CursorStyle::ResizeLeftRight))
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _, cx| {
                if this.resizing_sidebar {
                    let max_w = (this.layout.win_w * 0.34).clamp(SIDEBAR_MIN_WIDTH, SIDEBAR_MAX_WIDTH);
                    this.sidebar_width = f32::from(ev.position.x).clamp(SIDEBAR_MIN_WIDTH, max_w);
                    cx.notify();
                } else if this.wave_dragging {
                    this.scrub_waveform_at(ev.position.x);
                    cx.notify();
                } else if this.engine_ui.peq_dragging_band.is_some() {
                    this.drag_peq_band_at(ev.position);
                    cx.notify();
                }
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, cx| {
                if this.resizing_sidebar || this.wave_dragging || this.engine_ui.peq_dragging_band.is_some() {
                    this.resizing_sidebar = false;
                    this.wave_dragging = false;
                    if this.engine_ui.peq_dragging_band.take().is_some() { this.persist(); }
                    cx.notify();
                }
            }))
            .on_mouse_up_out(MouseButton::Left, cx.listener(|this, _, _, cx| {
                if this.resizing_sidebar || this.wave_dragging || this.engine_ui.peq_dragging_band.is_some() {
                    this.resizing_sidebar = false;
                    this.wave_dragging = false;
                    if this.engine_ui.peq_dragging_band.take().is_some() { this.persist(); }
                    cx.notify();
                }
            }))
            .relative().size_full().text_color(p.ink).flex().flex_col().overflow_hidden();

        if mini_active {
            return root.child(render_mini_player(self, p, now, cx));
        }

        let layout = self.layout;
        let drawer_sidebar = layout.sidebar_overlay().then(|| {
            div()
                .id("compact-sidebar-backdrop")
                .absolute().top_0().left_0().right_0().bottom(px(layout.player_h)).bg(p.backdrop)
                .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                    this.compact_sidebar_open = false;
                    this.close_output_picker();
                    cx.notify();
                }))
                .child(div().h_full().w(px(layout.sidebar_w)).shadow_lg().on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()).child(render_sidebar(self, p, cx)))
        });

        root
            .child(
                div()
                    .flex_1().min_h(px(0.0)).w_full().flex()
                    .when(layout.sidebar_pinned(), |el| el.child(render_sidebar(self, p, cx)))
                    .child(
                        div()
                            .id("main-scroll")
                            .flex_1().min_w(px(0.0)).h_full().bg(p.canvas).px(px(layout.main_pad_x))
                            .when(self.nav == ActiveNav::Tracks, |el| el.overflow_hidden().flex().flex_col().child(render_tracks_page(self, p, cx)))
                            .when(self.nav == ActiveNav::History, |el| el.overflow_hidden().flex().flex_col().child(render_history_page(self, p, cx)))
                            .when(self.nav == ActiveNav::Albums && self.selected_album.is_none(), |el| el.overflow_hidden().flex().flex_col().child(render_albums_page(self, p, cx)))
                            .when(!(matches!(self.nav, ActiveNav::Tracks | ActiveNav::History) || (self.nav == ActiveNav::Albums && self.selected_album.is_none())), |el| {
                                el.overflow_y_scroll()
                                    .when(self.nav == ActiveNav::Settings, |el| el.child(render_settings_page(self, p, cx)))
                                    .when(self.nav == ActiveNav::Genres, |el| el.child(render_genres_page(self, p, cx)))
                                    .when(self.nav == ActiveNav::Queue, |el| el.child(render_queue_page(self, p, cx)))
                                    .when(self.nav == ActiveNav::Albums && self.selected_album.is_some(), |el| el.child(render_albums_page(self, p, cx)))
                                    .when(self.nav == ActiveNav::Favorites, |el| el.child(render_favorites_page(self, p, cx)))
                                    .when(self.nav == ActiveNav::ListenLater, |el| el.child(render_listen_later_page(self, p, cx)))
                                    .when_some(match &self.nav { ActiveNav::Playlist(key) => Some(key.clone()), _ => None }, |el, key| el.child(render_playlist_page(self, &key, p, cx)))
                                    .when(!matches!(self.nav, ActiveNav::Settings | ActiveNav::Genres | ActiveNav::Queue | ActiveNav::Albums | ActiveNav::Favorites | ActiveNav::ListenLater | ActiveNav::History | ActiveNav::Playlist(_)), |el| {
                                        el.child(render_topbar(p, loc))
                                            .children(deck_widgets)
                                            .when_some(meter_snap, |el, snap| el.child(div().mb(px(14.0)).child(render_spectrum_canvas(snap, 48, p))))
                                            .when(slots.show_hero && !compact_deck, |el| el.child(render_hero(self, p, cx)))
                                            .when(slots.show_shelf && !compact_deck, |el| el.child(render_shelf(self, p, cx)))
                                            .when(slots.show_up_next && !compact_deck, |el| el.child(render_up_next(self, p, cx)))
                                    })
                            }),
                    ),
            )
            .child(render_player_bar(self, p, cx))
            .when_some(drawer_sidebar, |el, d| el.child(d))
            .child(render_titlebar(self, p, cx))
            .when(layout.sidebar_shown(), |el| el.child(render_output_picker(self, p, cx)))
            .when(self.avatar_menu_open, |el| el.child(render_avatar_menu(self, p, cx)))
            .when_some(active_modal, |el, m| el.child(render_modal(self, &m, p, cx)))
            .when(!self.toasts.is_empty(), |el| el.child(render_toaster(self, p, now, cx)))
    }
}

pub fn run_orbis_gui() { launch_gui(None); }
pub fn run_orbis_gui_remote(session: RemoteConnectSession) { launch_gui(Some(session)); }

fn launch_gui(remote_session: Option<RemoteConnectSession>) {
    let mut pending = remote_session;
    Application::new().with_assets(OrbisAssets).run(move |cx: &mut App| {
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
            cx.new(|cx| { let mut app = OrbisApp::new_with_remote(cx, session); app.remote_bridge.start_local_uds(); app })
        });
        cx.on_window_closed(|cx| cx.quit()).detach();
        cx.on_action(|_: &Quit, cx| cx.quit());
        cx.bind_keys([gpui::KeyBinding::new("cmd-q", Quit, None)]);
        cx.activate(true);
    });
}
