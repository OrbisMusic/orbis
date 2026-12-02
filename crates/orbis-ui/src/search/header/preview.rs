use super::super::state::PreviewStatus;
use super::super::state::SearchViewState;
use crate::assets::{icon_svg, render_spinner};
use crate::i18n::t;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{Context, Div, FontWeight, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div};
use orbis_types::LocaleId;

pub(super) fn preview_banner(st: &SearchViewState, loc: LocaleId, secs: f32, p: Palette, cx: &mut Context<'_, OrbisApp>) -> Option<Div> {
    match &st.preview {
        PreviewStatus::Idle => None,
        PreviewStatus::Buffering { title, artist, .. } => Some((true, title.clone(), artist.clone())),
        PreviewStatus::Playing { title, artist, .. } => Some((false, title.clone(), artist.clone())),
    }
    .map(|(buffering, title, artist)| {
        div()
            .mt(p.px(10.0))
            .px(p.px(14.0))
            .py(p.px(8.0))
            .rounded(p.r(10.0))
            .bg(p.badge_bg)
            .border(p.bw())
            .border_color(p.badge_border)
            .flex()
            .items_center()
            .justify_between()
            .gap(p.px(10.0))
            .child(
                div()
                    .flex_1()
                    .min_w(p.px(0.0))
                    .flex()
                    .items_center()
                    .gap(p.px(8.0))
                    .child(if buffering {
                        render_spinner(13.0, secs, p.edge, p.accent)
                    } else {
                        div().size(p.px(8.0)).rounded(p.r(999.0)).bg(p.accent).into_any_element()
                    })
                    .child(
                        div()
                            .text_size(p.text(12.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.accent)
                            .child(t(loc, if buffering { "search.preview_buffering" } else { "search.preview_live" })),
                    )
                    .child(div().flex_1().min_w(p.px(0.0)).text_size(p.text(12.4)).text_color(p.ink).truncate().child(format!("{title} — {artist}"))),
            )
            .child(
                div()
                    .id("search-preview-stop")
                    .h(p.px(26.0))
                    .px(p.px(10.0))
                    .rounded(p.r(999.0))
                    .bg(p.card)
                    .border(p.bw())
                    .border_color(p.edge)
                    .flex()
                    .items_center()
                    .gap(p.px(5.0))
                    .cursor_pointer()
                    .hover(|s| s.border_color(p.accent))
                    .child(icon_svg("stop-fill", 10.0 * p.m.zoom, p.accent))
                    .child(div().text_size(p.text(11.4)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t(loc, "radio.stop")))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.stop_online_preview();
                        this.invalidate(crate::region_views::Dirty::stage_page(), cx);
                    })),
            )
    })
}
