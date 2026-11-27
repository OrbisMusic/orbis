use crate::assets::icon_svg;
use crate::i18n::{locale_name, t, tf};
use crate::state::{ModalKind, OrbisApp};
use crate::theme::Palette;
use crate::wave_canvas::render_volume_bar;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MouseButton, MouseDownEvent,
    ParentElement, Rgba, StatefulInteractiveElement, Styled, WindowControlArea, div,
    linear_color_stop, linear_gradient, prelude::*, px, rgb, rgba,
};
use orbis_types::LocaleId;

pub fn render_titlebar(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let eff_vol = if app.session.muted { 0 } else { app.session.volume };
    let loc = app.session.locale;
    let is_light = app.session.color_mode.is_light();
    let menu_open = app.avatar_menu_open;
    let show_sidebar = app.session.slots.show_sidebar;
    let show_vu = app.session.slots.show_vu_strip;
    div()
        .id("orbis-titlebar")
        .absolute().top_0().left(px(76.0)).right_0().h(px(42.0))
        .flex().items_center()
        .window_control_area(WindowControlArea::Drag)
        .bg(rgba(0x00000000))
        .on_mouse_down(MouseButton::Left, |ev: &MouseDownEvent, window, cx| {
            if ev.click_count >= 2 {
                window.zoom_window();
                cx.stop_propagation();
            }
        })
        // Top-left cluster (above sidebar, next to traffic lights): Mode + Language
        .child(
            div()
                .h_full().pl(px(6.0)).flex_shrink_0().flex().items_center()
                .when(show_sidebar, |el| el.w(px((app.sidebar_width - 76.0).max(0.0))))
                .when(!show_sidebar, |el| el.pr(px(16.0)))
                .child(
                    div()
                        .flex().items_center().gap(px(6.0))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(
                            div()
                                .id("topbar-mode")
                                .size(px(28.0)).rounded(px(999.0))
                                .flex().items_center().justify_center().cursor_pointer()
                                .hover(|s| s.bg(p.active_glass))
                                .child(icon_svg(if is_light { "moon" } else { "sun" }, 13.5, p.accent))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.toggle_color_mode();
                                    cx.notify();
                                })),
                        )
                        .child(
                            div()
                                .id("topbar-lang")
                                .h(px(28.0)).px(px(9.0)).rounded(px(999.0))
                                .flex().items_center().gap(px(5.0)).cursor_pointer()
                                .hover(|s| s.bg(p.active_glass))
                                .child(icon_svg("globe", 13.0, p.accent))
                                .child(div().text_size(px(11.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(loc.code().to_uppercase()))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.session.locale = this.session.locale.next();
                                    this.persist();
                                    this.notify_toast(locale_name(this.session.locale));
                                    cx.notify();
                                })),
                        ),
                ),
        )
        // Main titlebar area (aligned above Listening Room): VU meter + Volume/Avatar
        .child(
            div()
                .flex_1().min_w(px(0.0)).h_full()
                .bg(linear_gradient(
                    180.0,
                    linear_color_stop(p.canvas, 0.0),
                    linear_color_stop(Rgba { a: 0.0, ..p.canvas }, 1.0),
                ))
                .when(show_sidebar, |el| el.pl(px(36.0)))
                .pr(px(16.0))
                .flex().items_center().justify_between().gap(px(16.0))
                .child(
                    div()
                        .flex_1().min_w(px(0.0)).overflow_hidden()
                        .flex().items_center()
                        .when(show_vu, |el| el.child(render_vu_strip(app, p))),
                )
                .child(
                    div()
                        .flex_shrink_0().flex().items_center().gap(px(8.0))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(
                            div()
                                .flex().items_center().gap(px(6.0)).pr(px(4.0))
                                .child(
                                    div()
                                        .id("titlebar-mute")
                                        .size(px(28.0)).rounded(px(999.0))
                                        .flex().items_center().justify_center().cursor_pointer()
                                        .hover(|s| s.bg(p.active_glass))
                                        .child(icon_svg(if eff_vol == 0 { "volume-x" } else { "volume-2" }, 15.0, p.subtle))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.toggle_mute();
                                            cx.notify();
                                        })),
                                )
                                .child(render_volume_bar(eff_vol, p, cx)),
                        )
                        .child(
                            div()
                                .id("topbar-avatar")
                                .size(px(28.0)).rounded(px(999.0))
                                .when(menu_open, |el| el.bg(p.active_glass))
                                .border_1()
                                .border_color(if menu_open { p.accent } else { p.badge_border })
                                .flex().items_center().justify_center().cursor_pointer()
                                .hover(|s| s.bg(p.active_glass).border_color(p.accent))
                                .text_size(px(12.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent)
                                .child("H")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.avatar_menu_open = !this.avatar_menu_open;
                                    cx.notify();
                                })),
                        ),
                ),
        )
        .into_any_element()
}

