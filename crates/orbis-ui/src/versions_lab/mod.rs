pub mod logic;
#[cfg(test)]
mod oracle_tests;
mod table;

use crate::assets::icon_svg;
use crate::i18n::{t, tf};
use crate::library_view::after_render;
use crate::region_views::Dirty;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div, prelude::*};
use logic::align_versions;
use orbis_types::{OrbisCommand, Track, format_clock};
use std::collections::HashMap;
use table::render_versions_table;

pub(super) fn fmt_opt(v: Option<f32>, digits: usize) -> String {
    v.map_or_else(|| "—".to_string(), |x| format!("{x:.digits$}"))
}

/// Versions lab: every edition of one album side by side (dynamic range, loudness, peak) with
/// song-by-song rows. Clicking a cell plays that edition's take, jumping to the same moment when
/// another edition of the same song is playing, so masters can be compared A/B.
pub fn render_versions_lab_body(app: &OrbisApp, cluster_key: &str, p: Palette, cx: &mut Context<'_, OrbisApp>) -> (String, AnyElement) {
    let loc = app.session.locale;
    let title = t(loc, "versions.title").to_string();
    // Nothing until the core answers, so "needs two editions" never flashes.
    let Some(editions) = app.engine_ui.ipc_cache.borrow_mut().album_editions(&app.audio, cluster_key) else {
        return (title, div().into_any_element());
    };
    if editions.len() < 2 {
        return (title, div().text_size(p.text(12.6)).text_color(p.muted).child(t(loc, "versions.need_two")).into_any_element());
    }

    // Each edition's tracks in library (album page) order, as positions into `track_ids` / `track_stats`; the albums are read
    // from the catalog, and the lab stays empty until all have landed.
    let keys: Vec<String> = editions.iter().map(|e| e.cluster_key.clone()).collect();
    after_render(cx, move |pages, cx| keys.iter().for_each(|k| pages.album_orders.want(k, cx)));
    let Some(albums) = editions.iter().map(|e| app.pages.album_orders.get(&e.cluster_key)).collect::<Option<Vec<_>>>() else {
        return (title, div().into_any_element());
    };
    // Per edition: track id -> (position in the album page, row).
    let lib: Vec<HashMap<&str, (usize, &Track)>> = albums.iter().map(|a| a.iter().enumerate().map(|(i, t)| (t.id.as_str(), (i, t))).collect()).collect();
    let orders: Vec<Vec<usize>> = editions
        .iter()
        .zip(&lib)
        .map(|(ed, pos)| {
            let mut v: Vec<usize> = (0..ed.track_ids.len()).filter(|&i| pos.contains_key(ed.track_ids[i].as_str())).collect();
            v.sort_by_key(|&i| pos[ed.track_ids[i].as_str()].0);
            v
        })
        .collect();
    let ordered_ids: Vec<Vec<String>> = editions.iter().zip(&orders).map(|(ed, o)| o.iter().map(|&i| ed.track_ids[i].clone()).collect()).collect();
    let titles: Vec<Vec<&str>> =
        ordered_ids.iter().zip(&lib).map(|(ids, pos)| ids.iter().filter_map(|id| pos.get(id.as_str()).map(|r| r.1.title.as_str())).collect()).collect();
    let rows = align_versions(&titles);

    let most_dynamic = editions.iter().enumerate().filter_map(|(i, e)| e.avg_dr.map(|d| (i, d))).max_by(|a, b| a.1.total_cmp(&b.1)).map(|x| x.0);
    let lufs: Vec<f32> = editions.iter().filter_map(|e| e.avg_lufs).collect();
    let loud_gap = (lufs.len() >= 2).then(|| lufs.iter().copied().fold(f32::MIN, f32::max) - lufs.iter().copied().fold(f32::MAX, f32::min));
    let any_vinyl = editions.iter().any(|e| {
        let l = e.edition_label.to_lowercase();
        l.contains("vinyl") || l.contains("lp") || l.contains("needle")
    });
    let unanalyzed = editions.iter().any(|e| e.avg_dr.is_none());
    let cur_id = app.current_track().map(|t| t.id.clone());

    let cards: Vec<AnyElement> = editions
        .iter()
        .enumerate()
        .map(|(e, ed)| {
            let dur: f64 = ordered_ids[e].iter().filter_map(|id| lib[e].get(id.as_str())).map(|r| r.1.duration).sum();
            let peak = ed.track_stats.iter().filter_map(|s| s.true_peak_dbtp).reduce(f32::max);
            let (n, ids, ck, lbl) = (ordered_ids[e].len().to_string(), ordered_ids[e].clone(), ed.cluster_key.clone(), ed.edition_label.clone());
            let source = format!("{} · {}", ed.album_title, ed.edition_label);
            div()
                .w(p.px(230.0))
                .flex_shrink_0()
                .p(p.px(12.0))
                .rounded(p.r(10.0))
                .bg(p.card)
                .border(p.bw())
                .border_color(if most_dynamic == Some(e) { p.accent } else { p.edge })
                .flex()
                .flex_col()
                .gap(p.px(5.0))
                .child(div().text_size(p.text(10.6)).font_weight(FontWeight::BOLD).text_color(p.accent).child(format!("V{}", e + 1)))
                .child(div().text_size(p.text(13.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).line_clamp(2).child(ed.edition_label.clone()))
                .child(div().text_size(p.text(11.4)).text_color(p.muted).child(format!(
                    "{} · {}",
                    tf(loc, "modal.tracks_count", &[("n", &n)]),
                    format_clock(dur)
                )))
                .child(div().text_size(p.text(11.8)).text_color(p.ink).child(format!(
                    "DR {} · {} LUFS · {} dBTP",
                    fmt_opt(ed.avg_dr, 1),
                    fmt_opt(ed.avg_lufs, 1),
                    fmt_opt(peak, 1)
                )))
                .when(most_dynamic == Some(e), |el| {
                    el.child(div().text_size(p.text(10.8)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child(t(loc, "versions.most_dynamic")))
                })
                .child(
                    div()
                        .mt(p.px(4.0))
                        .flex()
                        .gap(p.px(6.0))
                        .child(
                            div()
                                .id(("ver-play", e))
                                .h(p.px(26.0))
                                .px(p.px(10.0))
                                .rounded(p.r(999.0))
                                .bg(p.primary_btn)
                                .text_color(p.primary_ink)
                                .flex()
                                .items_center()
                                .gap(p.px(5.0))
                                .cursor_pointer()
                                .child(icon_svg("play-fill", 10.0 * p.m.zoom, p.primary_ink))
                                .child(div().text_size(p.text(11.2)).child(t(loc, "hero.play")))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.start_queue(ids.clone(), 0, source.clone(), None);
                                    this.invalidate(Dirty::Queue, cx);
                                })),
                        )
                        .child(
                            div()
                                .id(("ver-pref", e))
                                .h(p.px(26.0))
                                .px(p.px(10.0))
                                .rounded(p.r(999.0))
                                .border(p.bw())
                                .border_color(if ed.preferred { p.accent } else { p.edge })
                                .flex()
                                .items_center()
                                .cursor_pointer()
                                .text_size(p.text(11.2))
                                .text_color(if ed.preferred { p.accent } else { p.ink })
                                .child(t(loc, if ed.preferred { "versions.preferred" } else { "versions.set_preferred" }))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.audio.dispatch(OrbisCommand::SwitchEdition { cluster_key: ck.clone(), edition_label: lbl.clone() });
                                    this.engine_ui.ipc_cache.borrow_mut().album_editions = None;
                                    this.invalidate(Dirty::Library, cx);
                                })),
                        ),
                )
                .into_any_element()
        })
        .collect();

    let mut notes: Vec<String> = Vec::new();
    if let Some(gap) = loud_gap
        && gap >= 1.0
    {
        notes.push(tf(loc, "versions.loudness_gap", &[("lu", &format!("{gap:.1}"))]));
    }
    if any_vinyl {
        notes.push(t(loc, "versions.vinyl_note").to_string());
    }
    if unanalyzed {
        notes.push(t(loc, "versions.unanalyzed").to_string());
    }

    let body = div()
        .w_full()
        .flex()
        .flex_col()
        .gap(p.px(14.0))
        .child(div().text_size(p.text(12.2)).text_color(p.muted).child(t(loc, "versions.intro")))
        .child(div().id("ver-cards").flex().gap(p.px(10.0)).overflow_x_scroll().children(cards))
        .children(notes.into_iter().map(|n| {
            div()
                .px(p.px(10.0))
                .py(p.px(7.0))
                .rounded(p.r(8.0))
                .bg(p.canvas)
                .border(p.bw())
                .border_color(p.edge)
                .text_size(p.text(11.6))
                .text_color(p.ink)
                .child(n)
                .into_any_element()
        }))
        .child(render_versions_table(&editions, &orders, &ordered_ids, &rows, cur_id.as_deref(), loc, p, cx))
        .into_any_element();
    (title, body)
}
