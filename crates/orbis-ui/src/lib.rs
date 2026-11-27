pub mod actions;
pub mod assets;
pub mod avatar_menu;
pub mod cover;
pub mod genres;
pub mod hero;
pub mod i18n;
pub mod library_logic;
pub mod modals;
pub mod output_picker;
pub mod play_morph;
pub mod player_bar;
pub mod settings;
pub mod shelf;
pub mod sidebar;
pub mod state;
pub mod theme;
pub mod topbar;
pub mod track_list;
pub mod wave_canvas;

use assets::OrbisAssets;
use gpui::{
    App, Application, Bounds, Context, CursorStyle, Focusable, InteractiveElement, IntoElement,
    KeyDownEvent, MouseButton, MouseMoveEvent, ParentElement, Render, StatefulInteractiveElement,
    Styled, TitlebarOptions, Window, WindowBackgroundAppearance, WindowBounds, WindowOptions,
    actions, div, point, prelude::*, px, size,
};
use genres::render_genres_page;
use hero::render_hero;
use library_logic::{DEFAULT_NEW_PLAYLIST_NAME, track_matches_query};
use modals::render_modal;
use orbis_types::DspConfig;
use output_picker::render_output_picker;
use player_bar::render_player_bar;
use settings::render_settings_page;
use shelf::render_shelf;
use sidebar::render_sidebar;
use avatar_menu::render_avatar_menu;
use state::{ActiveNav, ModalKind, OrbisApp, SIDEBAR_MAX_WIDTH, SIDEBAR_MIN_WIDTH};
use theme::Palette;
use topbar::{render_titlebar, render_topbar};
use track_list::render_up_next;

actions!(orbis, [Quit]);

impl Focusable for OrbisApp {
    fn focus_handle(&self, _cx: &App) -> gpui::FocusHandle {
        self.focus_handle.clone()
    }
}

impl OrbisApp {
    fn handle_key_down(&mut self, ev: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let key = ev.keystroke.key.as_str();
        let mods = &ev.keystroke.modifiers;

        if mods.platform && key.eq_ignore_ascii_case("k") {
            self.close_avatar_menu();
            self.close_output_picker();
            self.input_text.clear();
            self.modal = Some(ModalKind::Search);
            cx.notify();
            return;
        }
        if mods.platform && key == "," {
            if self.nav == ActiveNav::Settings { self.go_home(); } else { self.open_settings(); }
            cx.notify();
            return;
        }
        if mods.platform && mods.shift && key.eq_ignore_ascii_case("r") {
            self.reset_deck_safe();
            cx.notify();
            return;
        }
        if key == "escape" && (self.modal.is_some() || self.avatar_menu_open || self.output_picker.open || matches!(self.nav, ActiveNav::Settings | ActiveNav::Genres)) {
            if self.modal.is_some() || self.avatar_menu_open || self.output_picker.open {
                self.close_modal();
                self.close_avatar_menu();
                self.close_output_picker();
            } else if self.nav == ActiveNav::Genres && self.selected_genre.is_some() {
                self.selected_genre = None;
            } else {
                self.go_home();
            }
            cx.notify();
            return;
        }
        if let Some(modal) = self.modal.clone() && matches!(modal, ModalKind::Search | ModalKind::NewPlaylist(_)) {
            if key == "backspace" { self.input_text.pop(); cx.notify(); }
            else if key == "enter" { self.submit_modal_input(modal, cx); cx.notify(); }
            else if !mods.platform && !mods.control && !mods.alt {
                if key == "space" { self.input_text.push(' '); cx.notify(); }
                else if let Some(ch) = ev.keystroke.key_char.as_deref() && !ch.is_empty() { self.input_text.push_str(ch); cx.notify(); }
                else if key.len() == 1 { self.input_text.push_str(key); cx.notify(); }
            }
            return;
        }

        if mods.platform || mods.control || mods.alt {
            return;
        }
        match key {
            "space" => { self.toggle_play(); cx.notify(); }
            "right" => { self.seek_to(self.session.elapsed + 5.0); cx.notify(); }
            "left" => { self.seek_to(self.session.elapsed - 5.0); cx.notify(); }
            "m" | "M" => { self.toggle_mute(); cx.notify(); }
            _ => {}
        }
    }

    fn submit_modal_input(&mut self, modal: ModalKind, cx: &mut Context<Self>) {
        match modal {
            ModalKind::NewPlaylist(tid) => {
                let name = if self.input_text.trim().is_empty() {
                    DEFAULT_NEW_PLAYLIST_NAME.into()
                } else {
                    self.input_text.clone()
                };
                self.create_playlist(&name, tid);
            }
            ModalKind::Search => {
                let cmd = self.input_text.trim().to_lowercase();
                if cmd.is_empty() {
                    return;
                }
                match cmd.as_str() {
                    "/peq warm" => { self.apply_dsp(DspConfig::warm_late_night()); self.close_modal(); }
                    "/peq bypass" => { self.apply_dsp(DspConfig::default()); self.close_modal(); }
                    "/theme" => {
                        self.session.theme = self.session.theme.next();
                        self.persist();
                        self.notify_toast(self.session.theme.name());
                        self.close_modal();
                    }
                    "/mode" => { self.toggle_color_mode(); self.close_modal(); }
                    "/lang" => {
                        self.session.locale = self.session.locale.next();
                        self.persist();
                        self.notify_toast(i18n::locale_name(self.session.locale));
                        self.close_modal();
                    }
                    "/vu" => { self.session.slots.show_vu_strip = !self.session.slots.show_vu_strip; self.persist(); self.close_modal(); }
                    "/import" => { self.import_default_music_folder(cx); self.close_modal(); }
                    "/genres" => { self.open_genres(); }
                    "/settings" => { self.open_settings(); }
                    s if s.starts_with('/') => self.notify_toast(format!("Unknown command: {s}")),
                    _ => {
                        if let Some(first) = self.tracks.iter().find(|t| track_matches_query(t, &cmd)).map(|t| t.id.clone()) {
                            self.close_modal();
                            self.start_track_from_shelf(&first);
                        }
                    }
                }
            }
            _ => {}
        }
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
            window.set_background_appearance(if blur_on { WindowBackgroundAppearance::Blurred } else { WindowBackgroundAppearance::Opaque });
        }
        if self.output_picker.step().1 {
            window.request_animation_frame();
        }
        let loc = self.session.locale;
        let active_modal = self.modal.clone();
        let toast_msg = self.toast.as_ref().map(|(m, _)| m.clone());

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
                            .when(!matches!(self.nav, ActiveNav::Settings | ActiveNav::Genres), |el| {
                                el.child(render_topbar(p, loc))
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
            .when_some(toast_msg, |el, msg| {
                el.child(
                    div()
                        .absolute().bottom(px(106.0)).left_0().right_0()
                        .flex().justify_center()
                        .child(
                            div()
                                .px(px(18.0)).py(px(9.0)).rounded(px(999.0))
                                .bg(p.toast_bg).border_1().border_color(p.toast_border)
                                .text_size(px(13.2)).text_color(p.ink).child(msg),
                        ),
                )
            })
    }
}

pub fn run_orbis_gui() {
    Application::new().with_assets(OrbisAssets).run(|cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(1360.0), px(860.0)), cx);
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
            |_, cx| cx.new(OrbisApp::new),
        );
        cx.on_window_closed(|cx| cx.quit()).detach();
        cx.on_action(|_: &Quit, cx| cx.quit());
        cx.bind_keys([gpui::KeyBinding::new("cmd-q", Quit, None)]);
        cx.activate(true);
    });
}
