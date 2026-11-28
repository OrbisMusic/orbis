use crate::i18n;
use crate::library_logic::track_matches_query;
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::track_list::render_track_row;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div,
};
use orbis_types::SearchHitKind;

/// Live Tantivy hits, or a local fuzzy track filter when no hits / slash mode.
pub(super) fn render_result_rows(
    q: &str,
    is_slash: bool,
    app: &OrbisApp,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> Vec<AnyElement> {
    let loc = app.session.locale;
    let mut rows: Vec<AnyElement> = Vec::new();
    if !is_slash && !app.engine_ui.search_hits.is_empty() {
        for (i, hit) in app.engine_ui.search_hits.iter().take(8).enumerate() {
            let badge = match hit.kind {
                SearchHitKind::Track => i18n::t(loc, "cmdk.badge_track"),
                SearchHitKind::Album => i18n::t(loc, "cmdk.badge_album"),
                SearchHitKind::Artist => i18n::t(loc, "cmdk.badge_artist"),
                SearchHitKind::Work => i18n::t(loc, "cmdk.badge_work"),
                SearchHitKind::Credit => i18n::t(loc, "cmdk.badge_credit"),
            };
            let hit_id = hit.id.clone();
            rows.push(
                div()
                    .id(SharedString::from(format!("tantivy-hit-{i}")))
                    .w_full()
                    .px(p.px(10.0))
                    .py(p.px(8.0))
                    .rounded(p.r(8.0))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(p.px(10.0))
                    .cursor_pointer()
                    .hover(|s| s.bg(p.active_bg))
                    .child(
                        div()
                            .flex_1()
                            .min_w(p.px(0.0))
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .text_size(p.text(13.2))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(p.ink)
                                    .truncate()
                                    .child(hit.title.clone()),
                            )
                            .child(
                                div()
                                    .text_size(p.text(11.4))
                                    .text_color(p.muted)
                                    .truncate()
                                    .child(hit.subtitle.clone()),
                            ),
                    )
                    .child(
                        div()
                            .px(p.px(7.0))
                            .py(p.px(2.0))
                            .rounded(p.r(999.0))
                            .bg(p.badge_bg)
                            .text_size(p.text(10.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.accent)
                            .child(badge),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.close_modal();
                        this.start_track_from_shelf(&hit_id);
                        cx.notify();
                    }))
                    .into_any_element(),
            );
        }
    } else {
        for t in app
            .tracks
            .iter()
            .filter(|t| q.is_empty() || track_matches_query(t, &q))
            .take(8)
        {
            rows.push(render_track_row(
                t,
                &format!("srch-{}", t.id),
                None,
                false,
                false,
                p,
                cx,
            ));
        }
    }
    rows
}
