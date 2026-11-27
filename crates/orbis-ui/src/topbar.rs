use crate::assets::icon_svg;
use crate::i18n::{locale_name, t};
use crate::state::{ModalKind, OrbisApp};
use crate::theme::Palette;
use crate::wave_canvas::render_volume_bar;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MouseButton, MouseDownEvent,
    ParentElement, StatefulInteractiveElement, Styled, WindowControlArea, div, px, rgb, rgba,
};
use orbis_types::LocaleId;

pub fn render_titlebar(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let eff_vol = if app.session.muted { 0 } else { app.session.volume };
    let loc = app.session.locale;
    let is_light = app.session.color_mode.is_light();
    div()
        .id("orbis-titlebar")
        .absolute()
        .top_0()
        .left(px(76.0))
        .right_0()
        .h(px(42.0))
        .pr(px(16.0))
        .flex()
        .items_center()
        .justify_end()
        .window_control_area(WindowControlArea::Drag)
        .bg(rgba(0x00000000))
        .border_b_1()
        .border_color(p.hairline)
        .on_mouse_down(MouseButton::Left, |ev: &MouseDownEvent, window, cx| {
            if ev.click_count >= 2 {
                window.zoom_window();
                cx.stop_propagation();
            }
        })
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .pr(px(4.0))
                        .child(
                            div()
                                .id("titlebar-mute")
                                .size(px(28.0))
                                .rounded(px(999.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(|s| s.bg(p.active_bg))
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
                        .id("topbar-search")
                        .w(px(216.0))
                        .h(px(28.0))
                        .px(px(11.0))
                        .rounded(px(999.0))
                        .bg(p.card)
                        .border_1()
                        .border_color(p.edge)
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .cursor_pointer()
                        .hover(|s| s.border_color(p.accent))
                        .child(icon_svg("search", 13.5, p.muted))
                        .child(div().flex_1().text_size(px(12.0)).text_color(p.muted).truncate().child(t(loc, "topbar.search_placeholder")))
                        .child(div().px(px(5.0)).py(px(1.0)).rounded(px(4.0)).border_1().border_color(p.edge).text_size(px(10.0)).text_color(p.subtle).child("⌘ K"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.input_text.clear();
                            this.modal = Some(ModalKind::Search);
                            cx.notify();
                        })),
                )
                .child(
                    div()
                        .id("topbar-mode")
                        .size(px(28.0))
                        .rounded(px(999.0))
                        .bg(p.card)
                        .border_1()
                        .border_color(p.edge)
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|s| s.border_color(p.accent))
                        .child(icon_svg(if is_light { "moon" } else { "sun" }, 13.5, p.accent))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.session.color_mode = this.session.color_mode.toggle();
                            this.persist();
                            let k = if this.session.color_mode.is_light() { "modal.mode_light" } else { "modal.mode_dark" };
                            this.notify_toast(t(this.session.locale, k));
                            cx.notify();
                        })),
                )
                .child(
                    div()
                        .id("topbar-lang")
                        .h(px(28.0))
                        .px(px(9.0))
                        .rounded(px(999.0))
                        .bg(p.card)
                        .border_1()
                        .border_color(p.edge)
                        .flex()
                        .items_center()
                        .gap(px(5.0))
                        .cursor_pointer()
                        .hover(|s| s.border_color(p.accent))
                        .child(icon_svg("globe", 13.0, p.accent))
                        .child(div().text_size(px(11.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(loc.code().to_uppercase()))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.session.locale = this.session.locale.next();
                            this.persist();
                            this.notify_toast(locale_name(this.session.locale));
                            cx.notify();
                        })),
                )
                .child(
                    div()
                        .id("topbar-decks")
                        .h(px(28.0))
                        .px(px(11.0))
                        .rounded(px(999.0))
                        .bg(p.card)
                        .border_1()
                        .border_color(p.edge)
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .cursor_pointer()
                        .hover(|s| s.border_color(p.accent))
                        .child(icon_svg("sliders", 13.5, p.accent))
                        .child(div().text_size(px(12.0)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(t(loc, "topbar.decks")))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.modal = Some(ModalKind::DeckStudio);
                            cx.notify();
                        })),
                )
                .child(
                    div()
                        .id("topbar-avatar")
                        .size(px(28.0))
                        .rounded(px(999.0))
                        .bg(p.active_bg)
                        .border_1()
                        .border_color(p.badge_border)
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|s| s.border_color(p.accent))
                        .text_size(px(12.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.accent)
                        .child("H")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.modal = Some(ModalKind::Profile);
                            cx.notify();
                        })),
                ),
        )
        .into_any_element()
}

pub fn render_topbar(p: Palette, loc: LocaleId) -> AnyElement {
    div()
        .mt(px(42.0))
        .min_h(px(58.0))
        .pt(px(8.0))
        .flex()
        .items_center()
        .child(
            div()
                .flex()
                .items_baseline()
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
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(div().w(px(16.0)).text_size(px(10.5)).font_weight(FontWeight::BOLD).text_color(p.muted).child(ch))
            .child(div().flex().items_center().gap(px(3.0)).children((0..28).map(|i| {
                let col = if i >= lit { p.edge } else if i > 23 { rgb(0xf87171) } else { p.accent };
                div().w(px(7.0)).h(px(9.0)).rounded(px(2.0)).bg(col)
            })))
    };

    div()
        .mb(px(18.0))
        .px(px(16.0))
        .py(px(10.0))
        .rounded(px(12.0))
        .bg(p.card)
        .border_1()
        .border_color(p.edge)
        .flex()
        .items_center()
        .justify_between()
        .child(div().text_size(px(11.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.subtle).child(t(app.session.locale, "vu.header")))
        .child(div().flex().items_center().gap(px(20.0)).child(meter_row("L", pl)).child(meter_row("R", pr)))
        .into_any_element()
}
