use super::InspectorFocus;
use crate::assets::icon_svg;
use crate::i18n::{t, tf};
use crate::region_views::Dirty;
use crate::render_counters::LayerKind;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, ParentElement, StatefulInteractiveElement, Styled, div, prelude::*};
use orbis_types::{CoverSummary, TagFieldId};

pub(super) fn render_tags_tab(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let st = &app.engine_ui.tag_inspector;
    let loc = app.session.locale;
    let cover_card = st.summary.as_ref().map(|s| render_cover_bar(&s.cover, loc, p));

    let single_fields = [
        (TagFieldId::Title, "tags.field_title"),
        (TagFieldId::Artist, "tags.field_artist"),
        (TagFieldId::AlbumArtist, "tags.field_album_artist"),
        (TagFieldId::Album, "tags.field_album"),
        (TagFieldId::Genre, "tags.field_genre"),
        (TagFieldId::Year, "tags.field_year"),
    ];
    let pair_rows = [
        ((TagFieldId::TrackNumber, "tags.field_track"), (TagFieldId::TrackTotal, "tags.field_of")),
        ((TagFieldId::DiscNumber, "tags.field_disc"), (TagFieldId::DiscTotal, "tags.field_of")),
    ];
    let long_fields = [(TagFieldId::Comment, "tags.field_comment"), (TagFieldId::Lyrics, "tags.field_lyrics")];
    let credits = [
        (TagFieldId::Composer, "tags.field_composer"),
        (TagFieldId::Conductor, "tags.field_conductor"),
        (TagFieldId::Work, "tags.field_work"),
        (TagFieldId::Movement, "tags.field_movement"),
        (TagFieldId::MovementNumber, "tags.field_movement_no"),
        (TagFieldId::Label, "tags.field_label"),
        (TagFieldId::CatalogNumber, "tags.field_catalog_no"),
        (TagFieldId::Producer, "tags.field_producer"),
        (TagFieldId::Engineer, "tags.field_engineer"),
        (TagFieldId::Mastering, "tags.field_mastering"),
        (TagFieldId::Soloist, "tags.field_soloist"),
        (TagFieldId::Orchestra, "tags.field_orchestra"),
        (TagFieldId::Isrc, "tags.field_isrc"),
        (TagFieldId::Barcode, "tags.field_barcode"),
    ];

    div()
        .flex()
        .flex_col()
        .gap(p.px(10.0))
        .children(cover_card)
        .children(single_fields.into_iter().map(|(f, k)| field_row(app, f, t(loc, k), p, cx)))
        .children(pair_rows.into_iter().map(|((l, lk), (r, rk))| {
            div()
                .flex()
                .gap(p.px(8.0))
                .child(div().flex_1().child(field_row(app, l, t(loc, lk), p, cx)))
                .child(div().w(p.px(84.0)).child(field_row(app, r, t(loc, rk), p, cx)))
        }))
        .children(long_fields.into_iter().map(|(f, k)| field_row(app, f, t(loc, k), p, cx)))
        .child(
            div()
                .id("tag-credits-toggle")
                .mt(p.px(4.0))
                .py(p.px(6.0))
                .flex()
                .items_center()
                .gap(p.px(6.0))
                .cursor_pointer()
                .child(icon_svg(if st.extended_open { "chevron-down" } else { "chevron-right" }, 13.0 * p.m.zoom, p.muted))
                .child(div().text_size(p.text(11.6)).font_weight(FontWeight::SEMIBOLD).text_color(p.subtle).child(t(loc, "tags.classical_section")))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.engine_ui.tag_inspector.extended_open = !this.engine_ui.tag_inspector.extended_open;
                    this.invalidate(Dirty::Layer(LayerKind::Drawers), cx);
                })),
        )
        .when(st.extended_open, |el| el.children(credits.into_iter().map(|(f, k)| field_row(app, f, t(loc, k), p, cx))))
        .when_some(st.error.clone(), |el, err| {
            el.child(div().px(p.px(10.0)).py(p.px(7.0)).rounded(p.r(7.0)).bg(p.active_bg).text_size(p.text(11.8)).text_color(p.accent).child(err))
        })
        .into_any_element()
}

