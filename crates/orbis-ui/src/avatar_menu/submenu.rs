use crate::assets::icon_svg;
use crate::i18n::t;
use crate::settings::general::LAYOUT_SLOT_DEFS;
use crate::state::{AvatarSubmenu, OrbisApp};
use crate::theme::Palette;
use crate::theme_metrics::parse_hex_rgba;
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, MouseButton, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, prelude::*,
};
use orbis_deck::{SHIPPED_THEMES, ThemePack, shipped_bytes};

pub(super) fn render_submenu(
    app: &OrbisApp,
    sub: AvatarSubmenu,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let offset_y = match sub {
        AvatarSubmenu::Theme => 54.0,
        AvatarSubmenu::DeckPreset => 90.0,
        AvatarSubmenu::UiSurface => 126.0,
    };
    let card = match sub {
        AvatarSubmenu::Theme => render_theme_submenu(app, p, cx),
        AvatarSubmenu::DeckPreset => crate::deck_materializer::render_deck_submenu(app, p, cx),
        AvatarSubmenu::UiSurface => render_surface_submenu(app, p, cx),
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

fn render_theme_submenu(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> Vec<AnyElement> {
    let (cur, z) = (app.shell.workspace.theme.id.as_str(), p.m.zoom);
    SHIPPED_THEMES
        .into_iter()
        .enumerate()
        .map(|(idx, id)| {
            let active = cur == id;
            let pack = shipped_bytes(&format!("themes/{id}.json"))
                .and_then(|b| serde_json::from_slice::<ThemePack>(b).ok())
                .unwrap_or_default();
            let swatch =
                parse_hex_rgba(&pack.palette.resolve(pack.mode, false).accent).unwrap_or(p.accent);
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
                .child(
                    div()
                        .size(p.px(10.0))
                        .rounded(p.r(999.0))
                        .bg(swatch)
                        .flex_shrink_0(),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(p.px(0.0))
                        .text_size(p.text(13.0))
                        .text_color(p.ink)
                        .truncate()
                        .child(pack.name),
                )
                .when(active, |el| el.child(icon_svg("check", 14.0 * z, p.accent)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.run_ws_command("theme.switch", serde_json::json!({ "id": id }), cx);
                }))
                .into_any_element()
        })
        .collect()
}

fn render_surface_submenu(
    app: &OrbisApp,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> Vec<AnyElement> {
    let (loc, slots, z) = (app.session.locale, app.session.slots, p.m.zoom);
    let mut rows: Vec<AnyElement> = LAYOUT_SLOT_DEFS
        .into_iter()
        .map(|def| {
            let (on, toggle) = ((def.get)(slots), def.toggle);
            div()
                .id(SharedString::from(format!("sub-sl-{}", def.id_suffix)))
                .w_full()
                .px(p.px(10.0))
                .py(p.px(8.5))
                .rounded(p.r(8.0))
                .flex()
                .items_center()
                .gap(p.px(10.0))
                .cursor_pointer()
                .hover(|s| s.bg(p.active_glass))
                .child(
                    div()
                        .size(p.px(15.5))
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .when(on, |el| el.child(icon_svg("check", 14.5 * z, p.accent))),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(p.px(0.0))
                        .text_size(p.text(13.0))
                        .text_color(if on { p.ink } else { p.subtle })
                        .truncate()
                        .child(t(loc, def.label_key)),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    toggle(&mut this.session.slots);
                    this.sync_menubar();
                    this.persist();
                    cx.notify();
                }))
                .into_any_element()
        })
        .collect();

    rows.push(
        div()
            .h(p.px(1.0))
            .my(p.px(4.0))
            .bg(p.edge)
            .into_any_element(),
    );
    rows.push(
        div()
            .id("sub-sl-reset")
            .w_full()
            .px(p.px(10.0))
            .py(p.px(8.5))
            .rounded(p.r(8.0))
            .flex()
            .items_center()
            .gap(p.px(10.0))
            .cursor_pointer()
            .hover(|s| s.bg(p.active_glass))
            .child(icon_svg("repeat", 14.5 * z, p.muted))
            .child(
                div()
                    .flex_1()
                    .min_w(p.px(0.0))
                    .text_size(p.text(13.0))
                    .text_color(p.subtle)
                    .truncate()
                    .child(t(loc, "modal.slot_reset")),
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.reset_deck_safe();
                cx.notify();
            }))
            .into_any_element(),
    );
    rows
}
