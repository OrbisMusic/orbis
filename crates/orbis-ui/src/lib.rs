pub mod about_modal;
pub mod actions;
pub mod ai_actions;
pub mod album_card;
pub mod album_detail;
pub mod album_logic;
pub mod albums;
pub mod app_launch;
pub mod app_menus;
pub mod artists;
pub mod assets;
pub mod avatar_menu;
pub mod bg_cache;
pub mod bookmarks;
pub mod carousel_drag;
pub mod cmd_k_palette;
pub mod composers;
pub mod compositions;
pub mod core_facade;
pub mod core_sync;
pub mod cover;
pub mod cover_pattern;
pub mod deck_materializer;
pub mod desktop_widgets;
pub mod detail_page;
pub mod device_actions;
pub mod display_sync;
pub mod dock_icon;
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
pub mod home_modules;
pub mod i18n;
pub mod karaoke_view;
pub mod keymap;
pub mod keymap_views;
pub mod lens_bookmarks;
pub mod lens_drawer;
pub mod library_logic;
mod library_remove;
mod library_view;
pub mod listen_later;
pub mod made_for_you;
pub mod markdown;
pub mod media_remote;
pub mod menubar;
pub mod metadata_actions;
pub mod metadata_modal;
pub mod metadata_panel;
pub mod mini_player;
pub mod mix_engine;
pub mod modals;
pub mod native_slots;
pub mod native_stage;
pub mod nav_history;
pub mod nav_state;
pub mod output_picker;
pub mod peq_canvas;
pub mod peq_controls;
pub mod play_morph;
pub mod player_bar;
pub mod player_bar_right;
pub mod playlist;
pub mod popover_menu;
pub mod queue;
pub mod radio;
pub mod rating;
pub mod region_views;
pub mod remote_bridge;
pub mod remote_pair_modal;
pub mod render_counters;
#[cfg(test)]
mod render_tests;
pub mod responsive;
#[cfg(test)]
mod scale_bench;
pub mod search;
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
pub(crate) mod shortcuts;
pub mod sidebar;
pub mod sidebar_logo;
pub mod sleep_timer;
pub mod smart_playlist;
pub mod spectrogram_view;
pub mod spotlight;
pub mod state;
pub mod subpage_stage;
pub mod tag_editor_modal;
pub mod text_field;
pub mod theme;
pub mod theme_metrics;
pub mod thumb_cache;
pub mod toast;
pub mod tooltip;
pub mod topbar;
pub mod track_list;
pub mod tracks;
mod ui_commands;
mod ui_commands_ws;
pub mod ui_socket;
pub mod update_actions;
pub mod user_tags;
pub mod versions_lab;
pub mod view_controls;
pub mod visualizer;
pub mod voice_actions;
pub mod volume_actions;
pub mod volume_morph;
pub mod vu_spectrum_canvas;
pub mod wave_canvas;
pub mod workspace_sync;

pub use app_launch::{run_orbis_gui, run_orbis_gui_remote};
pub use remote_bridge::RemoteConnectSession;

use avatar_menu::render_avatar_menu;
use gpui::{
    App, Context, Focusable, InteractiveElement, IntoElement, MouseButton, MouseMoveEvent, NavigationDirection, ParentElement, Render, Styled, Window,
    WindowBackgroundAppearance, div, prelude::*,
};
use mini_player::render_mini_player;
use modals::render_modal;
use output_picker::render_output_picker;
use responsive::{LayoutMetrics, SIDEBAR_COLLAPSE_W};
use shell_host::render_shell_window;
use shell_overlays::render_settings_modal;
use sidebar::render_sidebar;
use state::{OrbisApp, SIDEBAR_MAX_WIDTH, SIDEBAR_MIN_WIDTH};
use std::time::Instant;
use toast::render_toaster;
use topbar::render_titlebar;

