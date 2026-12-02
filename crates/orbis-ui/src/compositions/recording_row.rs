use super::logic::Recording;
use crate::assets::icon_svg;
use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::tooltip::IconTip;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, div, prelude::*,
};
use orbis_types::classical_view::WorkRow;
use orbis_types::{Track, format_clock};

#[allow(clippy::too_many_arguments)]
pub(super) fn render_recording_header(
    app: &OrbisApp,
    tracks: &[Track],
    g: &WorkRow,
    rec: &Recording,
    ri: usize,
    is_ref: bool,
    p: Palette,
    cx: &mut Context<'_, OrbisApp>,
) -> AnyElement {
    let loc = app.session.locale;
    let ids: Vec<String> = rec.track_indices.iter().filter_map(|&i| tracks.get(i).map(|t| t.id.clone())).collect();
    let (mv_n, label) = (rec.track_indices.len().to_string(), format!("{} — {}", g.title, rec.performer));
    let (wk, rk) = (g.key.clone(), rec.key.clone());
    div()
        .id(SharedString::from(format!("compo-rec-{}-{ri}", g.key)))
        .group("compo-rec")
        .mt(p.px(if ri == 0 { 2.0 } else { 10.0 }))
        .py(p.px(6.0))
        .px(p.px(8.0))
        .rounded(p.r(8.0))
        .bg(p.canvas)
        .flex()
        .items_center()
        .gap(p.px(10.0))
        .cursor_pointer()
        .hover(|s| s.bg(p.active_glass))
        .child(icon_svg("play-fill", 11.0 * p.m.zoom, p.accent))
        .when(is_ref, |el| {
            el.child(
                div()
                    .px(p.px(7.0))
                    .py(p.px(1.5))
                    .rounded(p.r(999.0))
                    .bg(p.badge_bg)
                    .border(p.bw())
                    .border_color(p.badge_border)
                    .text_size(p.text(10.4))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.accent)
                    .child(t(loc, "compositions.reference")),
            )
        })
        .child(div().flex_1().min_w(p.px(0.0)).text_size(p.text(12.6)).font_weight(FontWeight::MEDIUM).text_color(p.ink).truncate().child(match rec.year {
            Some(y) => format!("{} · {} · {y}", rec.performer, rec.album),
            None => format!("{} · {}", rec.performer, rec.album),
        }))
        .child(div().text_size(p.text(11.2)).text_color(p.muted).child(tf(loc, "compositions.movements_count", &[("n", &mv_n)])))
        .child(div().w(p.px(46.0)).text_size(p.text(11.2)).text_color(p.muted).child(format_clock(rec.duration)))
        .child(
            div()
                .id(SharedString::from(format!("compo-pin-{}-{ri}", g.key)))
                .icon_tip(t(loc, if is_ref { "compositions.unpin_reference" } else { "compositions.pin_reference" }), p)
                .size(p.px(24.0))
                .rounded(p.r(999.0))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .opacity(if is_ref { 1.0 } else { 0.0 })
                .group_hover("compo-rec", |s| s.opacity(1.0))
                .hover(|s| s.bg(p.active_glass))
                .child(icon_svg(if is_ref { "star-fill" } else { "star" }, 13.0 * p.m.zoom, if is_ref { p.accent } else { p.muted }))
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    let refs = &mut this.session.reference_recordings;
                    if refs.get(&wk) == Some(&rk) {
                        refs.remove(&wk);
                    } else {
                        refs.insert(wk.clone(), rk.clone());
                    }
                    this.persist();
                    this.invalidate_each([crate::region_views::Dirty::Library, crate::region_views::Dirty::stage_page()], cx);
                })),
        )
        .on_click(cx.listener(move |this, _, _, cx| {
            this.start_queue(ids.clone(), 0, label.clone(), None);
            this.invalidate(crate::region_views::Dirty::Queue, cx);
        }))
        .into_any_element()
}
