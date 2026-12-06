use super::{InspectorTab, TagInspectorState};
use crate::assets::icon_svg;
use crate::i18n::{t, tf};
use crate::region_views::Dirty;
use crate::render_counters::LayerKind;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div, prelude::*};

pub(super) fn render_drawer_header(st: &TagInspectorState, loc: orbis_types::LocaleId, p: Palette, cx: &mut Context<'_, OrbisApp>) -> gpui::Div {
    let count_badge = st.summary.as_ref().map(|s| {
        let mut msg = tf(loc, "modal.tracks_count", &[("n", &s.track_count.to_string())]);
        if !s.readonly_reasons.is_empty() {
            let ro: u64 = s.readonly_reasons.iter().map(|(_, n)| *n).sum();
            msg = format!("{msg} · {} ro", ro);
        }
        msg
    });
    div()
        .px(p.px(16.0))
        .py(p.px(12.0))
        .border_b(p.bw())
        .border_color(p.edge)
        .flex()
        .items_center()
        .gap(p.px(8.0))
        .child(icon_svg("tag", 15.0 * p.m.zoom, p.accent))
        .child(
            div()
                .flex_1()
                .min_w(p.px(0.0))
                .flex()
                .flex_col()
                .gap(p.px(2.0))
                .child(div().text_size(p.text(13.8)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).truncate().child(st.target_label.clone()))
                .when_some(count_badge, |el, badge| el.child(div().text_size(p.text(11.0)).text_color(p.muted).child(badge))),
        )
        .child(hdr_icon("tag-insp-expand", "maximize-2", st.expanded, p).on_click(cx.listener(|this, _, _, cx| {
            this.engine_ui.tag_inspector.expanded = !this.engine_ui.tag_inspector.expanded;
            this.invalidate(Dirty::Layer(LayerKind::Drawers), cx);
        })))
        .child(hdr_icon("tag-insp-close", "x", false, p).on_click(cx.listener(|this, _, _, cx| {
            this.close_tag_inspector();
            this.invalidate_each([Dirty::Layer(LayerKind::Drawers), Dirty::Pages], cx);
        })))
}

pub(super) fn render_drawer_banners(st: &TagInspectorState, loc: orbis_types::LocaleId, p: Palette, cx: &mut Context<'_, OrbisApp>) -> Vec<AnyElement> {
    let mut out = Vec::new();
    if let Some((samp, tot)) = st.summary.as_ref().and_then(|s| s.sampled_files) {
        out.push(
            div()
                .mx(p.px(16.0))
                .mt(p.px(8.0))
                .px(p.px(10.0))
                .py(p.px(6.0))
                .rounded(p.r(7.0))
                .bg(p.active_bg)
                .text_size(p.text(11.2))
                .text_color(p.muted)
                .child(tf(loc, "tags.sampled_note", &[("n", &samp.to_string()), ("total", &tot.to_string())]))
                .into_any_element(),
        );
    }
    if let Some((_, done, total, failed)) = st.active_job {
        out.push(
            div()
                .mx(p.px(16.0))
                .mt(p.px(8.0))
                .px(p.px(10.0))
                .py(p.px(7.0))
                .rounded(p.r(8.0))
                .bg(p.active_glass)
                .flex()
                .items_center()
                .justify_between()
                .gap(p.px(8.0))
                .child(div().text_size(p.text(11.8)).text_color(p.ink).child(format!("{done}/{total} ({failed} failed)")))
                .child(
                    div()
                        .id("tag-job-cancel")
                        .px(p.px(8.0))
                        .py(p.px(4.0))
                        .rounded(p.r(6.0))
                        .cursor_pointer()
                        .hover(|s| s.bg(p.active_bg))
                        .text_size(p.text(11.4))
                        .text_color(p.accent)
                        .child(t(loc, "common.cancel"))
                        .on_click(cx.listener(|this, _, _, _| this.cancel_tag_inspector_job())),
                )
                .into_any_element(),
        );
    } else if let Some(u) = st.latest_undo.as_ref() {
        out.push(
            div()
                .mx(p.px(16.0))
                .mt(p.px(8.0))
                .px(p.px(10.0))
                .py(p.px(6.0))
                .rounded(p.r(8.0))
                .bg(p.canvas)
                .border(p.bw())
                .border_color(p.edge)
                .flex()
                .items_center()
                .justify_between()
                .gap(p.px(8.0))
                .child(div().flex_1().min_w(p.px(0.0)).truncate().text_size(p.text(11.4)).text_color(p.subtle).child(u.label.clone()))
                .child(
                    div()
                        .id("tag-insp-undo")
                        .flex()
                        .items_center()
                        .gap(p.px(4.0))
                        .px(p.px(8.0))
                        .py(p.px(3.0))
                        .rounded(p.r(6.0))
                        .cursor_pointer()
                        .hover(|s| s.bg(p.active_glass))
                        .child(icon_svg("undo-2", 12.0 * p.m.zoom, p.accent))
                        .child(div().text_size(p.text(11.4)).font_weight(FontWeight::MEDIUM).text_color(p.accent).child(t(loc, "tags.undo_btn")))
                        .on_click(cx.listener(|this, _, _, cx| this.undo_tag_inspector(cx))),
                )
                .into_any_element(),
        );
    }
    out
}

