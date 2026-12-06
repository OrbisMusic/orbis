use super::InspectorFocus;
use super::phase2_state::OnlineSourceFilter;
use crate::i18n::t;
use crate::region_views::Dirty;
use crate::render_counters::LayerKind;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, ParentElement, StatefulInteractiveElement, Styled, div, prelude::*};

pub(super) fn render_online_tab(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let st = &app.engine_ui.tag_inspector;
    let loc = app.session.locale;
    let src_btn = |id: &'static str, lbl: &'static str, f: OnlineSourceFilter| {
        let on = st.online.source == f;
        div()
            .id(id)
            .px(p.px(9.0))
            .py(p.px(4.0))
            .rounded(p.r(999.0))
            .bg(if on { p.active_glass } else { p.canvas })
            .border(p.bw())
            .border_color(if on { p.accent } else { p.edge })
            .cursor_pointer()
            .text_size(p.text(11.0))
            .text_color(if on { p.accent } else { p.subtle })
            .child(lbl)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.engine_ui.tag_inspector.online.source = f;
                this.invalidate(Dirty::Layer(LayerKind::Drawers), cx);
            }))
    };

    let q_input = |id: &'static str, focus: InspectorFocus, val: &str, hint: &'static str| {
        let active = st.focus.as_ref() == Some(&focus);
        div()
            .id(id)
            .min_h(p.px(30.0))
            .px(p.px(8.0))
            .rounded(p.r(6.0))
            .bg(p.canvas)
            .border(p.bw())
            .border_color(if active { p.accent } else { p.edge })
            .flex()
            .items_center()
            .text_size(p.text(12.0))
            .cursor_pointer()
            .child(crate::text_field::field_text(val, hint, active, 13.0, p))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.engine_ui.tag_inspector.focus = Some(focus.clone());
                this.invalidate(Dirty::Layer(LayerKind::Drawers), cx);
            }))
    };

    let cands: Vec<AnyElement> = st
        .online
        .candidates
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let meta =
                [c.year.map(|y| y.to_string()), c.label.clone(), c.format.clone(), c.country.clone()].into_iter().flatten().collect::<Vec<_>>().join(" · ");
            let cand_clone = c.clone();
            div()
                .id(("tag-onl-c", i))
                .p(p.px(9.0))
                .rounded(p.r(8.0))
                .bg(p.canvas)
                .border(p.bw())
                .border_color(p.edge)
                .cursor_pointer()
                .hover(|s| s.border_color(p.accent))
                .flex()
                .flex_col()
                .gap(p.px(2.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(p.px(6.0))
                        .child(
                            div()
                                .flex_1()
                                .min_w(p.px(0.0))
                                .truncate()
                                .text_size(p.text(12.2))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(p.ink)
                                .child(c.title.clone()),
                        )
                        .child(div().text_size(p.text(10.2)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child(c.source)),
                )
                .child(div().text_size(p.text(11.2)).text_color(p.muted).truncate().child(format!("{} · {meta}", c.artist)))
                .on_click(cx.listener(move |this, _, _, cx| this.fetch_online_candidate(cand_clone.clone(), cx)))
                .into_any_element()
        })
        .collect();

    let selected_card = st.online.selected.as_ref().map(|rel| {
        let info = [rel.release_date.as_deref(), rel.label.as_deref(), rel.catalog_number.as_deref(), rel.barcode.as_deref()]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" · ");
        div()
            .p(p.px(10.0))
            .rounded(p.r(8.0))
            .bg(p.active_bg)
            .border(p.bw())
            .border_color(p.accent)
            .flex()
            .flex_col()
            .gap(p.px(6.0))
            .child(div().text_size(p.text(12.4)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(format!("{} — {}", rel.artist, rel.album_title)))
            .when(!info.is_empty(), |el| el.child(div().text_size(p.text(11.2)).text_color(p.subtle).child(info)))
            .child(
                div()
                    .flex()
                    .gap(p.px(8.0))
                    .child(
                        div()
                            .id("tag-onl-stage")
                            .px(p.px(10.0))
                            .py(p.px(5.0))
                            .rounded(p.r(6.0))
                            .bg(p.primary_btn)
                            .text_color(p.primary_ink)
                            .cursor_pointer()
                            .text_size(p.text(11.4))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(t(loc, "tags.onl_stage_tags"))
                            .on_click(cx.listener(|this, _, _, cx| this.stage_selected_online_release(cx))),
                    )
                    .when(rel.cover_url.is_some(), |el| {
                        el.child(
                            div()
                                .id("tag-onl-cover")
                                .px(p.px(10.0))
                                .py(p.px(5.0))
                                .rounded(p.r(6.0))
                                .border(p.bw())
                                .border_color(p.edge)
                                .cursor_pointer()
                                .hover(|s| s.border_color(p.accent))
                                .text_size(p.text(11.4))
                                .text_color(p.ink)
                                .child(t(loc, "tags.onl_stage_cover"))
                                .on_click(cx.listener(|this, _, _, cx| this.stage_selected_online_cover(cx))),
                        )
                    }),
            )
    });

    div()
        .flex()
        .flex_col()
        .gap(p.px(10.0))
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap(p.px(6.0))
                .child(src_btn("onl-all", "All", OnlineSourceFilter::All))
                .child(src_btn("onl-mb", "MusicBrainz", OnlineSourceFilter::MusicBrainz))
                .child(src_btn("onl-it", "iTunes", OnlineSourceFilter::ITunes))
                .child(src_btn("onl-dc", "Discogs", OnlineSourceFilter::Discogs)),
        )
        .child(q_input("onl-art", InspectorFocus::OnlineArtist, &st.online.artist, t(loc, "tags.field_artist")))
        .child(q_input("onl-alb", InspectorFocus::OnlineAlbum, &st.online.album, t(loc, "tags.field_album")))
        .child(
            div()
                .flex()
                .gap(p.px(6.0))
                .child(div().flex_1().child(q_input("onl-bc", InspectorFocus::OnlineBarcode, &st.online.barcode, t(loc, "tags.field_barcode"))))
                .child(
                    div()
                        .id("onl-search")
                        .h(p.px(30.0))
                        .px(p.px(14.0))
                        .rounded(p.r(6.0))
                        .bg(p.primary_btn)
                        .text_color(p.primary_ink)
                        .flex()
                        .items_center()
                        .cursor_pointer()
                        .when(st.online.searching, |d| d.opacity(0.5))
                        .text_size(p.text(11.6))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(t(loc, "tags.onl_search"))
                        .on_click(cx.listener(|this, _, _, cx| this.search_online_releases(cx))),
                ),
        )
        .children(selected_card)
        .when(st.online.searching || st.online.fetching_release, |el| el.child(div().text_size(p.text(11.6)).text_color(p.muted).child(t(loc, "tags.loading"))))
        .children(cands)
        .into_any_element()
}
