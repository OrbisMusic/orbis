use crate::assets::icon_svg;
use crate::i18n::t;
use crate::region_views::Dirty;
use crate::render_counters::LayerKind;
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::tooltip::IconTip;
use crate::volume_morph::render_volume_morph;
use clusters::{NAV_GLYPH_INSET, render_bookmark_btn, render_karaoke_close_btn, render_lens_btn, render_nav_cluster, render_update_badge};
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MouseButton, MouseDownEvent, ParentElement, Rgba, StatefulInteractiveElement, Styled,
    WindowControlArea, div, linear_color_stop, linear_gradient, prelude::*, rgba,
};
use orbis_types::LocaleId;

mod clusters;

pub fn render_titlebar(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let eff_vol = if app.session.muted { 0 } else { app.session.volume };
    let loc = app.session.locale;
    let is_light = app.session.color_mode.is_light();
    let menu_open = app.avatar_menu_open;
    let layout = app.layout;
    let show_sidebar = layout.sidebar_pinned();
    let compact_toggle = layout.is_compact_window();
    let drawer_open = layout.sidebar_overlay();
    let main_p = if app.titlebar_on_photo() {
        let dark = p.over_photo(app.session.theme);
        Palette { canvas: Rgba { a: 0.55, ..dark.canvas }, ..dark }
    } else {
        p
    };
    // Without a pinned sidebar the left cluster floats over the page too.
    let p = if show_sidebar { p } else { main_p };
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
                                        this.invalidate_each(
                                            [Dirty::Layer(LayerKind::Drawers), Dirty::Layer(LayerKind::Titlebar), Dirty::Layer(LayerKind::Menus)],
                                            cx,
                                        );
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
                                    this.invalidate(Dirty::All, cx);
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
                                    let next = crate::i18n::next_locale(this.session.locale);
                                    this.set_locale(next, cx);
                                    this.invalidate(Dirty::All, cx);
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
                                    this.invalidate(Dirty::All, cx);
                                })),
                        ),
                ),
        )
        // Main titlebar area (aligned above Listening Room): VU meter + Volume/Avatar
        .child({
            let p = main_p;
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
                        .when(app.karaoke_open, |el| {
                            el.child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(p.px(6.0))
                                    .opacity(app.karaoke_controls_alpha)
                                    .children(crate::karaoke_view::render_topbar_controls(app, p, cx))
                                    .children(crate::karaoke_view::render_refresh_sync_btn(app, p, cx)),
                            )
                        })
                        .child(if app.karaoke_open || app.visualizer.open {
                            div()
                                .when(app.karaoke_open, |el| el.opacity(app.karaoke_controls_alpha))
                                .child(render_karaoke_close_btn(p, loc, cx))
                                .into_any_element()
                        } else {
                            div()
                                .flex()
                                .items_center()
                                .gap(p.px(2.0))
                                .child(render_lens_btn(app, p, cx))
                                .child(render_bookmark_btn(app, p, cx))
                                .into_any_element()
                        })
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
                                .hover(|s| s.border_color(p.accent))
                                .child(crate::wizard::avatar_view::render_avatar_badge(&app.user_profile, 26.0, p))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.close_notif_panel();
                                    this.avatar_menu_open = !this.avatar_menu_open;
                                    this.avatar_submenu = None;
                                    this.invalidate_each([Dirty::Layer(LayerKind::Menus), Dirty::Toast], cx);
                                })),
                        ),
                )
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
