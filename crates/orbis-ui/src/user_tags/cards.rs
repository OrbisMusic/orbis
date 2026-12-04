use crate::assets::icon_svg;
use crate::cover::render_track_cover;
use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::tooltip::IconTip;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba, SharedString, StatefulInteractiveElement, Styled, div,
    linear_color_stop, linear_gradient, prelude::*, rgb, rgba,
};
use orbis_types::{Track, UserTag};
use std::collections::HashSet;

/// First distinct covers among a tag's tracks; drives both the vault mosaic and each card's strip.
fn covers_of<'a>(app: &'a OrbisApp, ids: &mut dyn Iterator<Item = &'a String>, max: usize) -> Vec<&'a Track> {
    let mut seen = HashSet::new();
    ids.take(max * 8)
        .filter_map(|id| app.track_by_id(id))
        .filter(|tr| seen.insert(tr.cover_path.as_ref().map(|c| c.to_string_lossy().into_owned()).unwrap_or_else(|| tr.id.clone())))
        .take(max)
        .collect()
}

pub(super) fn render_tag_card(app: &OrbisApp, tag: &UserTag, r_idx: usize, c_idx: usize, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let (tid_open, tid_play) = (tag.id.clone(), tag.id.clone());
    let tr_n = tag.track_ids.len().to_string();
    let color = rgb(tag.color_hex);
    let covers = covers_of(app, &mut tag.track_ids.iter(), 4);
    let art = if covers.is_empty() {
        div()
            .size_full()
            .bg(linear_gradient(135.0, linear_color_stop(Rgba { a: 0.30, ..color }, 0.0), linear_color_stop(Rgba { a: 0.08, ..color }, 1.0)))
            .flex()
            .items_center()
            .justify_center()
            .child(icon_svg("tag-fill", 40.0 * p.m.zoom, Rgba { a: 0.55, ..color }))
    } else {
        div().size_full().flex().children(covers.iter().map(|tr| div().flex_1().h_full().child(render_track_cover(tr, p.r(0.0)))))
    };
    div()
        .id(SharedString::from(format!("utag-card-{r_idx}-{c_idx}")))
        .group("utag-card")
        .flex_1()
        .min_w(p.px(0.0))
        .rounded(p.r(12.0))
        .overflow_hidden()
        .bg(p.card)
        .border(p.bw())
        .border_color(p.edge)
        .flex()
        .flex_col()
        .cursor_pointer()
        .hover(|s| s.border_color(color).shadow_md())
        .child(
            div()
                .relative()
                .w_full()
                .h(p.px(118.0))
                .overflow_hidden()
                .child(art)
                // Tag colour washes up from the bottom so every card reads as its tag at a glance.
                .child(div().absolute().inset_0().bg(linear_gradient(
                    180.0,
                    linear_color_stop(Rgba { a: 0.0, ..color }, 0.35),
                    linear_color_stop(Rgba { a: 0.75, ..color }, 1.0),
                )))
                .child(div().absolute().left_0().right_0().bottom_0().h(p.px(4.0)).bg(color))
                .when(!tag.track_ids.is_empty(), |el| {
                    el.child(
                        div()
                            .id(SharedString::from(format!("utag-cplay-{r_idx}-{c_idx}")))
                            .icon_tip(t(loc, "hero.play"), p)
                            .absolute()
                            .right(p.px(10.0))
                            .bottom(p.px(12.0))
                            .size(p.px(36.0))
                            .rounded(p.r(999.0))
                            .bg(p.accent)
                            .shadow_md()
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .opacity(0.0)
                            .group_hover("utag-card", |s| s.opacity(1.0))
                            .hover(|s| s.opacity(0.9))
                            .child(icon_svg("play-fill", 13.0 * p.m.zoom, p.primary_ink))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.play_user_tag(&tid_play, false);
                                this.invalidate(crate::region_views::Dirty::Queue, cx);
                            })),
                    )
                }),
        )
        .child(
            div()
                .px(p.px(14.0))
                .py(p.px(12.0))
                .flex()
                .items_center()
                .gap(p.px(10.0))
                .child(div().size(p.px(30.0)).rounded(p.r(8.0)).bg(color).flex_shrink_0().flex().items_center().justify_center().child(icon_svg(
                    "tag-fill",
                    14.0 * p.m.zoom,
                    rgba(0xffffffea),
                )))
                .child(
                    div()
                        .flex_1()
                        .min_w(p.px(0.0))
                        .flex()
                        .flex_col()
                        .gap(p.px(1.0))
                        .child(div().text_size(p.text(14.2)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).truncate().child(tag.name.clone()))
                        .child(div().text_size(p.text(11.8)).text_color(p.muted).child(tf(loc, "modal.tracks_count", &[("n", &tr_n)]))),
                ),
        )
        .on_click(cx.listener(move |this, _, _, cx| {
            this.user_tags_view.selected_tag_id = Some(tid_open.clone());
            this.invalidate(crate::region_views::Dirty::stage_page(), cx);
        }))
        .into_any_element()
}

