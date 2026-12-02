use super::logic::CachedComposerGroup;
use crate::artists::card::render_artist_avatar;
use crate::artists::state::artist_monogram;
use crate::assets::icon_svg;
use crate::i18n::tf;
use crate::library_view::ClassicalSnapshot;
use crate::play_morph::play_pause_icon;
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::view_controls::{PASTEL_INK, PASTEL_TONES};
use gpui::{
    Animation, AnimationExt, AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled,
    div, linear_color_stop, linear_gradient, prelude::FluentBuilder, rgb, rgba,
};
use std::time::Duration;

#[allow(clippy::too_many_arguments)]
pub(super) fn render_composer_card(
    app: &OrbisApp,
    snap: Option<&ClassicalSnapshot<CachedComposerGroup>>,
    g: &CachedComposerGroup,
    r_idx: usize,
    c_idx: usize,
    avatar_sz: f32,
    cur_id: Option<&str>,
    is_live: bool,
    p: Palette,
    cx: &mut Context<'_, OrbisApp>,
) -> AnyElement {
    let loc = app.session.locale;
    let radius = avatar_sz * 0.5;
    let name = g.name.clone();
    let queue_name = g.name.clone();
    let tracks = snap.map_or(&[][..], |s| s.tracks.as_slice());
    let playing = is_live && cur_id.is_some_and(|c| g.track_indices.iter().any(|&i| tracks.get(i).is_some_and(|t| t.id == c)));
    let tr_n = g.track_indices.len().to_string();
    let lead = tracks.get(g.lead_idx);
    div()
        .id(SharedString::from(format!("comp-card-{r_idx}-{c_idx}")))
        .group("comp-card")
        .flex_1()
        .min_w(p.px(0.0))
        .flex()
        .flex_col()
        .items_center()
        .cursor_pointer()
        .child(
            div()
                .relative()
                .size(p.px(avatar_sz))
                .rounded(p.r(radius))
                .child(render_artist_avatar(
                    &artist_monogram(&g.name),
                    lead.map_or("", |t| t.id.as_str()),
                    lead.and_then(|t| t.cover_path.as_deref()),
                    avatar_sz,
                    p,
                ))
                .child(div().absolute().inset_0().rounded(p.r(radius)).border(p.bw()).border_color(rgba(0x00000000)).hover(|s| s.border_color(p.accent)))
                .child(
                    div()
                        .id(SharedString::from(format!("comp-play-{r_idx}-{c_idx}")))
                        .absolute()
                        .right(p.px(6.0))
                        .bottom(p.px(6.0))
                        .size(p.px(34.0))
                        .rounded(p.r(999.0))
                        .bg(p.accent)
                        .shadow_md()
                        .flex()
                        .items_center()
                        .justify_center()
                        .when(!playing, |el| el.opacity(0.0).group_hover("comp-card", |s| s.opacity(1.0)))
                        .hover(|s| s.opacity(0.9))
                        .child(play_pause_icon(SharedString::from(format!("comp-morph-{r_idx}-{c_idx}")), playing, 15.5, p.primary_ink))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            if playing {
                                this.toggle_play();
                            } else {
                                let ids = this.composer_track_ids(Some(&queue_name));
                                if !ids.is_empty() {
                                    this.start_queue(ids, 0, queue_name.clone(), None);
                                }
                            }
                            cx.notify();
                        })),
                ),
        )
        .child(
            div()
                .mt(p.px(12.0))
                .max_w_full()
                .text_size(p.text(13.8))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.ink)
                .text_center()
                .truncate()
                .child(name.clone()),
        )
        .child(div().mt(p.px(2.0)).max_w_full().text_size(p.text(11.8)).text_color(p.muted).text_center().truncate().child(tf(
            loc,
            "modal.tracks_count",
            &[("n", &tr_n)],
        )))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.composers_view.selected = Some(name.clone());
            cx.notify();
        }))
        .into_any_element()
}

/// Three pastel composer medallions drifting out of phase, so the empty page feels alive.
pub(super) fn render_composer_medallions(p: Palette) -> AnyElement {
    const BOX: f32 = 184.0;
    // (initials, size, left, top, tone)
    const MEDALS: [(&str, f32, f32, f32, usize); 3] = [("JSB", 92.0, 8.0, 18.0, 0), ("WAM", 76.0, 100.0, 4.0, 3), ("FC", 70.0, 70.0, 104.0, 5)];
    let mut art = div().relative().size(p.px(BOX)).flex_shrink_0();
    for (i, (initials, size, left, top, tone)) in MEDALS.into_iter().enumerate() {
        let (base, deep) = PASTEL_TONES[tone];
        let medal = div()
            .absolute()
            .left(p.px(left))
            .top(p.px(top))
            .size(p.px(size))
            .rounded(p.r(999.0))
            .bg(linear_gradient(140.0, linear_color_stop(rgb(base), 0.0), linear_color_stop(rgb(deep), 1.0)))
            .border(p.px(3.0))
            .border_color(p.card)
            .shadow_md()
            .flex()
            .items_center()
            .justify_center()
            .text_size(p.text(size * 0.24))
            .font_weight(FontWeight::BOLD)
            .text_color(rgb(PASTEL_INK))
            .child(initials);
        art = art.child(medal.with_animation(
            SharedString::from(format!("comp-medal-{i}")),
            Animation::new(Duration::from_millis(4200)).repeat(),
            move |el, t| el.top(p.px(top + 6.0 * ((t + i as f32 / 3.0) * std::f32::consts::TAU).sin())),
        ));
    }
    art.child(
        div()
            .absolute()
            .right(p.px(6.0))
            .bottom(p.px(10.0))
            .size(p.px(40.0))
            .rounded(p.r(999.0))
            .bg(p.accent)
            .shadow_md()
            .flex()
            .items_center()
            .justify_center()
            .child(icon_svg("composer", 18.0 * p.m.zoom, p.primary_ink)),
    )
    .into_any_element()
}
