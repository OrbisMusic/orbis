use crate::cover::{corner_mask, render_cover_fill};
use crate::theme::Palette;
use gpui::{AnyElement, FontWeight, IntoElement, ParentElement, Styled, div, prelude::*, rgba};
use orbis_types::Track;
pub(super) fn render_artwork_column(
    cur: &Track,
    meta: Option<&orbis_types::TrackMetadata>,
    wide: bool,
    p: Palette,
) -> AnyElement {
    let (z, r14) = (p.m.zoom, f32::from(p.r(14.0)));
    let art_sz = if wide { 240.0 } else { 112.0 };
    let mut badges: Vec<String> = vec![format!(
        "{} · {}-bit / {:.1} kHz",
        cur.format,
        cur.bit_depth,
        f64::from(cur.sample_rate) / 1000.0
    )];
    if let Some(m) = meta {
        if let Some(bpm) = m.bpm {
            badges.push(format!("{bpm:.0} BPM"));
        }
        if let Some(ref k) = m.musical_key
            && !k.is_empty()
        {
            badges.push(k.clone());
        }
        for mood in m.moods.iter().take(2) {
            badges.push(mood.clone());
        }
    }
    div()
        .when(wide, |el| {
            el.w(p.px(268.0))
                .flex_shrink_0()
                .flex()
                .flex_col()
                .items_start()
                .gap(p.px(14.0))
        })
        .when(!wide, |el| {
            el.w_full()
                .flex_shrink_0()
                .flex()
                .flex_row()
                .items_center()
                .gap(p.px(14.0))
        })
        .child(
            div()
                .relative()
                .size(p.px(art_sz))
                .rounded(p.r(14.0))
                .overflow_hidden()
                .bg(p.card)
                .shadow_lg()
                .flex_shrink_0()
                .child(render_cover_fill(
                    cur.cover_path.as_deref(),
                    &cur.id,
                    art_sz * 0.42 * z,
                    r14,
                ))
                .child(corner_mask(r14, p.canvas))
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded(p.r(14.0))
                        .border(p.bw())
                        .border_color(rgba(0xffffff22)),
                ),
        )
        .child(
            div()
                .flex_1()
                .min_w(p.px(0.0))
                .flex()
                .flex_col()
                .gap(p.px(5.0))
                .child(
                    div()
                        .text_size(p.text(if wide { 22.0 } else { 17.0 }))
                        .font_weight(FontWeight::BOLD)
                        .text_color(p.ink)
                        .truncate()
                        .child(cur.title.clone()),
                )
                .child(
                    div()
                        .text_size(p.text(13.8))
                        .text_color(p.subtle)
                        .truncate()
                        .child(format!("{} · {}", cur.artist, cur.album)),
                )
                .child(
                    div()
                        .mt(p.px(4.0))
                        .flex()
                        .flex_wrap()
                        .gap(p.px(5.0))
                        .children(badges.into_iter().map(|b| {
                            div()
                                .px(p.px(8.0))
                                .py(p.px(2.5))
                                .rounded(p.r(999.0))
                                .bg(p.card)
                                .border(p.bw())
                                .border_color(p.edge)
                                .text_size(p.text(10.5))
                                .text_color(p.muted)
                                .child(b)
                        })),
                ),
        )
        .into_any_element()
}
