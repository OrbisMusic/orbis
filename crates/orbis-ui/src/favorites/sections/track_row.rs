use crate::assets::icon_svg;
use crate::cover::render_cover_fill;
use crate::state::{ModalKind, OrbisApp};
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, prelude::*, px,
};
use orbis_types::{Track, format_clock};

pub fn render_fav_track_row(
    idx: usize,
    tr: &Track,
    is_current: bool,
    is_playing: bool,
    show_album: bool,
    show_format: bool,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let z = p.m.zoom;
    let tid_play = tr.id.clone();
    let tid_like = tr.id.clone();
    let tid_opt = tr.id.clone();
    let spec = format!(
        "{} {}/{:.0}k",
        tr.format,
        tr.bit_depth,
        f64::from(tr.sample_rate) / 1000.0
    );

    div()
        .id(SharedString::from(format!("fav-tr-{idx}-{}", tr.id)))
        .min_h(p.px(56.0))
        .py(p.px(7.0))
        .px(p.px(8.0))
        .rounded(p.r(8.0))
        .border_b(p.bw())
        .border_color(p.row_border)
        .when(is_current, |el| el.bg(p.active_glass))
        .hover(|s| s.bg(p.active_glass))
        .flex()
        .items_center()
        .gap(p.px(12.0))
        .child(
            div()
                .w(p.px(24.0))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .text_size(p.text(11.8))
                .font_weight(if is_current {
                    FontWeight::BOLD
                } else {
                    FontWeight::NORMAL
                })
                .text_color(if is_current { p.accent } else { p.muted })
                .child(if is_playing {
                    "♪".into()
                } else {
                    format!("{}", idx + 1)
                }),
        )
        .child(
            div()
                .id(SharedString::from(format!("fav-tr-main-{idx}")))
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .items_center()
                .gap(p.px(12.0))
                .cursor_pointer()
                .child(
                    div()
                        .size(p.px(40.0))
                        .rounded(p.r(7.0))
                        .overflow_hidden()
                        .bg(p.card)
                        .flex_shrink_0()
                        .child(render_cover_fill(
                            tr.cover_path.as_deref(),
                            &tr.id,
                            20.0 * z,
                            f32::from(p.r(7.0)),
                        )),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .text_size(p.text(13.8))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(if is_current { p.accent } else { p.ink })
                                .truncate()
                                .child(tr.title.clone()),
                        )
                        .child(
                            div()
                                .mt(p.px(2.0))
                                .text_size(p.text(11.8))
                                .text_color(p.muted)
                                .truncate()
                                .child(tr.artist.clone()),
                        ),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.play_from_favorites(&tid_play);
                    cx.notify();
                })),
        )
        .when(show_album, |el| {
            el.child(
                div()
                    .w(p.px(172.0))
                    .min_w(px(0.0))
                    .text_size(p.text(12.4))
                    .text_color(p.subtle)
                    .truncate()
                    .child(tr.album.clone()),
            )
        })
        .when(show_format, |el| {
            el.child(
                div()
                    .flex_shrink_0()
                    .px(p.px(7.5))
                    .py(p.px(2.0))
                    .rounded(p.r(999.0))
                    .bg(p.badge_bg)
                    .border(p.bw())
                    .border_color(p.badge_border)
                    .text_size(p.text(10.2))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.accent)
                    .child(spec),
            )
        })
        .child(
            div()
                .w(p.px(42.0))
                .flex_shrink_0()
                .text_size(p.text(11.5))
                .text_color(p.muted)
                .child(format_clock(tr.duration)),
        )
        .child(
            div()
                .id(SharedString::from(format!("fav-tr-like-{idx}")))
                .size(p.px(30.0))
                .rounded(p.r(999.0))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|s| s.bg(p.active_bg))
                .child(icon_svg("heart-fill", 15.0 * z, p.accent))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.toggle_like(&tid_like);
                    cx.notify();
                })),
        )
        .child(
            div()
                .id(SharedString::from(format!("fav-tr-opt-{idx}")))
                .size(p.px(30.0))
                .rounded(p.r(999.0))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|s| s.bg(p.active_bg))
                .child(icon_svg("ellipsis", 15.5 * z, p.subtle))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.modal = Some(ModalKind::TrackOptions(tid_opt.clone()));
                    cx.notify();
                })),
        )
        .into_any_element()
}
