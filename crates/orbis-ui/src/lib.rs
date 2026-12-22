pub mod about_modal;
pub mod actions;
pub mod ai_actions;
pub mod album_card;
pub mod album_detail;
pub mod album_logic;
pub mod albums;
pub mod alpha_bar;
pub mod amp;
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
pub mod display_mirror;
pub mod dock_icon;
pub mod favorites;
pub mod frame_loop;
pub mod genre_art;
pub mod genre_catalog;
pub mod genre_data;
pub mod genre_detail;
#[cfg(test)]
mod genre_oracle_tests;
pub mod genres;
pub mod graph_credits_panel;
pub mod hero;
pub mod history;
mod home_empty;
pub mod home_modules;
#[cfg(test)]
mod home_oracle_tests;
pub mod i18n;
pub mod karaoke_view;
pub mod keymap;
pub mod keymap_views;
mod layers;
pub mod lens_bookmarks;
pub mod lens_drawer;
pub mod library_logic;
#[cfg(test)]
mod library_ram_tests;
mod library_remove;
pub mod library_view;
pub mod listen_later;
pub mod made_for_you;
pub mod markdown;
pub mod media_remote;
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
pub mod search;
pub mod settings;
pub mod shelf;
mod shell_actions;
mod shell_canvas;
pub mod shell_host;
mod shell_input;
mod shell_library;
mod shell_logic;
pub mod shell_materializer;
mod shell_motion;
mod shell_overlays;
pub mod shell_state;
mod shell_style;
mod shell_tree;
pub(crate) mod shortcuts;
pub mod sidebar;
pub mod sidebar_logo;
pub mod skeleton;
pub mod sleep_timer;
pub mod smart_playlist;
pub mod spectrogram_view;
pub mod spotlight;
pub mod state;
pub mod subpage_stage;
pub mod tag_inspector;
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
mod vimage;
pub mod visualizer;
pub mod voice_actions;
pub mod volume_actions;
pub mod volume_morph;
pub mod vu_spectrum_canvas;
pub mod wave_canvas;
pub mod wizard;
pub mod workspace_sync;

pub use app_launch::{run_orbis_gui, run_orbis_gui_remote};
pub use remote_bridge::RemoteConnectSession;

use gpui::{
    App, Context, Focusable, InteractiveElement, IntoElement, MouseButton, MouseMoveEvent, MouseUpEvent, NavigationDirection, ParentElement, Render, Styled,
    Window, WindowBackgroundAppearance, div, prelude::*,
};
use orbis_deck::NativeSlot;
use region_views::{Dirty, Region};
use render_counters::{LayerKind, ViewKey};
use responsive::{LayoutMetrics, SIDEBAR_COLLAPSE_W};
use shell_host::render_shell_window;
use state::{OrbisApp, SIDEBAR_MAX_WIDTH, SIDEBAR_MIN_WIDTH};
use std::time::Instant;

/// The Home carousels: the hero and shelf widgets, and the Home page when it draws them itself.
const CAROUSELS: [Dirty; 3] = [Dirty::Local(ViewKey::Slot(NativeSlot::Hero)), Dirty::Local(ViewKey::Slot(NativeSlot::Shelf)), Dirty::Pages];

