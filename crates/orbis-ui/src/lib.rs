pub mod about_modal;
pub mod actions;
pub mod ai_actions;
pub mod album_card;
pub mod album_detail;
pub mod album_logic;
pub mod albums;
pub mod app_menus;
pub mod artists;
pub mod assets;
pub mod avatar_menu;
pub mod cmd_k_palette;
pub mod composers;
pub mod compositions;
pub mod core_facade;
pub mod core_sync;
pub mod cover;
pub mod deck_layout_host;
pub mod deck_materializer;
pub mod device_actions;
pub mod favorites;
pub mod genre_art;
pub mod genre_catalog;
pub mod genre_data;
pub mod genre_detail;
pub mod genres;
pub mod graph_credits_panel;
pub mod hero;
pub mod history;
pub mod i18n;
pub mod karaoke_view;
pub mod keymap;
pub mod keymap_views;
pub mod lens_bookmarks;
pub mod lens_drawer;
pub mod library_logic;
pub mod listen_later;
pub mod markdown;
pub mod menubar;
pub mod metadata_actions;
pub mod metadata_modal;
pub mod metadata_panel;
pub mod mini_player;
pub mod modals;
pub mod nav_state;
pub mod output_picker;
pub mod volume_morph;
pub mod peq_canvas;
pub mod peq_controls;
pub mod play_morph;
pub mod player_bar;
pub mod playlist;
pub mod queue;
pub mod rating;
pub mod radio;
pub mod remote_bridge;
pub mod remote_pair_modal;
pub mod responsive;
pub mod search;
pub mod settings;
pub mod shelf;
pub mod sidebar;
pub mod state;
pub mod subpage_stage;
pub mod tag_editor_modal;
pub mod theme;
pub mod thumb_cache;
pub mod toast;
pub mod topbar;
pub mod track_list;
pub mod tracks;
pub mod update_actions;
pub mod user_tags;
pub mod view_controls;
pub mod voice_actions;
pub mod vu_spectrum_canvas;
pub mod wave_canvas;

pub use remote_bridge::RemoteConnectSession;

use assets::OrbisAssets;
use avatar_menu::render_avatar_menu;
use deck_layout_host::{layout_has_sidebar, render_deck_window};
use deck_materializer::apply_deck_theme;
use gpui::{
    App, Application, Bounds, Context, CursorStyle, Focusable, InteractiveElement, IntoElement,
    MouseButton, MouseMoveEvent, ParentElement, Render, Styled,
    TitlebarOptions, Window, WindowBackgroundAppearance, WindowBounds, WindowOptions, div,
    point, prelude::*, px, size,
};
use mini_player::render_mini_player;
use modals::render_modal;
use output_picker::render_output_picker;
use responsive::{FULL_WIN_MIN_H, FULL_WIN_MIN_W, LayoutMetrics, SIDEBAR_COLLAPSE_W};
use sidebar::render_sidebar;
use state::{OrbisApp, SIDEBAR_MAX_WIDTH, SIDEBAR_MIN_WIDTH};
use std::time::Instant;
use theme::Palette;
use toast::render_toaster;
use topbar::render_titlebar;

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
        let deck_sidebar = layout_has_sidebar(&self.engine_ui.deck_bundle.layout);
        self.layout = LayoutMetrics::compute(vw, vh, slots.show_sidebar && deck_sidebar, self.sidebar_width, self.compact_sidebar_open);
        let blur_on = self.mini_player.active || (self.layout.sidebar_shown() && slots.sidebar_blur);
        if self.applied_blur != blur_on {
            self.applied_blur = blur_on;
            window.set_background_appearance(if blur_on { WindowBackgroundAppearance::Blurred } else { WindowBackgroundAppearance::Opaque });
        }
        if self.output_picker.step().1 { window.request_animation_frame(); }
        if self.vol_ui.step(if self.session.muted { 0 } else { self.session.volume }) { window.request_animation_frame(); }
        let now = Instant::now();
        if self.toasts.step(now)
            || (slots.logo_pulse && self.layout.sidebar_shown() && self.is_playing())
            || self.engine_ui.ai_busy
            || self.search_view.has_active_spinners()
            || !self.engine_ui.meta.busy_albums.is_empty()
            || !self.engine_ui.meta.busy_tracks.is_empty()
        {
            window.request_animation_frame();
        }

        if self.nav == state::ActiveNav::Search {
            self.search_view.sync_caches(&self.tracks, &self.track_index, self.tracks_rev);
        }
        let active_modal = self.modal.clone();
        let live_meter = self.audio.meter_snapshot();
        let meter_snap = slots.show_vu_strip.then(|| live_meter.clone());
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
                } else if this.vol_ui.dragging {
                    this.drag_volume_at(ev.position.x);
                    cx.notify();
                } else if this.wave_dragging {
                    this.scrub_waveform_at(ev.position.x);
                    cx.notify();
                } else if this.engine_ui.peq_dragging_band.is_some() {
                    this.drag_peq_band_at(ev.position);
                    cx.notify();
                } else if this.search_view.selecting {
                    search::input_box::handle_search_mouse_drag(this, ev.position);
                    cx.notify();
                }
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, cx| {
                if this.resizing_sidebar || this.wave_dragging || this.vol_ui.dragging || this.engine_ui.peq_dragging_band.is_some() || this.search_view.selecting {
                    this.resizing_sidebar = false;
                    this.wave_dragging = false;
                    this.vol_ui.dragging = false;
                    this.search_view.selecting = false;
                    if this.engine_ui.peq_dragging_band.take().is_some() { this.persist(); }
                    cx.notify();
                }
            }))
            .on_mouse_up_out(MouseButton::Left, cx.listener(|this, _, _, cx| {
                if this.resizing_sidebar || this.wave_dragging || this.vol_ui.dragging || this.engine_ui.peq_dragging_band.is_some() || this.search_view.selecting {
                    this.resizing_sidebar = false;
                    this.wave_dragging = false;
                    this.vol_ui.dragging = false;
                    this.search_view.selecting = false;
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
            .child(render_deck_window(self, p, &live_meter, meter_snap, cx))
            .when(self.karaoke_open, |el| el.child(karaoke_view::render_karaoke_overlay(self, p, cx)))
            .when_some(drawer_sidebar, |el, d| el.child(d))
            .child(render_titlebar(self, p, cx))
            .when(layout.sidebar_shown() && !self.karaoke_open, |el| el.child(render_output_picker(self, p, cx)))
            .when(self.avatar_menu_open, |el| el.child(render_avatar_menu(self, p, cx)))
            .when(self.ai_ui.model_menu.open.is_some(), |el| el.child(settings::render_ai_model_menu(self, p, cx)))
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
        if let Ok(win_handle) = cx.open_window(opts, |_, cx| {
            cx.new(|cx| { let mut app = OrbisApp::new_with_remote(cx, session); app.remote_bridge.start_local_uds(); app })
        }) {
            let loc = win_handle.read_with(cx, |app, _| app.session.locale).unwrap_or(orbis_types::LocaleId::En);
            app_menus::install_app_menus(cx, win_handle, loc);
        }
        cx.on_window_closed(|cx| cx.quit()).detach();
        cx.activate(true);
    });
}