pub(super) fn render_drawer_footer(
    st: &TagInspectorState,
    can_preview: bool,
    can_apply: bool,
    loc: orbis_types::LocaleId,
    p: Palette,
    cx: &mut Context<'_, OrbisApp>,
) -> gpui::Div {
    let show_apply = !matches!(st.tab, InspectorTab::Online);
    div()
        .px(p.px(16.0))
        .py(p.px(12.0))
        .border_t(p.bw())
        .border_color(p.edge)
        .flex()
        .items_center()
        .justify_between()
        .gap(p.px(8.0))
        .child(
            div()
                .id("tag-insp-discard")
                .px(p.px(10.0))
                .py(p.px(7.0))
                .rounded(p.r(8.0))
                .cursor_pointer()
                .hover(|s| s.bg(p.active_glass))
                .text_size(p.text(12.0))
                .text_color(p.muted)
                .child(t(loc, "tags.discard_btn"))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.engine_ui.tag_inspector.discard_edits();
                    this.invalidate(Dirty::Layer(LayerKind::Drawers), cx);
                })),
        )
        .when(show_apply, |el| {
            el.child(
                div()
                    .flex()
                    .items_center()
                    .gap(p.px(8.0))
                    .child(footer_btn("tag-insp-preview", t(loc, "tags.preview_btn"), false, can_preview, p).on_click(cx.listener(|this, _, _, cx| {
                        this.preview_tag_inspector(cx);
                    })))
                    .child(footer_btn("tag-insp-apply", t(loc, "tags.apply_btn"), true, can_apply, p).on_click(cx.listener(|this, _, _, cx| {
                        this.apply_tag_inspector(cx);
                    }))),
            )
        })
}

fn hdr_icon(id: &'static str, ico: &'static str, active: bool, p: Palette) -> gpui::Stateful<gpui::Div> {
    div().id(id).size(p.px(26.0)).rounded(p.r(999.0)).flex().items_center().justify_center().cursor_pointer().hover(|s| s.bg(p.active_glass)).child(icon_svg(
        ico,
        14.0 * p.m.zoom,
        if active { p.accent } else { p.muted },
    ))
}

pub(super) fn render_preview_diffs(st: &TagInspectorState, loc: orbis_types::LocaleId, p: Palette) -> Option<AnyElement> {
    let prev = st.preview.as_ref()?;
    Some(
        div()
            .mt(p.px(10.0))
            .flex()
            .flex_col()
            .gap(p.px(5.0))
            .child(div().text_size(p.text(11.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(format!(
                "{} ({})",
                t(loc, "tags.diff_heading"),
                prev.affected_tracks
            )))
            .children(prev.diffs.iter().enumerate().map(|(i, d)| {
                div()
                    .id(("tag-insp-diff", i))
                    .px(p.px(8.0))
                    .py(p.px(5.0))
                    .rounded(p.r(6.0))
                    .bg(p.canvas)
                    .border(p.bw())
                    .border_color(p.edge)
                    .flex()
                    .items_center()
                    .gap(p.px(6.0))
                    .child(div().text_size(p.text(10.6)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child(d.field.to_uppercase()))
                    .child(div().flex_1().min_w(p.px(0.0)).text_size(p.text(11.5)).text_color(p.ink).truncate().child(format!("{} -> {}", d.before, d.after)))
            }))
            .when(prev.truncated, |el| el.child(div().text_size(p.text(11.0)).text_color(p.muted).child(t(loc, "tags.preview_truncated"))))
            .into_any_element(),
    )
}

fn footer_btn(id: &'static str, label: &'static str, primary: bool, enabled: bool, p: Palette) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .h(p.px(32.0))
        .px(p.px(14.0))
        .rounded(p.r(999.0))
        .flex()
        .items_center()
        .cursor_pointer()
        .when(!enabled, |d| d.opacity(0.45))
        .when(primary, |d| d.bg(p.primary_btn).text_color(p.primary_ink))
        .when(!primary, |d| d.border(p.bw()).border_color(p.edge).text_color(p.ink))
        .text_size(p.text(12.2))
        .font_weight(if primary { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
        .child(label)
}
