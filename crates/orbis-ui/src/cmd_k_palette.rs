mod ai_card;
mod ai_panel;
mod commands;
mod slash_hints;

use crate::assets::icon_svg;
use crate::i18n;
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::track_list::render_track_row;
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba, SharedString, StatefulInteractiveElement, Styled, div};
use orbis_types::SearchHitKind;

/// 3-Tier `Cmd+K` Sonic Assistant + live `Tantivy` fuzzy search + isolated Voice PTT palette.
pub fn render_cmd_k_body(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> (String, AnyElement) {
    let q = app.input_text.trim().to_lowercase();
    let loc = app.session.locale;
    let is_slash = q.starts_with('/');

    let mut rows: Vec<AnyElement> = Vec::new();
    if is_slash {
        rows = slash_hints::render_slash_suggestions(&q, p, cx);
    } else if !app.engine_ui.search_hits.is_empty() {
        // Track and credit hits share the library track row, one row per track; other kinds keep a plain row.
        let mut seen = std::collections::HashSet::new();
        for (i, hit) in app.engine_ui.search_hits.iter().enumerate() {
            if rows.len() == 8 {
                break;
            }
            if matches!(hit.kind, SearchHitKind::Track | SearchHitKind::Credit) {
                if let Some(t) = app.track_by_id(&hit.id).filter(|t| seen.insert(t.id.clone())) {
                    rows.push(render_track_row(app, t, &format!("srch-{}", t.id), None, false, p, cx));
                }
                continue;
            }
            let badge = match hit.kind {
                SearchHitKind::Album => i18n::t(loc, "cmdk.badge_album"),
                SearchHitKind::Artist => i18n::t(loc, "cmdk.badge_artist"),
                _ => i18n::t(loc, "cmdk.badge_work"),
            };
            let hit_c = hit.clone();
            rows.push(
                div()
                    .id(SharedString::from(format!("tantivy-hit-{i}")))
                    .w_full()
                    .min_h(p.px(62.0))
                    .px(p.px(8.0))
                    .py(p.px(8.0))
                    .border_b(p.bw())
                    .border_color(p.row_border)
                    .flex()
                    .items_center()
                    .gap(p.px(12.0))
                    .cursor_pointer()
                    .hover(|s| s.bg(Rgba { a: 0.08, ..p.accent }))
                    .child(div().size(p.px(44.0)).rounded(p.r(8.0)).bg(p.active_glass).flex_shrink_0().flex().items_center().justify_center().child(icon_svg(
                        "composition",
                        18.0 * p.m.zoom,
                        p.accent,
                    )))
                    .child(
                        div()
                            .flex_1()
                            .min_w(p.px(0.0))
                            .flex()
                            .flex_col()
                            .gap(p.px(2.0))
                            .child(div().text_size(p.text(13.8)).font_weight(FontWeight::MEDIUM).text_color(p.ink).truncate().child(hit.title.clone()))
                            .child(div().text_size(p.text(12.0)).text_color(p.muted).truncate().child(hit.subtitle.clone())),
                    )
                    .child(
                        div()
                            .px(p.px(8.0))
                            .py(p.px(2.5))
                            .rounded(p.r(999.0))
                            .bg(p.badge_bg)
                            .border(p.bw())
                            .border_color(p.badge_border)
                            .text_size(p.text(10.8))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.accent)
                            .child(badge),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.close_modal();
                        this.open_search_hit(&hit_c);
                        this.invalidate_each(crate::region_views::Dirty::modal(), cx);
                        this.invalidate(crate::region_views::Dirty::Nav, cx);
                    }))
                    .into_any_element(),
            );
        }
    } else if q.is_empty() {
        // A typed query waits for search hits; an empty one shows the first page of the Tracks listing.
        for n in 0..8 {
            if let Some(t) = app.pages.tracks.row(n) {
                rows.push(render_track_row(app, t, &format!("srch-{}", t.id), None, false, p, cx));
            }
        }
        crate::library_view::after_render(cx, |pages, cx| pages.tracks.want(0..8, cx));
    }

    let body = ai_panel::render_cmd_k_panel(app, rows, p, cx);
    (i18n::t(loc, "cmdk.title").into(), body)
}

/// "Full Search" link for the Cmd+K modal header, next to the close button.
pub fn render_full_search_btn(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    div()
        .id("cmdk-full-search")
        .h(p.px(30.0))
        .px(p.px(10.0))
        .rounded(p.r(999.0))
        .bg(p.canvas)
        .border(p.bw())
        .border_color(p.edge)
        .flex()
        .items_center()
        .gap(p.px(5.0))
        .cursor_pointer()
        .hover(|s| s.border_color(p.accent).bg(p.active_glass))
        .child(icon_svg("cloud", 12.5 * p.m.zoom, p.accent))
        .child(div().text_size(p.text(11.4)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(i18n::t(loc, "cmdk.open_full_search")))
        .on_click(cx.listener(|this, _, _, cx| {
            let q = this.input_text.trim().to_string();
            let init = (!q.is_empty() && !q.starts_with('/')).then_some(q);
            this.open_search(init, cx);
            this.invalidate_each(crate::region_views::Dirty::modal(), cx);
            this.invalidate(crate::region_views::Dirty::Nav, cx);
        }))
        .into_any_element()
}
