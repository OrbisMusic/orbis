use super::chips::{section_title, source_chip};
use super::header::dossier_header;
use super::parts::{credits, highlights, similar, specs, tag_chips, tracklist};
use super::*;

/// Renders the rich AI-generated Album Metadata Dossier card inside Album Detail.
pub fn render_album_metadata_section(app: &OrbisApp, cluster_key: &str, p: Palette, cx: &mut Context<'_, OrbisApp>) -> Option<AnyElement> {
    let busy = app.engine_ui.meta.busy_albums.contains(cluster_key);
    let meta = app.engine_ui.meta.album_meta.get(cluster_key);
    if !busy && meta.is_none() {
        return None;
    }
    let anim_secs = app.engine_ui.anim_epoch.elapsed().as_secs_f32();
    let ck_regen = cluster_key.to_string();
    let loc = app.session.locale;

    if let Some(m) = meta {
        return Some(render_dossier_card(m, busy, app.is_ai_configured(), ck_regen, loc, p, cx));
    }

    Some(
        div()
            .w_full()
            .min_w(p.px(0.0))
            .p(p.px(16.0))
            .rounded(p.r(12.0))
            .bg(p.card)
            .border(p.bw())
            .border_color(p.accent)
            .flex()
            .items_center()
            .gap(p.px(10.0))
            .child(div().flex_shrink_0().child(render_spinner(15.0, anim_secs, Rgba { a: 0.25, ..p.accent }, p.accent)))
            .child(
                div()
                    .flex_1()
                    .min_w(p.px(0.0))
                    .text_size(p.text(13.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.ink)
                    .child(t(loc, "meta.generating_album")),
            )
            .into_any_element(),
    )
}

fn render_dossier_card(
    m: &AlbumMetadata,
    busy: bool,
    ai_ready: bool,
    ck_regen: String,
    loc: orbis_types::LocaleId,
    p: Palette,
    cx: &mut Context<'_, OrbisApp>,
) -> AnyElement {
    let ck_pick = ck_regen.clone();
    let header = dossier_header(m, busy, ai_ready, ck_pick, ck_regen, loc, p, cx);
    let specs = specs(m, loc, p);
    let tag_chips = tag_chips(m, p);
    // Awards and chart peaks are the facts most often guessed: say so when no catalog backs them.
    let awards_src = m.source_of("awards").or_else(|| m.source_of("chart_peaks")).filter(|_| !(m.awards.is_empty() && m.chart_peaks.is_empty()));
    let personnel_src = m.source_of("personnel").or_else(|| m.source_of("producers"));

    let credits = credits(m, loc, p, cx);
    let tracklist = tracklist(m, loc, p);
    let highlights = highlights(m, p);
    let similar = similar(m, p, cx);

    div()
        .w_full()
        .min_w(p.px(0.0))
        .overflow_hidden()
        .p(p.px(18.0))
        .rounded(p.r(14.0))
        .bg(p.card)
        .border(p.bw())
        .border_color(p.edge)
        .flex()
        .flex_col()
        .gap(p.px(14.0))
        .child(header)
        .when_some(m.canonical_title.clone().filter(|c| *c != m.album_title), |el, c| {
            el.child(div().w_full().min_w(p.px(0.0)).text_size(p.text(12.0)).text_color(p.subtle).child(tf(loc, "meta.official_title", &[("title", &c)])))
        })
        .when(!m.review_summary.trim().is_empty(), |el| {
            el.child(div().w_full().min_w(p.px(0.0)).text_size(p.text(13.2)).line_height(p.px(20.5)).text_color(p.ink).child(m.review_summary.clone()))
        })
        .when_some(m.cultural_context.as_deref().filter(|s| !s.trim().is_empty()).map(str::to_string), |el, ctx| {
            el.child(
                div()
                    .w_full()
                    .min_w(p.px(0.0))
                    .p(p.px(12.0))
                    .rounded(p.r(10.0))
                    .bg(p.canvas)
                    .border(p.bw())
                    .border_color(p.edge)
                    .flex()
                    .flex_col()
                    .gap(p.px(4.0))
                    .child(div().text_size(p.text(10.4)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child(t(loc, "meta.context")))
                    .child(div().w_full().min_w(p.px(0.0)).text_size(p.text(12.4)).line_height(p.px(18.5)).text_color(p.subtle).child(ctx)),
            )
        })
        .when(!specs.is_empty(), |el| el.child(div().w_full().min_w(p.px(0.0)).flex().flex_wrap().gap(p.px(8.0)).children(specs)))
        .when(!tag_chips.is_empty(), |el| {
            el.child(
                div()
                    .w_full()
                    .min_w(p.px(0.0))
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(p.px(6.0))
                    .children(tag_chips)
                    .when_some(awards_src.map(str::to_string), |el, s| el.child(source_chip(&s, loc, p))),
            )
        })
        .when_some(m.production_notes.as_deref().filter(|s| !s.trim().is_empty()).map(str::to_string), |el, notes| {
            el.child(
                div()
                    .w_full()
                    .min_w(p.px(0.0))
                    .p(p.px(12.0))
                    .rounded(p.r(10.0))
                    .bg(p.canvas)
                    .border(p.bw())
                    .border_color(p.edge)
                    .flex()
                    .flex_col()
                    .gap(p.px(4.0))
                    .child(div().text_size(p.text(10.4)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child(t(loc, "meta.production")))
                    .child(div().w_full().min_w(p.px(0.0)).text_size(p.text(12.4)).line_height(p.px(18.5)).text_color(p.subtle).child(notes)),
            )
        })
        .when(!highlights.is_empty(), |el| {
            el.child(
                div()
                    .w_full()
                    .min_w(p.px(0.0))
                    .flex()
                    .flex_col()
                    .gap(p.px(6.0))
                    .child(div().text_size(p.text(10.6)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(t(loc, "meta.highlights")))
                    .children(highlights),
            )
        })
        .when(!tracklist.is_empty(), |el| {
            el.child(
                div()
                    .w_full()
                    .min_w(p.px(0.0))
                    .flex()
                    .flex_col()
                    .gap(p.px(4.0))
                    .child(div().text_size(p.text(10.6)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(t(loc, "meta.tracklist")))
                    .children(tracklist),
            )
        })
        .when(!credits.is_empty(), |el| {
            el.child(
                div()
                    .w_full()
                    .min_w(p.px(0.0))
                    .flex()
                    .flex_col()
                    .gap(p.px(7.0))
                    .child(section_title(t(loc, "meta.personnel"), personnel_src, loc, p))
                    .child(div().w_full().min_w(p.px(0.0)).flex().flex_wrap().gap(p.px(6.0)).children(credits)),
            )
        })
        .when(!similar.is_empty(), |el| {
            el.child(
                div()
                    .w_full()
                    .min_w(p.px(0.0))
                    .flex()
                    .flex_col()
                    .gap(p.px(7.0))
                    .child(div().text_size(p.text(10.6)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(t(loc, "meta.similar_artists")))
                    .child(div().w_full().min_w(p.px(0.0)).flex().flex_wrap().gap(p.px(6.0)).children(similar)),
            )
        })
        .into_any_element()
}
