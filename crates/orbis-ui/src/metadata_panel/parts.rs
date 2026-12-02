use super::chips::fact_cell;
use super::*;

pub(super) fn specs(m: &AlbumMetadata, loc: orbis_types::LocaleId, p: Palette) -> Vec<AnyElement> {
    let mut specs: Vec<AnyElement> = Vec::new();
    if let Some(v) = m.release_date.as_deref().filter(|s| !s.trim().is_empty()) {
        specs.push(fact_cell(t(loc, "meta.released"), v.to_string(), m.source_of("release_date"), loc, p));
    }
    if let Some(v) = m.record_label.as_deref().filter(|s| !s.trim().is_empty()) {
        specs.push(fact_cell(t(loc, "meta.record_label"), v.to_string(), m.source_of("record_label"), loc, p));
    }
    if let Some(v) = m.catalog_number.as_deref().filter(|s| !s.trim().is_empty()) {
        specs.push(fact_cell(t(loc, "meta.catalog_no"), v.to_string(), m.source_of("catalog_number"), loc, p));
    }
    if let Some(v) = m.country.as_deref().filter(|s| !s.trim().is_empty()) {
        specs.push(fact_cell(t(loc, "meta.country"), v.to_string(), m.source_of("country"), loc, p));
    }
    if let Some(v) = m.recording_studio.as_deref().filter(|s| !s.trim().is_empty()) {
        specs.push(fact_cell(t(loc, "meta.studio"), v.to_string(), m.source_of("recording_studio"), loc, p));
    }
    if let Some(v) = m.edition_notes.as_deref().filter(|s| !s.trim().is_empty()) {
        specs.push(meta_stat_cell(t(loc, "meta.edition"), v.to_string(), 148.0, p));
    }
    if let Some(v) = m.release_type.as_deref().filter(|s| !s.trim().is_empty()) {
        specs.push(fact_cell(t(loc, "meta.type"), v.to_string(), m.source_of("release_type"), loc, p));
    }
    if let Some(v) = m.recording_period.as_deref().filter(|s| !s.trim().is_empty()) {
        specs.push(fact_cell(t(loc, "meta.recorded"), v.to_string(), m.source_of("recording_period"), loc, p));
    }
    if let Some(n) = m.total_tracks {
        let discs = m.total_discs.filter(|&d| d > 1).map(|d| format!(" · {}", tf(loc, "meta.discs", &[("n", &d.to_string())]))).unwrap_or_default();
        specs.push(fact_cell(t(loc, "meta.tracks"), format!("{n}{discs}"), m.source_of("total_tracks"), loc, p));
    }
    if let Some(v) = m.barcode.as_deref().filter(|s| !s.trim().is_empty()) {
        specs.push(fact_cell(t(loc, "meta.barcode"), v.to_string(), m.source_of("barcode"), loc, p));
    }
    if let Some(v) = m.copyright.as_deref().filter(|s| !s.trim().is_empty()) {
        specs.push(fact_cell(t(loc, "meta.copyright"), v.to_string(), m.source_of("copyright"), loc, p));
    }
    specs
}

pub(super) fn tag_chips(m: &AlbumMetadata, p: Palette) -> Vec<AnyElement> {
    let mut tag_chips: Vec<AnyElement> = Vec::new();
    for g in &m.genres {
        tag_chips.push(meta_chip(g.clone(), true, p));
    }
    for s in &m.styles {
        tag_chips.push(meta_chip(s.clone(), false, p));
    }
    for mood in &m.moods {
        tag_chips.push(meta_chip(mood.clone(), false, p));
    }
    for a in m.awards.iter().chain(&m.chart_peaks) {
        tag_chips.push(meta_chip(a.clone(), true, p));
    }
    tag_chips
}

pub(super) fn credits(m: &AlbumMetadata, loc: orbis_types::LocaleId, p: Palette, cx: &mut Context<'_, OrbisApp>) -> Vec<AnyElement> {
    let mut credits: Vec<AnyElement> = Vec::new();
    for prod in &m.producers {
        credits.push(meta_credit_pill(credits.len(), t(loc, "meta.role_producer"), prod, None, p, cx));
    }
    for eng in &m.engineers {
        credits.push(meta_credit_pill(credits.len(), t(loc, "meta.role_engineer"), eng, None, p, cx));
    }
    for per in &m.personnel {
        credits.push(meta_credit_pill(credits.len(), &per.role.to_uppercase(), &per.name, per.instrument.as_deref(), p, cx));
    }
    credits
}

pub(super) fn tracklist(m: &AlbumMetadata, loc: orbis_types::LocaleId, p: Palette) -> Vec<AnyElement> {
    let multi_disc = m.tracklist.iter().any(|e| e.disc_number.is_some_and(|d| d > 1));
    m.tracklist
        .iter()
        .enumerate()
        .map(|(i, e)| {
            let n = e.track_number.map_or_else(|| (i + 1).to_string(), |n| n.to_string());
            let pos = match e.disc_number {
                Some(d) if multi_disc => format!("{d}-{n}"),
                _ => n,
            };
            let owned = !e.track_id.is_empty();
            div()
                .w_full()
                .min_w(p.px(0.0))
                .flex()
                .items_center()
                .gap(p.px(10.0))
                .py(p.px(3.0))
                .child(div().w(p.px(34.0)).flex_shrink_0().text_size(p.text(11.6)).text_color(p.muted).child(pos))
                .child(div().flex_1().min_w(p.px(0.0)).text_size(p.text(12.4)).text_color(if owned { p.ink } else { p.muted }).child(e.title.clone()))
                .when(owned, |el| {
                    el.child(
                        div().flex_shrink_0().text_size(p.text(10.4)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child(t(loc, "meta.in_library")),
                    )
                })
                .into_any_element()
        })
        .collect()
}

pub(super) fn highlights(m: &AlbumMetadata, p: Palette) -> Vec<AnyElement> {
    m.highlights
        .iter()
        .map(|h| {
            div()
                .w_full()
                .min_w(p.px(0.0))
                .flex()
                .items_start()
                .gap(p.px(8.0))
                .child(div().mt(p.px(6.0)).size(p.px(5.0)).rounded(p.r(999.0)).bg(p.accent).flex_shrink_0())
                .child(div().flex_1().min_w(p.px(0.0)).text_size(p.text(12.6)).line_height(p.px(18.5)).text_color(p.subtle).child(h.clone()))
                .into_any_element()
        })
        .collect()
}

pub(super) fn similar(m: &AlbumMetadata, p: Palette, cx: &mut Context<'_, OrbisApp>) -> Vec<AnyElement> {
    m.similar_artists
        .iter()
        .enumerate()
        .map(|(i, artist)| {
            let q = artist.clone();
            div()
                .id(("alb-sim-art", i))
                .flex_shrink_0()
                .max_w_full()
                .truncate()
                .px(p.px(10.0))
                .py(p.px(4.5))
                .rounded(p.r(999.0))
                .bg(p.canvas)
                .border(p.bw())
                .border_color(p.edge)
                .text_size(p.text(11.6))
                .text_color(p.ink)
                .cursor_pointer()
                .hover(|s| s.border_color(p.accent).bg(p.active_glass))
                .child(artist.clone())
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.open_search(Some(q.clone()), cx);
                    this.invalidate_each([crate::region_views::Dirty::Nav, crate::region_views::Dirty::Layer(crate::render_counters::LayerKind::Modal)], cx);
                }))
                .into_any_element()
        })
        .collect()
}