/// Root pointer tracking for drags and shell `window_mouse_move`.
fn root_mouse_move(this: &mut OrbisApp, ev: &MouseMoveEvent, zoom: f32, window: &mut Window, cx: &mut Context<'_, OrbisApp>) {
    if this.viz_pointer(f32::from(ev.position.y), f32::from(window.viewport_size().height)) {
        this.invalidate(Dirty::Layer(LayerKind::VizOverlay), cx);
    }
    if !this.shell.listeners.is_empty() {
        let pos = shell_materializer::pointer_json(ev.position, ev.modifiers, 0, zoom);
        this.shell_window_event(None, "window_mouse_move", pos);
    }
    this.drag_in_mod(ev);
    if this.shell.drag_divider_to(f32::from(ev.position.x), f32::from(ev.position.y)) {
        this.invalidate(Dirty::All, cx);
    } else if this.resizing_sidebar {
        let max_w = (this.layout.win_w * 0.34).clamp(SIDEBAR_MIN_WIDTH, SIDEBAR_MAX_WIDTH);
        this.sidebar_width = (f32::from(ev.position.x) / zoom).clamp(SIDEBAR_MIN_WIDTH, max_w);
        this.invalidate(Dirty::All, cx);
    } else if this.mini_player.grab.is_some() {
        this.boombox_drag(ev, cx);
    } else if this.mini_player.knob_drag.is_some() {
        this.drag_mini_knob(f32::from(ev.position.x), f32::from(ev.position.y));
        this.invalidate_each([Dirty::Volume, Dirty::Toast], cx);
    } else if this.vol_ui.dragging {
        this.drag_volume_at(ev.position.x);
        this.invalidate_each([Dirty::Volume, Dirty::Toast], cx);
    } else if this.carousel_drag.is_some() {
        // A child can swallow the mouse-up (e.g. a button's stop_propagation); drop the drag then.
        if ev.pressed_button == Some(MouseButton::Left) {
            this.drag_carousel_to(ev.position.x, zoom);
        } else {
            this.carousel_drag = None;
        }
        this.invalidate_each(CAROUSELS, cx);
    } else if this.wave_dragging {
        // Seeking ends a search preview, which the search page shows.
        let preview = this.search_view.preview.active_id().is_some();
        this.scrub_waveform_at(ev.position.x);
        this.invalidate_each([Dirty::ClockSecond, Dirty::BarColumn, Dirty::PlayedPercent], cx);
        if preview {
            this.invalidate(Dirty::Pages, cx);
        }
    } else if this.engine_ui.peq_dragging_band.is_some() {
        this.drag_peq_band_at(ev.position);
        this.invalidate(Dirty::Fidelity, cx);
    } else if this.engine_ui.hs_drag.is_some() {
        // A child can swallow the mouse-up; never let a HeadSpace slider follow a released mouse.
        if ev.pressed_button == Some(MouseButton::Left) {
            this.drag_headspace_at(ev.position);
        } else if this.engine_ui.hs_drag.take().is_some() {
            this.persist();
        }
        this.invalidate(Dirty::Fidelity, cx);
    } else if this.search_view.selecting {
        search::input_box::handle_search_mouse_drag(this, ev.position);
        this.invalidate(Dirty::Pages, cx);
    } else if text_field::drag_to(ev.position.x) {
        this.repaint_text_field(cx);
    }
}

fn finish_drag(this: &mut OrbisApp, ev: &MouseUpEvent, cx: &mut Context<'_, OrbisApp>) {
    if !this.shell.listeners.is_empty() {
        let pos = shell_materializer::pointer_json(ev.position, ev.modifiers, ev.click_count, this.shell.zoom);
        this.shell_window_event(None, "window_mouse_up", pos);
    }
    if let Some(cap) = this.shell.capture.take() {
        this.shell_dispatch(&cap.key, cap.handler, shell_materializer::drag_json(&cap, "end", ev.position, ev.modifiers, this.shell.zoom));
    }
    if this.shell.finish_divider() {
        this.invalidate(Dirty::All, cx);
    }
    if this.carousel_drag.is_some() {
        this.finish_carousel_drag();
        this.invalidate_each(CAROUSELS, cx);
    }
    if this.mini_player.grab.take().is_some() {
        this.amp_drag_end();
    }
    if this.mini_player.knob_drag.is_some() {
        this.release_mini_knob();
        this.invalidate(Dirty::Volume, cx);
    }
    text_field::end_drag();
    if this.engine_ui.hs_drag.take().is_some() {
        this.persist();
        this.invalidate(Dirty::Fidelity, cx);
    }
    let mut dirty = Region::NONE;
    if this.resizing_sidebar {
        this.resizing_sidebar = false;
        dirty = Region::ALL;
    }
    if this.wave_dragging {
        this.wave_dragging = false;
        dirty |= this.dirty_regions(Dirty::BarColumn);
    }
    if this.vol_ui.dragging {
        this.vol_ui.dragging = false;
        dirty |= this.dirty_regions(Dirty::Volume);
    }
    if this.search_view.selecting {
        this.search_view.selecting = false;
        dirty |= this.dirty_regions(Dirty::stage_page());
    }
    if this.engine_ui.peq_dragging_band.take().is_some() {
        this.persist();
        for d in Dirty::peq() {
            dirty |= this.dirty_regions(d);
        }
    }
    if !dirty.is_empty() {
        this.notify_region(dirty, cx);
    }
}

