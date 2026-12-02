use crate::assets::icon_svg;
use crate::i18n::t;
use crate::state::{ActiveNav, OrbisApp};
use crate::theme::Palette;
use crate::tooltip::IconTip;
use crate::volume_morph::render_volume_morph;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MouseButton, MouseDownEvent, ParentElement, Rgba, StatefulInteractiveElement, Styled,
    WindowControlArea, div, linear_color_stop, linear_gradient, prelude::*, rgba,
};
use orbis_mcp::updater::UpdateStatus;
use orbis_types::LocaleId;

pub fn render_titlebar(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let eff_vol = if app.session.muted { 0 } else { app.session.volume };
    let loc = app.session.locale;
    let is_light = app.session.color_mode.is_light();
    let menu_open = app.avatar_menu_open;
    let layout = app.layout;
    let show_sidebar = layout.sidebar_pinned();
    let compact_toggle = layout.is_compact_window();
    let drawer_open = layout.sidebar_overlay();
    div()
        .id("orbis-titlebar")
        .absolute()
        .top_0()
        .left(p.px(76.0))
        .right_0()
        .h(p.px(42.0))
        .flex()
        .items_center()
        .window_control_area(WindowControlArea::Drag)
        .bg(rgba(0x00000000))
        .on_mouse_down(MouseButton::Left, |ev: &MouseDownEvent, window, cx| {
            if ev.click_count >= 2 {
                window.zoom_window();
                cx.stop_propagation();
            }
        })
        // Top-left cluster (above sidebar, next to traffic lights): Drawer + Mode + Language + Mini
        .child(
            div()
                .h_full()
                .pl(p.px(6.0))
                .flex_shrink_0()
                .flex()
                .items_center()
                .when(show_sidebar, |el| el.w(p.px((layout.sidebar_w - 76.0).max(0.0))))
                .when(!show_sidebar, |el| el.pr(p.px(12.0)))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(p.px(6.0))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .when(compact_toggle, |el| {
                            el.child(
                                div()
                                    .id("topbar-drawer-toggle")
                                    .icon_tip(t(loc, "tip.sidebar"), p)
                                    .size(p.px(28.0))
                                    .rounded(p.r(999.0))
                                    .when(drawer_open, |s| s.bg(p.active_glass))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .hover(|s| s.bg(p.active_glass))
                                    .child(icon_svg("panel-left", 14.0 * p.m.zoom, if drawer_open { p.accent } else { p.subtle }))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.compact_sidebar_open = !this.compact_sidebar_open;
                                        if !this.compact_sidebar_open {
                                            this.close_output_picker();
                                        }
                                        cx.notify();
                                    })),
                            )
                        })
                        .child(
                            div()
                                .id("topbar-mode")
                                .icon_tip(t(loc, if is_light { "modal.mode_dark" } else { "modal.mode_light" }), p)
                                .size(p.px(28.0))
                                .rounded(p.r(999.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(|s| s.bg(p.active_glass))
                                .child(icon_svg(if is_light { "moon" } else { "sun" }, 13.5 * p.m.zoom, p.accent))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.toggle_color_mode();
                                    cx.notify();
                                })),
                        )
                        .child(
                            div()
                                .id("topbar-lang")
                                .h(p.px(28.0))
                                .px(p.px(9.0))
                                .rounded(p.r(999.0))
                                .flex()
                                .items_center()
                                .gap(p.px(5.0))
                                .cursor_pointer()
                                .hover(|s| s.bg(p.active_glass))
                                .child(icon_svg("languages", 14.0 * p.m.zoom, p.accent))
                                .child(div().text_size(p.text(11.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.nav_ink).child(loc.code().to_uppercase()))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let next = this.session.locale.next();
                                    this.set_locale(next, cx);
                                    cx.notify();
                                })),
                        )
                        .child(
                            div()
                                .id("topbar-mini")
                                .icon_tip(t(loc, "shortcut.mini_player"), p)
                                .size(p.px(28.0))
                                .rounded(p.r(999.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(|s| s.bg(p.active_glass))
                                .child(icon_svg("mini-player", 14.0 * p.m.zoom, p.accent))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.enter_mini_player();
                                    cx.notify();
                                })),
                        ),
                ),
        )
        // Main titlebar area (aligned above Listening Room): VU meter + Volume/Avatar
        .child(
            div()
                .flex_1()
                .min_w(p.px(0.0))
                .h_full()
                .bg(linear_gradient(180.0, linear_color_stop(p.canvas, 0.0), linear_color_stop(Rgba { a: 0.0, ..p.canvas }, 1.0)))
                // Less the chevron's inset so the back glyph (not its hover circle) sits on the content edge.
                .when(show_sidebar, |el| el.pl(p.px(layout.main_pad_x - NAV_GLYPH_INSET)))
                .pr(p.px(layout.main_pad_x)) // avatar flush with the content's right edge
                .flex()
                .items_center()
                .justify_between()
                .gap(p.px(16.0))
                .child(div().flex_1().min_w(p.px(0.0)).overflow_hidden().flex().items_center().gap(p.px(14.0)).child(render_nav_cluster(app, p, cx)))
                .child(
                    div()
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .gap(p.px(8.0))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .when(app.karaoke_open, |el| el.children(crate::karaoke_view::render_refresh_sync_btn(app, p, cx)))
                        .child(if app.karaoke_open || app.visualizer.open { render_karaoke_close_btn(p, loc, cx) } else { render_bookmark_btn(app, p, cx) })
                        .child(div().pr(p.px(4.0)).child(render_volume_morph(app, eff_vol, p, cx)))
                        .when_some(render_update_badge(app, p, cx), |el, badge| el.child(badge))
                        .child(crate::toast::render_notif_bell(app, p, std::time::Instant::now(), cx))
                        .child(
                            div()
                                .id("topbar-avatar")
                                .size(p.px(28.0))
                                .rounded(p.r(999.0))
                                .when(menu_open, |el| el.bg(p.active_glass))
                                .border(p.bw())
                                .border_color(if menu_open { p.accent } else { p.badge_border })
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(|s| s.bg(p.active_glass).border_color(p.accent))
                                .text_size(p.text(12.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.accent)
                                .child("H")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.close_notif_panel();
                                    this.avatar_menu_open = !this.avatar_menu_open;
                                    this.avatar_submenu = None;
                                    cx.notify();
                                })),
                        ),
                ),
        )
        .into_any_element()
}

