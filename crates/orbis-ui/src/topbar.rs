use crate::assets::icon_svg;
use crate::state::{ModalKind, OrbisApp};
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, px, rgb,
};

pub fn render_topbar(p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    div()
        .min_h(px(84.0))
        .pt(px(18.0))
        .flex()
        .items_center()
        .justify_between()
        .gap(px(16.0))
        .child(
            div()
                .flex()
                .items_baseline()
                .child(div().text_size(px(32.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child("Listening Room"))
                .child(div().text_size(px(32.0)).font_weight(FontWeight::BOLD).text_color(p.accent).child(".")),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.0))
                .child(
                    div()
                        .id("topbar-search")
                        .w(px(248.0))
                        .h(px(38.0))
                        .px(px(13.0))
                        .rounded(px(999.0))
                        .bg(p.card)
                        .border_1()
                        .border_color(p.edge)
                        .flex()
                        .items_center()
                        .gap(px(9.0))
                        .cursor_pointer()
                        .hover(|s| s.border_color(p.accent))
                        .child(icon_svg("search", 15.0, p.muted))
                        .child(div().flex_1().text_size(px(12.8)).text_color(p.muted).child("Search tracks, artists..."))
                        .child(div().px(px(6.0)).py(px(2.0)).rounded(px(4.0)).border_1().border_color(p.edge).text_size(px(10.5)).text_color(p.subtle).child("⌘ K"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.input_text.clear();
                            this.modal = Some(ModalKind::Search);
                            cx.notify();
                        })),
                )
                .child(
                    div()
                        .id("topbar-decks")
                        .h(px(38.0))
                        .px(px(13.0))
                        .rounded(px(999.0))
                        .bg(p.card)
                        .border_1()
                        .border_color(p.edge)
                        .flex()
                        .items_center()
                        .gap(px(7.0))
                        .cursor_pointer()
                        .hover(|s| s.border_color(p.accent))
                        .child(icon_svg("sliders", 14.5, p.accent))
                        .child(div().text_size(px(12.5)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child("Decks"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.modal = Some(ModalKind::DeckStudio);
                            cx.notify();
                        })),
                )
                .child(
                    div()
                        .id("topbar-avatar")
                        .size(px(36.0))
                        .rounded(px(999.0))
                        .bg(p.active_bg)
                        .border_1()
                        .border_color(p.badge_border)
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|s| s.border_color(p.accent))
                        .text_size(px(13.5))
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
        .child(div().text_size(px(11.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.subtle).child("BALLISTIC STEREO OUTPUT METER · 64-BIT BUS"))
        .child(div().flex().items_center().gap(px(20.0)).child(meter_row("L", pl)).child(meter_row("R", pr)))
        .into_any_element()
}
