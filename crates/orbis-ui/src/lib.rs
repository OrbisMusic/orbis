pub mod actions;
pub mod ai_actions;
pub mod album_card;
pub mod album_detail;
pub mod album_logic;
pub mod albums;
mod app_launch;
pub mod assets;
pub mod avatar_menu;
pub mod cmd_k_palette;
pub mod core_facade;
pub mod core_sync;
pub mod cover;
pub mod deck_materializer;
pub mod device_actions;
pub mod favorites;
pub mod frame_loop;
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
pub mod native_slots;
pub mod native_stage;
pub mod nav_state;
pub mod output_picker;
pub mod peq_canvas;
pub mod peq_controls;
pub mod play_morph;
pub mod player_bar;
pub mod playlist;
pub mod queue;
pub mod remote_bridge;
pub mod remote_pair_modal;
pub mod responsive;
pub mod settings;
pub mod shelf;
mod shell_actions;
pub mod shell_host;
mod shell_input;
mod shell_logic;
pub mod shell_materializer;
mod shell_overlays;
pub mod shell_state;
mod shell_style;
pub mod sidebar;
pub mod state;
pub mod tag_editor_modal;
pub mod theme;
pub mod theme_metrics;
pub mod thumb_cache;
pub mod toast;
pub mod topbar;
pub mod track_list;
pub mod tracks;
mod ui_commands;
mod ui_commands_ws;
pub mod ui_socket;
pub mod voice_actions;
pub mod vu_spectrum_canvas;
pub mod wave_canvas;
pub mod workspace_sync;

pub use app_launch::{run_orbis_gui, run_orbis_gui_remote};
pub use remote_bridge::RemoteConnectSession;

use avatar_menu::render_avatar_menu;
use gpui::{
    App, Context, Focusable, InteractiveElement, IntoElement, MouseButton, MouseMoveEvent,
    ParentElement, Render, Styled, Window, WindowBackgroundAppearance, div, prelude::*,
};
use mini_player::render_mini_player;
use modals::render_modal;
use output_picker::render_output_picker;
use responsive::{LayoutMetrics, SIDEBAR_COLLAPSE_W};
use shell_host::render_shell_window;
use shell_overlays::render_settings_modal;
use sidebar::render_compact_drawer;
use state::{OrbisApp, SIDEBAR_MAX_WIDTH, SIDEBAR_MIN_WIDTH};
use toast::render_toaster;
use topbar::render_titlebar;

fn finish_drag(this: &mut OrbisApp, cx: &mut Context<OrbisApp>) {
    if !this.shell.listeners.is_empty() {
        this.shell_window_event(None, "window_mouse_up", serde_json::json!({}), cx);
    }
    if this.shell.finish_divider() {
        cx.notify();
    }
    if this.resizing_sidebar || this.wave_dragging || this.engine_ui.peq_dragging_band.is_some() {
        this.resizing_sidebar = false;
        this.wave_dragging = false;
        if this.engine_ui.peq_dragging_band.take().is_some() {
            this.persist();
        }
        cx.notify();
    }
}

impl Focusable for OrbisApp {
    fn focus_handle(&self, _cx: &App) -> gpui::FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for OrbisApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if window.focused(cx).is_none() {
            window.focus(&self.focus_handle);
        }
        let metrics = self.engine_ui.theme_metrics.clone();
        let p = self.shell_palette().with_metrics(&metrics);
        let zoom = p.m.zoom;
        let slots = self.session.slots;
        let vp = window.viewport_size();
        let (vw, vh) = (f32::from(vp.width), f32::from(vp.height));
        if vw / zoom >= SIDEBAR_COLLAPSE_W && self.compact_sidebar_open {
            self.compact_sidebar_open = false;
        }
        let frame = self.prepare_shell_frame(window, cx);
        self.layout = LayoutMetrics::compute_zoomed(
            vw,
            vh,
            zoom,
            slots.show_sidebar && frame.has_sidebar,
            self.sidebar_width,
            self.compact_sidebar_open,
        );
        let blur_on =
            self.mini_player.active || (self.layout.sidebar_shown() && slots.sidebar_blur);
        if self.applied_blur != blur_on {
            self.applied_blur = blur_on;
            window.set_background_appearance(if blur_on {
                WindowBackgroundAppearance::Blurred
            } else {
                WindowBackgroundAppearance::Opaque
            });
        }
        let now = std::time::Instant::now();
        let transient = self.output_picker.step().1 | self.toasts.step(now);
        if frame_loop::should_request_next_frame(self.frame_demand(transient)) {
            window.request_animation_frame();
        }

        let active_modal = self.modal.clone();
        let live_meter = self.audio.meter_snapshot();
        let mini_active = self.mini_player.active;

        let root = div()
            .id("orbis-root")
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::handle_key_down))
            .when_some(self.resize_cursor(), |el, c| el.cursor(c))
            .capture_any_mouse_down(cx.listener(|this, _, _, _| {
                this.shell.input = None;
                this.shell.focused_mod = None;
            }))
            .on_mouse_move(cx.listener(move |this, ev: &MouseMoveEvent, _, cx| {
                if !this.shell.listeners.is_empty() {
                    let pos = serde_json::json!({ "x": f32::from(ev.position.x), "y": f32::from(ev.position.y) });
                    this.shell_window_event(None, "window_mouse_move", pos, cx);
                }
                if this
                    .shell
                    .drag_divider_to(f32::from(ev.position.x), f32::from(ev.position.y))
                {
                    cx.notify();
                } else if this.resizing_sidebar {
                    let max_w =
                        (this.layout.win_w * 0.34).clamp(SIDEBAR_MIN_WIDTH, SIDEBAR_MAX_WIDTH);
                    this.sidebar_width =
                        (f32::from(ev.position.x) / zoom).clamp(SIDEBAR_MIN_WIDTH, max_w);
                    cx.notify();
                } else if this.wave_dragging {
                    this.scrub_waveform_at(ev.position.x);
                    cx.notify();
                } else if this.engine_ui.peq_dragging_band.is_some() {
                    this.drag_peq_band_at(ev.position);
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| finish_drag(this, cx)),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| finish_drag(this, cx)),
            )
            .relative()
            .size_full()
            .font_family(metrics.ui_font)
            .text_color(p.ink)
            .flex()
            .flex_col()
            .overflow_hidden();

        if mini_active {
            return root.child(render_mini_player(self, p, now, cx));
        }

        let layout = self.layout;
        let drawer_sidebar = layout
            .sidebar_overlay()
            .then(|| render_compact_drawer(self, p, cx));

        root.child(render_shell_window(self, p, &live_meter, cx))
            .when(self.karaoke_open, |el| {
                el.child(karaoke_view::render_karaoke_overlay(self, p, cx))
            })
            .when_some(drawer_sidebar, |el, d| el.child(d))
            .when(frame.has_titlebar, |el| {
                el.child(render_titlebar(self, p, cx))
            })
            .when(layout.sidebar_shown() && !self.karaoke_open, |el| {
                el.child(render_output_picker(self, p, cx))
            })
            .when(self.avatar_menu_open, |el| {
                el.child(render_avatar_menu(self, p, cx))
            })
            .when(self.ai_ui.model_menu.open.is_some(), |el| {
                el.child(settings::render_ai_model_menu(self, p, cx))
            })
            .when(frame.settings_modal, |el| {
                el.child(render_settings_modal(self, p, cx))
            })
            .when_some(active_modal, |el, m| {
                el.child(render_modal(self, &m, p, cx))
            })
            .when(!self.toasts.is_empty(), |el| {
                el.child(render_toaster(self, p, now, cx))
            })
    }
}
