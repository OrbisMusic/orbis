use crate::assets::icon_svg;
use crate::i18n::t;
use crate::region_views::Dirty;
use crate::render_counters::LayerKind;
use crate::state::{ActiveNav, ModalKind, OrbisApp};
use crate::theme::Palette;
use crate::tooltip::IconTip;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement, Rgba, StatefulInteractiveElement, Styled, div, prelude::*,
};
use orbis_mcp::updater::UpdateStatus;
use orbis_types::LocaleId;

const NAV_BTN: f32 = 28.0;
const NAV_ICON: f32 = 15.0;
/// Gap from the back button's edge to its chevron: the icon is centred, and the stroke starts ~8/24 into its viewBox.
pub(super) const NAV_GLYPH_INSET: f32 = (NAV_BTN - NAV_ICON) / 2.0 + NAV_ICON * 8.0 / 24.0;

/// History arrows + "up to parent" chip, top-left of the content area (Roon / browser style).
pub(super) fn render_nav_cluster(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let arrow = |id: &'static str, icon: &'static str, enabled: bool, back: bool, cx: &mut Context<'_, OrbisApp>| {
        div()
            .id(id)
            .icon_tip(t(loc, if back { "menu.bar.back" } else { "menu.bar.forward" }), p)
            .size(p.px(NAV_BTN))
            .rounded(p.r(999.0))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .child(icon_svg(icon, NAV_ICON * p.m.zoom, if enabled { p.ink } else { Rgba { a: 0.28, ..p.muted } }))
            .when(enabled, |el| {
                el.cursor_pointer().hover(|s| s.bg(p.active_glass)).active(|s| s.opacity(0.7)).on_click(cx.listener(move |this, _, _, cx| {
                    if back {
                        this.go_back(cx)
                    } else {
                        this.go_forward(cx)
                    }
                    this.invalidate(Dirty::Nav, cx);
                }))
            })
    };
    let parent = app.parent_label();
    div()
        .flex_shrink_0()
        .flex()
        .items_center()
        .gap(p.px(2.0))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(arrow("topbar-nav-back", "chevron-left", app.nav_history.can_back(), true, cx))
        .child(arrow("topbar-nav-fwd", "chevron-right", app.nav_history.can_forward(), false, cx))
        .when_some(parent, |el, label| {
            el.child(div().mx(p.px(6.0)).w(p.bw()).h(p.px(16.0)).bg(p.edge)).child(
                div()
                    .id("topbar-nav-parent")
                    .h(p.px(28.0))
                    .pl(p.px(8.0))
                    .pr(p.px(11.0))
                    .rounded(p.r(999.0))
                    .border(p.bw())
                    .border_color(p.edge)
                    .bg(Rgba { a: 0.6, ..p.card })
                    .flex()
                    .items_center()
                    .gap(p.px(6.0))
                    .cursor_pointer()
                    .hover(|s| s.bg(p.active_glass).border_color(p.accent))
                    .active(|s| s.opacity(0.8))
                    .child(icon_svg("corner-left-up", 13.5 * p.m.zoom, p.accent))
                    .child(div().max_w(p.px(180.0)).truncate().text_size(p.text(12.2)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(label))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.go_parent();
                        this.invalidate(Dirty::Nav, cx);
                    })),
            )
        })
        .into_any_element()
}

/// Karaoke and the visualizer cover the page, so the page bookmark makes way for closing them.
pub(super) fn render_karaoke_close_btn(p: Palette, loc: LocaleId, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    div()
        .id("karaoke-close")
        .icon_tip(t(loc, "tip.close"), p)
        .size(p.px(28.0))
        .rounded(p.r(999.0))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(|s| s.bg(p.active_glass))
        .active(|s| s.opacity(0.7))
        .child(icon_svg("x", 14.5 * p.m.zoom, p.subtle))
        .on_click(cx.listener(|this, _, _, cx| {
            this.karaoke_open = false;
            this.visualizer.open = false;
            // The page under karaoke, the titlebar and player buttons, and the spectrogram drawer karaoke hid.
            this.invalidate_each([Dirty::Nav, Dirty::Layer(LayerKind::Drawers)], cx);
        }))
        .into_any_element()
}

/// Opens the Facet Lens / Orbit Radio modal from the titlebar.
pub(super) fn render_lens_btn(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let open = matches!(app.modal, Some(ModalKind::FacetLens));
    div()
        .id("topbar-lens")
        .icon_tip(t(app.session.locale, "queue.open_lens"), p)
        .size(p.px(28.0))
        .rounded(p.r(999.0))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .when(open, |el| el.bg(p.active_glass))
        .hover(|s| s.bg(p.active_glass))
        .active(|s| s.opacity(0.7))
        .child(icon_svg("compass", 14.5 * p.m.zoom, if open { p.accent } else { p.subtle }))
        .on_click(cx.listener(|this, _, _, cx| {
            this.refresh_lens();
            this.modal = Some(ModalKind::FacetLens);
            this.invalidate_each([Dirty::Layer(LayerKind::Titlebar), Dirty::Layer(LayerKind::Modal)], cx);
        }))
        .into_any_element()
}

/// Bookmark toggle for the current page; filled when the page is already saved.
pub(super) fn render_bookmark_btn(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let here = app.current_location();
    let enabled = here.nav != ActiveNav::Bookmarks;
    let saved = enabled && app.is_bookmarked(&here.route());
    div()
        .id("topbar-bookmark")
        .icon_tip(t(app.session.locale, "menu.bar.bookmark_page"), p)
        .size(p.px(28.0))
        .rounded(p.r(999.0))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .when(saved, |el| el.bg(p.active_glass))
        .child(icon_svg(
            if saved { "bookmark-fill" } else { "bookmark" },
            14.5 * p.m.zoom,
            if !enabled {
                Rgba { a: 0.28, ..p.muted }
            } else if saved {
                p.accent
            } else {
                p.subtle
            },
        ))
        .when(enabled, |el| {
            el.cursor_pointer().hover(|s| s.bg(p.active_glass)).active(|s| s.opacity(0.7)).on_click(cx.listener(|this, _, _, cx| {
                this.toggle_bookmark_current();
                this.invalidate_each([Dirty::Layer(LayerKind::Titlebar), Dirty::Toast], cx);
            }))
        })
        .into_any_element()
}

pub(super) fn render_update_badge(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> Option<AnyElement> {
    let loc = app.session.locale;
    let label = match &app.engine_ui.update_status {
        UpdateStatus::Available(info) => format!("v{}", info.version),
        UpdateStatus::Downloading(_) => t(loc, "update.updating_short").to_string(),
        _ => return None,
    };
    let busy = matches!(app.engine_ui.update_status, UpdateStatus::Downloading(_));
    Some(
        div()
            .id("topbar-update-btn")
            .h(p.px(26.0))
            .px(p.px(10.0))
            .rounded(p.r(999.0))
            .bg(p.badge_bg)
            .border(p.bw())
            .border_color(p.badge_border)
            .flex()
            .items_center()
            .gap(p.px(5.0))
            .cursor_pointer()
            .hover(|s| s.bg(p.active_glass).border_color(p.accent))
            .child(icon_svg("download", 12.5 * p.m.zoom, p.accent))
            .child(div().text_size(p.text(11.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child(label))
            .on_click(cx.listener(move |this, _, _, cx| {
                if !busy {
                    this.install_available_update(cx);
                    this.invalidate_each(
                        [crate::region_views::Dirty::Toast, crate::region_views::Dirty::Layer(crate::render_counters::LayerKind::Titlebar)],
                        cx,
                    );
                }
            }))
            .into_any_element(),
    )
}