const NAV_BTN: f32 = 28.0;
const NAV_ICON: f32 = 15.0;
/// Gap from the back button's edge to its chevron: the icon is centred, and the stroke starts ~8/24 into its viewBox.
const NAV_GLYPH_INSET: f32 = (NAV_BTN - NAV_ICON) / 2.0 + NAV_ICON * 8.0 / 24.0;

/// History arrows + "up to parent" chip, top-left of the content area (Roon / browser style).
fn render_nav_cluster(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let arrow = |id: &'static str, icon: &'static str, enabled: bool, back: bool, cx: &mut Context<OrbisApp>| {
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
                    cx.notify();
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
                        cx.notify();
                    })),
            )
        })
        .into_any_element()
}

/// Karaoke and the visualizer cover the page, so the page bookmark makes way for closing them.
fn render_karaoke_close_btn(p: Palette, loc: LocaleId, cx: &mut Context<OrbisApp>) -> AnyElement {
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
            cx.notify();
        }))
        .into_any_element()
}

/// Bookmark toggle for the current page; filled when the page is already saved.
fn render_bookmark_btn(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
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
                cx.notify();
            }))
        })
        .into_any_element()
}

pub fn render_topbar(p: Palette, loc: LocaleId) -> AnyElement {
    div()
        .mt(p.px(42.0))
        .min_h(p.px(58.0))
        .pt(p.px(8.0))
        .flex()
        .items_center()
        .child(
            div()
                .flex()
                .items_baseline()
                .child(div().text_size(p.text(32.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t(loc, "topbar.title")))
                .child(div().text_size(p.text(32.0)).font_weight(FontWeight::BOLD).text_color(p.accent).child(".")),
        )
        .into_any_element()
}

fn render_update_badge(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> Option<AnyElement> {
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
                    cx.notify();
                }
            }))
            .into_any_element(),
    )
}