fn render_cover_bar(cover: &CoverSummary, loc: orbis_types::LocaleId, p: Palette) -> gpui::Div {
    let text = match cover {
        CoverSummary::None => t(loc, "tags.cover_none").to_string(),
        CoverSummary::Mixed => t(loc, "tags.cover_mixed").to_string(),
        CoverSummary::Same { byte_len, mime, .. } => {
            let kb = (*byte_len / 1024).max(1);
            tf(loc, "tags.cover_same", &[("mime", mime), ("kb", &kb.to_string())])
        }
    };
    div()
        .px(p.px(10.0))
        .py(p.px(7.0))
        .rounded(p.r(8.0))
        .bg(p.canvas)
        .border(p.bw())
        .border_color(p.edge)
        .flex()
        .items_center()
        .gap(p.px(8.0))
        .child(icon_svg("disc-3", 14.0 * p.m.zoom, p.accent))
        .child(div().flex_1().min_w(p.px(0.0)).truncate().text_size(p.text(11.8)).text_color(p.subtle).child(text))
}

fn field_row(app: &OrbisApp, f: TagFieldId, label: &'static str, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let st = &app.engine_ui.tag_inspector;
    let loc = app.session.locale;
    let active = st.active_core_field() == Some(f);
    let val = st.display_value(f).to_string();
    let dirty = st.fields.get(&f).is_some_and(super::state::FieldBufState::is_dirty);
    let placeholder = if st.is_cleared(f) {
        t(loc, "tags.cleared_hint")
    } else if st.is_mixed(f) {
        t(loc, "tags.keep_mixed")
    } else {
        ""
    };
    let idx = f as usize;
    div()
        .id(("tag-f", idx))
        .flex()
        .flex_col()
        .gap(p.px(3.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(div().text_size(p.text(10.8)).font_weight(FontWeight::SEMIBOLD).text_color(if active { p.accent } else { p.subtle }).child(label))
                .when(dirty, |el| {
                    el.child(
                        div()
                            .id(("tag-rev", idx))
                            .cursor_pointer()
                            .text_size(p.text(10.5))
                            .text_color(p.accent)
                            .child(t(loc, "tags.revert_field"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.engine_ui.tag_inspector.revert_field(f);
                                this.invalidate(Dirty::Layer(LayerKind::Drawers), cx);
                            })),
                    )
                }),
        )
        .child(
            div()
                .w_full()
                .min_h(p.px(32.0))
                .px(p.px(10.0))
                .py(p.px(6.0))
                .rounded(p.r(7.0))
                .bg(p.canvas)
                .border(p.bw())
                .border_color(if active { p.accent } else { p.edge })
                .flex()
                .items_center()
                .gap(p.px(6.0))
                .cursor_pointer()
                .child(div().flex_1().min_w(p.px(0.0)).text_size(p.text(12.6)).child(crate::text_field::field_text(&val, placeholder, active, 14.0, p)))
                .when(!val.is_empty() && !st.is_cleared(f), |el| {
                    el.child(
                        div()
                            .id(("tag-clr", idx))
                            .size(p.px(18.0))
                            .rounded(p.r(999.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(|s| s.bg(p.active_glass))
                            .child(icon_svg("x", 11.0 * p.m.zoom, p.muted))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.engine_ui.tag_inspector.clear_field(f);
                                this.invalidate(Dirty::Layer(LayerKind::Drawers), cx);
                            })),
                    )
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.engine_ui.tag_inspector.focus = Some(InspectorFocus::Core(f));
                    this.invalidate(Dirty::Layer(LayerKind::Drawers), cx);
                })),
        )
        .into_any_element()
}
