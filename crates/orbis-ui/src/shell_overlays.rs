//! Auto-dock zones, floating/peek layout nodes, and the Settings modal fallback.

use crate::assets::icon_svg;
use crate::settings::render_settings_page;
use crate::shell_host::{HostCtx, render_content};
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::tooltip::IconTip;
use gpui::{
    AnyElement, Context, Div, InteractiveElement, IntoElement, MouseButton, ParentElement,
    SharedString, StatefulInteractiveElement, Styled, div,
};
use orbis_deck::{BlockContent, FloatingAlign, FloatingEdge, ModPlace};
use serde_json::json;

/// Wraps `main` in deterministic dock zones: top -> [left | main | right] -> bottom.
pub(crate) fn render_docks(h: &HostCtx, main: Div, cx: &mut Context<OrbisApp>) -> Div {
    let ws = &h.app.shell.workspace;
    let mut zone = |place: ModPlace| -> Vec<AnyElement> {
        // Takeover themes suppress unrelated auto-docked mods (compose already drops them).
        ws.auto_docked
            .iter()
            .filter(|(pl, _)| *pl == place && !ws.theme.takeover)
            .filter_map(|(_, name)| dock_el(h, name, cx))
            .collect()
    };
    let (top, left, right, bottom) = (
        zone(ModPlace::Top),
        zone(ModPlace::Left),
        zone(ModPlace::Right),
        zone(ModPlace::Bottom),
    );
    let floating = zone(ModPlace::Floating);
    let p = h.p;
    div()
        .relative()
        .flex_1()
        .min_h(p.px(0.0))
        .w_full()
        .flex()
        .flex_col()
        .children(top)
        .child(
            div()
                .flex_1()
                .min_h(p.px(0.0))
                .w_full()
                .flex()
                .flex_row()
                .children(left)
                .child(main)
                .children(right),
        )
        .children(bottom)
        .children(floating.into_iter().map(|el| {
            div()
                .absolute()
                .bottom(p.px(96.0))
                .right(p.px(24.0))
                .child(el)
        }))
}

fn dock_el(h: &HostCtx, name: &str, cx: &mut Context<OrbisApp>) -> Option<AnyElement> {
    let content = BlockContent::Mod {
        mod_name: name.to_string(),
        props: json!({}),
    };
    let el = render_content(h, &content, &format!("dock:{name}"), cx)?;
    Some(div().flex_shrink_0().child(el).into_any_element())
}

/// Floating layout nodes anchored to an edge; `peek` collapses them to a hover-to-open drawer.
pub(crate) fn render_floating(h: &HostCtx, cx: &mut Context<OrbisApp>) -> Vec<AnyElement> {
    let p = h.p;
    let mut out = Vec::new();
    for f in h
        .app
        .shell
        .workspace
        .layout
        .floating
        .iter()
        .filter(|f| !f.hidden)
    {
        let Some(body) = render_content(h, &f.content, &format!("float:{}", f.id), cx) else {
            continue;
        };
        let horizontal = matches!(f.edge, FloatingEdge::Top | FloatingEdge::Bottom);
        let mut el = div()
            .id(SharedString::from(format!("float-{}", f.id)))
            .absolute()
            .flex()
            .overflow_hidden()
            .child(body);
        el = match f.edge {
            FloatingEdge::Top => el.top_0(),
            FloatingEdge::Bottom => el.bottom_0(),
            FloatingEdge::Left => el.left_0(),
            FloatingEdge::Right => el.right_0(),
        };
        el = match (f.align, horizontal) {
            (FloatingAlign::Start, true) => el.left_0(),
            (FloatingAlign::End, true) => el.right_0(),
            (FloatingAlign::Center, true) => el.left_0().right_0().justify_center(),
            (FloatingAlign::Start, false) => el.top_0(),
            (FloatingAlign::End, false) => el.bottom_0(),
            (FloatingAlign::Center, false) => el.top_0().bottom_0().items_center(),
        };
        if let Some(peek) = f.peek {
            let open = p.px(4000.0);
            el = if horizontal {
                el.max_h(p.px(peek)).hover(move |s| s.max_h(open))
            } else {
                el.max_w(p.px(peek)).hover(move |s| s.max_w(open))
            };
        }
        out.push(el.into_any_element());
    }
    out
}

/// Mods opened with `mod.open` / `openOverlay`, stacked as centered cards.
pub(crate) fn render_mod_overlays(h: &HostCtx, cx: &mut Context<OrbisApp>) -> Vec<AnyElement> {
    let overlays = &h.app.shell.overlays;
    let mut out = Vec::new();
    for (id, name, props) in overlays {
        let content = BlockContent::Mod {
            mod_name: name.clone(),
            props: props.clone(),
        };
        if let Some(body) = render_content(h, &content, &format!("overlay:{id}"), cx) {
            let card = div()
                .occlude()
                .max_w(gpui::relative(0.9))
                .max_h(gpui::relative(0.9))
                .child(body);
            let layer = div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center();
            out.push(layer.child(card).into_any_element());
        }
    }
    out
}

/// Settings in a native modal for layouts that mount neither `stage` nor `settings`.
pub fn render_settings_modal(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    div()
        .id("settings-modal-backdrop").occlude()
        .absolute()
        .inset_0()
        .bg(p.backdrop)
        .flex()
        .items_center()
        .justify_center()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| {
                this.go_home();
                cx.notify();
            }),
        )
        .child(
            div()
                .id("settings-modal")
                .relative()
                .w(p.px(920.0))
                .max_w(gpui::relative(0.92))
                .h(gpui::relative(0.86))
                .rounded(p.r(14.0))
                .bg(p.canvas)
                .border(p.bw())
                .border_color(p.edge)
                .shadow_lg()
                .px(p.px(28.0))
                .overflow_hidden()
                .flex()
                .flex_col()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(render_settings_page(app, p, cx))
                .child(
                    div()
                        .id("settings-modal-close")
                        .icon_tip(crate::i18n::t(app.session.locale, "tip.close"), p)
                        .absolute()
                        .top(p.px(12.0))
                        .right(p.px(12.0))
                        .cursor_pointer()
                        .child(icon_svg("x", 16.0 * p.m.zoom, p.muted))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.go_home();
                            cx.notify();
                        })),
                ),
        )
        .into_any_element()
}