/// Vault card, same shape as the Favorites / Listen Later summary.
pub(super) fn render_tags_vault(app: &OrbisApp, p: Palette) -> Option<gpui::Div> {
    let loc = app.session.locale;
    let st = &app.user_tags_view;
    (!st.tags.is_empty()).then(|| {
        let tagged = st.tags.iter().map(|t| t.track_ids.len()).sum::<usize>().to_string();
        let covers = covers_of(app, &mut st.tags.iter().flat_map(|t| t.track_ids.iter()), 4);
        let mosaic = if covers.len() >= 4 {
            let cell = |tr: &Track| div().size(p.px(39.0)).rounded(p.r(6.0)).overflow_hidden().bg(p.canvas).child(render_track_cover(tr, p.r(6.0)));
            div()
                .size(p.px(82.0))
                .flex_shrink_0()
                .flex()
                .flex_col()
                .gap(p.px(4.0))
                .child(div().flex().gap(p.px(4.0)).child(cell(covers[0])).child(cell(covers[1])))
                .child(div().flex().gap(p.px(4.0)).child(cell(covers[2])).child(cell(covers[3])))
        } else if let Some(first) = covers.first() {
            div().size(p.px(82.0)).rounded(p.r(11.0)).overflow_hidden().bg(p.canvas).flex_shrink_0().child(render_track_cover(first, p.r(11.0)))
        } else {
            div()
                .size(p.px(82.0))
                .rounded(p.r(11.0))
                .bg(p.active_glass)
                .border(p.bw())
                .border_color(p.badge_border)
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .child(icon_svg("tag-fill", 30.0 * p.m.zoom, p.accent))
        };
        let chips = st.tags.iter().take(6).map(|tag| {
            div()
                .px(p.px(8.0))
                .py(p.px(2.5))
                .rounded(p.r(999.0))
                .bg(Rgba { a: 0.14, ..rgb(tag.color_hex) })
                .border(p.bw())
                .border_color(Rgba { a: 0.35, ..rgb(tag.color_hex) })
                .flex()
                .items_center()
                .gap(p.px(5.0))
                .child(div().size(p.px(7.0)).rounded(p.r(999.0)).bg(rgb(tag.color_hex)))
                .child(div().text_size(p.text(10.8)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(tag.name.clone()))
        });
        div()
            .w_full()
            .mb(p.px(18.0))
            .p(p.px(16.0))
            .rounded(p.r(14.0))
            .bg(p.card)
            .border(p.bw())
            .border_color(p.edge)
            .flex()
            .items_center()
            .gap(p.px(16.0))
            .child(mosaic)
            .child(
                div()
                    .flex_1()
                    .min_w(p.px(0.0))
                    .flex()
                    .flex_col()
                    .gap(p.px(6.0))
                    .child(div().text_size(p.text(16.5)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).truncate().child(t(loc, "mytags.vault_title")))
                    .child(div().text_size(p.text(12.6)).text_color(p.subtle).truncate().child(tf(loc, "mytags.vault_sub", &[("n", &tagged)])))
                    .child(div().flex().flex_wrap().items_center().gap(p.px(6.0)).children(chips)),
            )
    })
}