/// Root pointer tracking for drags and shell `window_mouse_move`.
fn root_mouse_move(this: &mut OrbisApp, ev: &MouseMoveEvent, zoom: f32, window: &mut Window, cx: &mut Context<OrbisApp>) {
    if this.viz_pointer(f32::from(ev.position.y), f32::from(window.viewport_size().height)) {
        cx.notify();
    }
    if !this.shell.listeners.is_empty() {
        let pos = serde_json::json!({ "x": f32::from(ev.position.x), "y": f32::from(ev.position.y) });
        this.shell_window_event(None, "window_mouse_move", pos, cx);
    }
    if this.shell.drag_divider_to(f32::from(ev.position.x), f32::from(ev.position.y)) {
        cx.notify();
    } else if this.resizing_sidebar {
        let max_w = (this.layout.win_w * 0.34).clamp(SIDEBAR_MIN_WIDTH, SIDEBAR_MAX_WIDTH);
        this.sidebar_width = (f32::from(ev.position.x) / zoom).clamp(SIDEBAR_MIN_WIDTH, max_w);
        cx.notify();
    } else if this.mini_player.knob_drag.is_some() {
        this.drag_mini_knob(f32::from(ev.position.x), f32::from(ev.position.y));
        cx.notify();
    } else if this.vol_ui.dragging {
        this.drag_volume_at(ev.position.x);
        cx.notify();
    } else if this.carousel_drag.is_some() {
        // A child can swallow the mouse-up (e.g. a button's stop_propagation); drop the drag then.
        if ev.pressed_button == Some(MouseButton::Left) {
            this.drag_carousel_to(ev.position.x, zoom);
        } else {
            this.carousel_drag = None;
        }
        cx.notify();
    } else if this.wave_dragging {
        this.scrub_waveform_at(ev.position.x);
        cx.notify();
    } else if this.engine_ui.peq_dragging_band.is_some() {
        this.drag_peq_band_at(ev.position);
        cx.notify();
    } else if this.engine_ui.hs_drag.is_some() {
        // A child can swallow the mouse-up; never let a HeadSpace slider follow a released mouse.
        if ev.pressed_button == Some(MouseButton::Left) {
            this.drag_headspace_at(ev.position);
        } else if this.engine_ui.hs_drag.take().is_some() {
            this.persist();
        }
        cx.notify();
    } else if this.search_view.selecting {
        search::input_box::handle_search_mouse_drag(this, ev.position);
        cx.notify();
    } else if text_field::drag_to(ev.position.x) {
        cx.notify();
    }
}

