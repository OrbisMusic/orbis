//! The overlay layers above the window body, each drawn by its own cached view (`ViewKey::Layer`).

use crate::avatar_menu::render_avatar_menu;
use crate::mini_player::render_mini_player;
use crate::modals::render_modal;
use crate::output_picker::render_output_picker;
use crate::render_counters::LayerKind;
use crate::shell_overlays::render_settings_modal;
use crate::sidebar::render_sidebar;
use crate::spectrogram_view::render_spectro_drawer;
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::toast::{render_notif_panel, render_toaster};
use crate::topbar::render_titlebar;
use crate::{karaoke_view, settings, visualizer};
use gpui::{AnyElement, Context, InteractiveElement, IntoElement, MouseButton, ParentElement, Styled, div};
use std::time::Instant;

impl OrbisApp {
    /// The layers the root pass places this frame, in paint order (later ones on top), with whether each is open.
    pub(crate) fn open_layers(&self, has_titlebar: bool, settings_modal: bool) -> [(LayerKind, bool); 9] {
        use LayerKind as L;
        let layout = self.layout;
        let spectro = !self.karaoke_open && (self.spectro_drawer.open || self.spectro_drawer.progress > 0.0);
        let tag_drawer = !self.karaoke_open && (self.engine_ui.tag_inspector.open || self.engine_ui.tag_inspector.progress > 0.0);
        [
            (L::Karaoke, self.karaoke_open),
            (L::VizOverlay, self.visualizer.open),
            (L::Titlebar, has_titlebar),
            (L::Drawers, spectro || tag_drawer || layout.sidebar_overlay()),
            (L::Menus, layout.sidebar_shown() || self.avatar_menu_open || self.ai_ui.model_menu.open.is_some()),
            (L::SettingsModal, settings_modal),
            (L::Modal, self.modal.is_some()),
            (L::NotifPanel, self.notif_open),
            // The open panel already lists new toasts live; a toaster on top would cover it.
            (L::Toast, !self.toasts.is_empty() && !self.notif_open),
        ]
    }
}

/// What layer `l` draws, positioned over the whole window as when the root pass drew it inline.
pub(crate) fn render_layer(app: &OrbisApp, l: LayerKind, p: Palette, cx: &mut Context<'_, OrbisApp>) -> Vec<AnyElement> {
    let now = Instant::now();
    let mut out = Vec::new();
    match l {
        LayerKind::Karaoke => out.push(karaoke_view::render_karaoke_overlay(app, p, cx)),
        LayerKind::VizOverlay => out.push(visualizer::render_visualizer_overlay(app, p)),
        LayerKind::Drawers => {
            if !app.karaoke_open {
                out.extend(render_spectro_drawer(app, p, cx));
                out.extend(crate::tag_inspector::render_tag_inspector_drawer(app, p, cx));
            }
            if app.layout.sidebar_overlay() {
                out.push(sidebar_drawer(app, p, cx));
            }
        }
        LayerKind::Titlebar => out.push(render_titlebar(app, p, cx)),
        LayerKind::Menus => {
            if app.layout.sidebar_shown() {
                out.push(render_output_picker(app, p, cx));
            }
            if app.avatar_menu_open {
                out.push(render_avatar_menu(app, p, cx));
            }
            if app.ai_ui.model_menu.open.is_some() {
                out.push(settings::render_ai_model_menu(app, p, cx));
            }
        }
        LayerKind::SettingsModal => out.push(render_settings_modal(app, p, cx)),
        LayerKind::Modal => out.extend(app.modal.as_ref().map(|m| render_modal(app, m, p, cx))),
        LayerKind::NotifPanel => out.push(render_notif_panel(app, p, now, cx)),
        LayerKind::Toast => out.push(render_toaster(app, p, now, cx)),
        LayerKind::MiniPlayer => out.push(render_mini_player(app, p, now, cx)),
    }
    out
}

/// The sidebar as a drawer over a compact window, with a backdrop that closes it.
fn sidebar_drawer(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let layout = app.layout;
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
                this.invalidate_each([crate::region_views::Dirty::Layer(LayerKind::Drawers), crate::region_views::Dirty::Layer(LayerKind::Menus)], cx);
            }),
        )
        .child(
            div()
                .h_full()
                .w(p.px(layout.sidebar_w))
                .shadow_lg()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(render_sidebar(app, p, cx)),
        )
        .into_any_element()
}