impl Focusable for OrbisApp {
    fn focus_handle(&self, _cx: &App) -> gpui::FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for OrbisApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        self.counters.bump(ViewKey::Root);
        if window.focused(cx).is_none() {
            window.focus(&self.focus_handle);
        }
        if !self.wizard.active {
            self.refresh_mixes(cx);
        }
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
        if !self.wizard.active {
            self.sync_visualizer(window);
        }
        self.layout = LayoutMetrics::compute_zoomed(vw, vh, zoom, frame.has_sidebar, self.sidebar_width, self.compact_sidebar_open);
        let blur_on = self.mini_player.active || (self.layout.sidebar_shown() && slots.sidebar_blur);
        let plain = if blur_on { WindowBackgroundAppearance::Blurred } else { WindowBackgroundAppearance::Opaque };
        let shaped = self.mini_player.is_shaped().then_some(WindowBackgroundAppearance::Transparent);
        let backdrop = self.amp.backdrop().or(shaped).unwrap_or(plain);
        if self.applied_backdrop != backdrop {
            self.applied_backdrop = backdrop;
            window.set_background_appearance(backdrop);
        }
        let regions = self.animate(Instant::now());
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
        let live_meter = self.audio.meter_snapshot();
        let mini_active = self.mini_player.is_native();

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
                                    this.shell.press_taken = false;
                                    let had_input = this.shell.input.take().is_some();
                                    // Mod blocks draw the focused input's caret in their own views.
                                    if this.shell.focused_mod.take().is_some() || had_input {
                                        this.notify_region(Region::MOD_ALL, cx);
                                    }
                                }
                                // Mouse back / forward side buttons walk page history, like a browser.
                                (gpui::DispatchPhase::Bubble, MouseButton::Navigate(NavigationDirection::Back)) => {
                                    this.go_back(cx);
                                    this.invalidate(Dirty::Nav, cx);
                                }
                                (gpui::DispatchPhase::Bubble, MouseButton::Navigate(NavigationDirection::Forward)) => {
                                    this.go_forward(cx);
                                    this.invalidate(Dirty::Nav, cx);
                                }
                                _ => {}
                            })
                        });
                    },
                )
                .absolute()
                .size_full()
            })
            .on_mouse_up(MouseButton::Left, cx.listener(|this, ev, _, cx| finish_drag(this, ev, cx)))
            .on_mouse_up_out(MouseButton::Left, cx.listener(|this, ev, _, cx| finish_drag(this, ev, cx)))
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
        if self.mini_player.page {
            // The player keeps its size and place; Settings and what opens from it stay in the panel under it.
            let (w, h) = self.mini_player.look.window_size();
            let player =
                if mini_active { self.layer_element(LayerKind::MiniPlayer, p, cx) } else { render_shell_window(self, p, &live_meter, cx).into_any_element() };
            let panel = div().relative().mt(p.px(mini_player::page::GAP)).w(p.px(mini_player::page::W)).h(p.px(mini_player::page::H)).flex_shrink_0();
            let layers = self
                .open_layers(false, true)
                .into_iter()
                .filter(|(l, open)| *open && matches!(l, LayerKind::SettingsModal | LayerKind::Menus | LayerKind::Modal | LayerKind::Toast));
            return root
                .child(div().relative().w(gpui::px(w)).h(gpui::px(h)).flex_shrink_0().flex().flex_col().child(player))
                .child(panel.children(layers.map(|(l, _)| self.layer_element(l, p, cx))));
        }
        if mini_active {
            return root.child(self.layer_element(LayerKind::MiniPlayer, p, cx));
        }
        if self.wizard.active {
            return root.child(crate::wizard::render_wizard(self, p, cx)).child(self.layer_element(LayerKind::Toast, p, cx));
        }
        // Each overlay is its own cached view: this pass only places them.
        let layers = self.open_layers(frame.has_titlebar, frame.settings_modal).into_iter().filter_map(|(l, open)| open.then_some(l));
        root.child(render_shell_window(self, p, &live_meter, cx)).children(layers.map(|l| self.layer_element(l, p, cx)))
    }
}