fn finish_drag(this: &mut OrbisApp, cx: &mut Context<OrbisApp>) {
    if !this.shell.listeners.is_empty() {
        this.shell_window_event(None, "window_mouse_up", serde_json::json!({}), cx);
    }
    if this.shell.finish_divider() {
        cx.notify();
    }
    if this.carousel_drag.is_some() {
        this.finish_carousel_drag();
        cx.notify();
    }
    if this.mini_player.knob_drag.is_some() {
        this.release_mini_knob();
        cx.notify();
    }
    text_field::end_drag();
    if this.engine_ui.hs_drag.take().is_some() {
        this.persist();
        cx.notify();
    }
    if this.resizing_sidebar || this.wave_dragging || this.vol_ui.dragging || this.engine_ui.peq_dragging_band.is_some() || this.search_view.selecting {
        this.resizing_sidebar = false;
        this.wave_dragging = false;
        this.vol_ui.dragging = false;
        this.search_view.selecting = false;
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
        self.counters.bump(render_counters::ViewKey::Root);
        if window.focused(cx).is_none() {
            window.focus(&self.focus_handle);
        }
        self.refresh_mixes();
        let metrics = self.engine_ui.theme_metrics.clone();
        let p = self.render_palette();
        crate::cover_pattern::set_tint(&p);
        let zoom = p.m.zoom;
        let slots = self.session.slots;
        let vp = window.viewport_size();
        let (vw, vh) = (f32::from(vp.width), f32::from(vp.height));
        if vw / zoom >= SIDEBAR_COLLAPSE_W && self.compact_sidebar_open {
            self.compact_sidebar_open = false;
        }
        let frame = self.prepare_shell_frame(window, cx);
        self.sync_visualizer(window);
        self.layout = LayoutMetrics::compute_zoomed(vw, vh, zoom, frame.has_sidebar, self.sidebar_width, self.compact_sidebar_open);
        let blur_on = self.mini_player.active || (self.layout.sidebar_shown() && slots.sidebar_blur);
        if self.applied_blur != blur_on {
            self.applied_blur = blur_on;
            window.set_background_appearance(if blur_on { WindowBackgroundAppearance::Blurred } else { WindowBackgroundAppearance::Opaque });
        }
        let now = Instant::now();
        let vol_moving = self.vol_ui.step(if self.session.muted { 0 } else { self.session.volume });
        // Overlays, toasts, the mini player and karaoke draw in the root pass; spinners sit on the stage.
        let root_anim = self.output_picker.step().1
            | self.spectro_drawer.step().1
            | self.toasts.step(now)
            | self.step_mini_knob(now)
            | self.tick_mini_marquee(now)
            | self.step_karaoke_glide(now)
            | self.step_viz_bar(now);
        let regions = self.frame_regions(root_anim, vol_moving, self.ui_spinners_active());
        if !regions.is_empty() {
            let app = cx.entity();
            window.on_next_frame(move |_, cx| app.update(cx, |app, cx| app.notify_region(regions, cx)));
        }
        text_field::sync_field(self.active_text_buf().map(|b| &*b));
        let text_ime = self.active_text_buf().is_some().then(|| (self.focus_handle.clone(), cx.entity()));

        if self.artists_view.table.only_artist != self.artists_view.selected_artist {
            self.artists_view.table.only_artist = self.artists_view.selected_artist.clone();
            self.artists_view.table.reset_page_transient();
        }
        if self.album_table.only_album != self.selected_album {
            self.album_table.only_album = self.selected_album.clone();
            self.album_table.reset_page_transient();
        }
        if self.genre_table.focus_genre != self.selected_genre {
            self.genre_table.focus_genre = self.selected_genre.clone();
            self.genre_table.reset_page_transient();
        }
        let here = self.current_location();
        self.nav_history.record(here);
        if self.nav == state::ActiveNav::Search {
            self.search_view.sync_caches(&self.tracks, &self.track_index, self.tracks_rev);
        } else {
            self.search_view.local_index.release();
        }
        let active_modal = self.modal.clone();
        let live_meter = self.audio.meter_snapshot();
        let mini_active = self.mini_player.active;

        self.sync_key_bindings(cx);
        // `editing` lets caret/clipboard chords (⌘←, ⌘C…) reach the focused field instead of their shortcut.
        let editing = text_ime.is_some() || self.search_view.input_focused || self.shell.input.is_some();
        let root = div()
            .id("orbis-root")
            .key_context(if editing { "Orbis editing" } else { "Orbis" })
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::handle_key_down))
            .on_modifiers_changed(cx.listener(|this, ev: &gpui::ModifiersChangedEvent, _, cx| this.on_modifiers(ev.modifiers, cx)))
            .when_some(self.resize_cursor(), |el, c| el.cursor(c))
            // Window-level, not div listeners: those are hover-gated, and overlays `occlude()` the root.
            .child({
                let app = cx.entity();
                gpui::canvas(
                    |_, _, _| {},
                    move |_, _, window, _| {
                        let app = app.clone();
                        let down = app.clone();
                        window.on_mouse_event(move |ev: &MouseMoveEvent, phase, window, cx| {
                            if phase == gpui::DispatchPhase::Capture {
                                app.update(cx, |this, cx| root_mouse_move(this, ev, zoom, window, cx));
                            }
                        });
                        window.on_mouse_event(move |ev: &gpui::MouseDownEvent, phase, _, cx| {
                            down.update(cx, |this, cx| match (phase, ev.button) {
                                (gpui::DispatchPhase::Capture, _) => {
                                    this.shell.input = None;
                                    this.shell.focused_mod = None;
                                }
                                // Mouse back / forward side buttons walk page history, like a browser.
                                (gpui::DispatchPhase::Bubble, MouseButton::Navigate(NavigationDirection::Back)) => {
                                    this.go_back(cx);
                                    cx.notify();
                                }
                                (gpui::DispatchPhase::Bubble, MouseButton::Navigate(NavigationDirection::Forward)) => {
                                    this.go_forward(cx);
                                    cx.notify();
                                }
                                _ => {}
                            })
                        });
                    },
                )
                .absolute()
                .size_full()
            })
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, cx| finish_drag(this, cx)))
            .on_mouse_up_out(MouseButton::Left, cx.listener(|this, _, _, cx| finish_drag(this, cx)))
            .relative()
            .size_full()
            .font_family(metrics.ui_font)
            .text_color(p.ink)
            .flex()
            .flex_col()
            .overflow_hidden()
            // A plain text field is active: route the macOS input method (Vietnamese Telex/VNI…) to it.
            .when_some(text_ime, |el, (focus, entity)| {
                el.child(
                    gpui::canvas(
                        |_, _, _| {},
                        move |bounds, _, window, cx| {
                            window.handle_input(&focus, gpui::ElementInputHandler::new(bounds, entity), cx);
                        },
                    )
                    .absolute()
                    .size_0(),
                )
            });

        let root = {
            // Every frame starts here (the mini player returns before the shell), so placements are always this frame's.
            let mut views = self.region_views.borrow_mut();
            views.begin_frame();
            root.child(views.tick_view(cx))
        };
        if mini_active {
            return root.child(render_mini_player(self, p, now, cx));
        }

        let layout = self.layout;
        let drawer_sidebar = layout.sidebar_overlay().then(|| {
            div()
                .id("compact-sidebar-backdrop")
                .occlude()
                .absolute()
                .top_0()
                .left_0()
                .right_0()
                .bottom(p.px(layout.player_h))
                .bg(p.backdrop)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.compact_sidebar_open = false;
                        this.close_output_picker();
                        cx.notify();
                    }),
                )
                .child(
                    div()
                        .h_full()
                        .w(p.px(layout.sidebar_w))
                        .shadow_lg()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(render_sidebar(self, p, cx)),
                )
        });

        root.child(render_shell_window(self, p, &live_meter, cx))
            .when(self.karaoke_open, |el| el.child(karaoke_view::render_karaoke_overlay(self, p, cx)))
            .when(self.visualizer.open, |el| el.child(visualizer::render_visualizer_overlay(self, p)))
            .when_some((!self.karaoke_open).then(|| spectrogram_view::render_spectro_drawer(self, p, cx)).flatten(), |el, d| el.child(d))
            .when_some(drawer_sidebar, |el, d| el.child(d))
            .when(frame.has_titlebar, |el| el.child(render_titlebar(self, p, cx)))
            .when(layout.sidebar_shown(), |el| el.child(render_output_picker(self, p, cx)))
            .when(self.avatar_menu_open, |el| el.child(render_avatar_menu(self, p, cx)))
            .when(self.ai_ui.model_menu.open.is_some(), |el| el.child(settings::render_ai_model_menu(self, p, cx)))
            .when(frame.settings_modal, |el| el.child(render_settings_modal(self, p, cx)))
            .when_some(active_modal, |el, m| el.child(render_modal(self, &m, p, cx)))
            .when(self.notif_open, |el| el.child(toast::render_notif_panel(self, p, now, cx)))
            // The open panel already lists new toasts live; a toaster on top would cover it.
            .when(!self.toasts.is_empty() && !self.notif_open, |el| el.child(render_toaster(self, p, now, cx)))
    }
}
