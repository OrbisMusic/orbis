use crate::assets::icon_svg;
use crate::region_views::Dirty;
use crate::state::{AvatarSubmenu, OrbisApp};
use crate::theme::Palette;
use crate::theme_metrics::parse_hex_rgba;
use gpui::{AnyElement, Context, InteractiveElement, IntoElement, MouseButton, ParentElement, StatefulInteractiveElement, Styled, div, prelude::*};
use orbis_deck::{SHIPPED_THEMES, ThemePack, shipped_bytes};
use orbis_types::DeckThemeId;

pub(super) fn render_submenu(app: &OrbisApp, sub: AvatarSubmenu, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let (offset_y, card) = match sub {
        AvatarSubmenu::Theme => (54.0, render_theme_submenu(app, p, cx)),
        AvatarSubmenu::Layout => (90.0, render_layout_submenu(app, p, cx)),
    };
    div()
        .id("avatar-submenu-zone")
        .pt(p.px(offset_y))
        .pr(p.px(8.0))
        .child(
            div()
                .id("avatar-submenu-card")
                .w(p.px(276.0))
                .p(p.px(8.0))
                .rounded(p.r(14.0))
                .bg(p.modal)
                .border(p.bw())
                .border_color(p.edge)
                .shadow_lg()
                .flex()
                .flex_col()
                .gap(p.px(2.0))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .children(card),
        )
        .into_any_element()
}

fn render_theme_submenu(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> Vec<AnyElement> {
    let mode = app.session.color_mode;
    DeckThemeId::ALL
        .into_iter()
        .enumerate()
        .map(|(idx, th)| {
            let active = app.session.theme == th;
            div()
                .id(("sub-th", idx))
                .w_full()
                .px(p.px(10.0))
                .py(p.px(8.5))
                .rounded(p.r(8.0))
                .flex()
                .items_center()
                .gap(p.px(10.0))
                .cursor_pointer()
                .when(active, |el| el.bg(p.active_glass))
                .hover(|s| s.bg(p.active_glass))
                .child(div().size(p.px(10.0)).rounded(p.r(999.0)).bg(Palette::from_theme(th, mode).accent).flex_shrink_0())
                .child(div().flex_1().min_w(p.px(0.0)).text_size(p.text(13.0)).text_color(p.ink).truncate().child(th.name()))
                .when(active, |el| el.child(icon_svg("check", 14.0 * p.m.zoom, p.accent)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.session.theme = th;
                    this.persist();
                    this.invalidate(Dirty::All, cx);
                }))
                .into_any_element()
        })
        .collect()
}

/// Theme packs (Default, Classic Amp, user packs from the config home are in View ▸ Layout).
fn render_layout_submenu(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> Vec<AnyElement> {
    let cur = app.shell.workspace.theme.id.as_str();
    SHIPPED_THEMES
        .into_iter()
        .enumerate()
        .map(|(idx, id)| {
            let active = cur == id;
            let pack = shipped_bytes(&format!("themes/{id}.json")).and_then(|b| serde_json::from_slice::<ThemePack>(b).ok()).unwrap_or_default();
            let swatch = parse_hex_rgba(&pack.palette.resolve(pack.mode, false).accent).unwrap_or(p.accent);
            div()
                .id(("sub-layout", idx))
                .w_full()
                .px(p.px(10.0))
                .py(p.px(8.5))
                .rounded(p.r(8.0))
                .flex()
                .items_center()
                .gap(p.px(10.0))
                .cursor_pointer()
                .when(active, |el| el.bg(p.active_glass))
                .hover(|s| s.bg(p.active_glass))
                .child(div().size(p.px(10.0)).rounded(p.r(999.0)).bg(swatch).flex_shrink_0())
                .child(div().flex_1().min_w(p.px(0.0)).text_size(p.text(13.0)).text_color(p.ink).truncate().child(pack.name))
                .when(active, |el| el.child(icon_svg("check", 14.0 * p.m.zoom, p.accent)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.run_ws_command("theme.switch", serde_json::json!({ "id": id }), cx);
                }))
                .into_any_element()
        })
        .collect()
}