pub fn render_avatar_menu(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let n = app.tracks.len().to_string();
    let menu_item = |id: &'static str,
                     ico: &'static str,
                     label: &'static str,
                     has_sub: bool,
                     on_press: fn(&mut OrbisApp),
                     cx: &mut Context<OrbisApp>| {
        div()
            .id(id)
            .w_full().px(px(10.0)).py(px(8.5)).rounded(px(8.0))
            .flex().items_center().gap(px(10.0)).cursor_pointer()
            .hover(|s| s.bg(p.active_glass))
            .child(icon_svg(ico, 15.5, p.accent))
            .child(div().flex_1().min_w(px(0.0)).text_size(px(13.0)).text_color(p.ink).truncate().child(label))
            .when(has_sub, |el| el.child(icon_svg("chevron-right", 13.5, p.muted)))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.avatar_menu_open = false;
                on_press(this);
                cx.notify();
            }))
    };

    div()
        .id("avatar-menu-backdrop")
        .absolute().inset_0()
        .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
            this.avatar_menu_open = false;
            cx.notify();
        }))
        .child(
            div()
                .id("avatar-menu-card")
                .absolute().top(px(46.0)).right(px(16.0))
                .w(px(276.0)).p(px(8.0)).rounded(px(14.0))
                .bg(p.modal).border_1().border_color(p.edge).shadow_lg()
                .flex().flex_col().gap(px(2.0))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .px(px(10.0)).py(px(8.0)).mb(px(4.0))
                        .border_b_1().border_color(p.edge)
                        .flex().items_center().gap(px(10.0))
                        .child(
                            div()
                                .size(px(30.0)).rounded(px(999.0)).bg(p.active_glass).border_1().border_color(p.badge_border)
                                .flex().items_center().justify_center().text_size(px(12.5)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child("H"),
                        )
                        .child(
                            div()
                                .flex_1().min_w(px(0.0)).flex().flex_col()
                                .child(div().text_size(px(13.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).truncate().child(t(loc, "modal.profile_title")))
                                .child(div().text_size(px(11.0)).text_color(p.muted).truncate().child(tf(loc, "modal.profile_subtitle", &[("n", &n)]))),
                        ),
                )
                .child(menu_item("av-decks", "sliders", t(loc, "topbar.decks"), true, |a| a.modal = Some(ModalKind::DeckStudio), cx))
                .child(menu_item("av-fidelity", "audio-lines", t(loc, "modal.profile_fidelity"), false, |a| a.modal = Some(ModalKind::FidelityLedger), cx))
                .child(menu_item("av-import", "folder", t(loc, "modal.profile_import"), false, OrbisApp::import_default_music_folder, cx))
                .child(menu_item("av-shortcuts", "search", t(loc, "modal.profile_shortcuts"), false, |a| a.modal = Some(ModalKind::Shortcuts), cx)),
        )
        .into_any_element()
}

pub fn render_topbar(p: Palette, loc: LocaleId) -> AnyElement {
    div()
        .mt(px(42.0)).min_h(px(58.0)).pt(px(8.0))
        .flex().items_center()
        .child(
            div()
                .flex().items_baseline()
                .child(div().text_size(px(32.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t(loc, "topbar.title")))
                .child(div().text_size(px(32.0)).font_weight(FontWeight::BOLD).text_color(p.accent).child(".")),
        )
        .into_any_element()
}

pub fn render_vu_strip(app: &OrbisApp, p: Palette) -> AnyElement {
    let [pl, pr] = if app.audio.is_playing() { app.audio.peaks() } else { [0.02, 0.02] };
    let meter_row = |ch: &'static str, peak: f32| {
        let lit = ((peak.sqrt() * 28.0).round() as usize).clamp(1, 28);
        div()
            .flex().items_center().gap(px(6.0))
            .child(div().w(px(16.0)).text_size(px(10.5)).font_weight(FontWeight::BOLD).text_color(p.muted).child(ch))
            .child(div().flex().items_center().gap(px(3.0)).children((0..28).map(|i| {
                let col = if i >= lit { p.edge } else if i > 23 { rgb(0xf87171) } else { p.accent };
                div().w(px(7.0)).h(px(9.0)).rounded(px(2.0)).bg(col)
            })))
    };

    div()
        .flex()
        .items_center()
        .gap(px(20.0))
        .child(meter_row("L", pl))
        .child(meter_row("R", pr))
        .into_any_element()
}
