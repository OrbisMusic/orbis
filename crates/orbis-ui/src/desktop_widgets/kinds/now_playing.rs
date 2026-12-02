//! Now Playing: cover with music-reactive glow, title, quality badge, progress and transport.

use super::WidgetCtx;
use crate::assets::icon_svg;
use crate::cover::render_track_cover;
use crate::desktop_widgets::model::{WidgetSize, WidgetSkin};
use crate::i18n::t;
use crate::play_morph::play_pause_icon;
use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, BoxShadow, FontWeight, Hsla, InteractiveElement, IntoElement, ParentElement, Rgba, StatefulInteractiveElement, Styled, div, point, px, rgb,
};
use orbis_types::{Track, format_clock};

/// 0..1 loudness used to breathe the cover glow.
fn energy(ctx: &WidgetCtx<'_>) -> f32 {
    let db = ctx.meter.rms_db[0].max(ctx.meter.rms_db[1]);
    ((db + 42.0) / 36.0).clamp(0.0, 1.0)
}

fn cover(ctx: &WidgetCtx<'_>, tr: &Track, side: f32, radius: f32) -> AnyElement {
    let (c1, _, _) = crate::cover::cover_palette(&tr.id);
    let e = if ctx.app.is_playing() { energy(ctx) } else { 0.0 };
    let glow: Hsla = Rgba { a: 0.25 + 0.5 * e, ..rgb(c1) }.into();
    div()
        .size(px(side))
        .flex_shrink_0()
        .rounded(px(radius))
        .overflow_hidden()
        .when(ctx.skin == WidgetSkin::Analog, |el| el.border_2().border_color(rgb(0xc9a35f)))
        .shadow(vec![BoxShadow { color: glow, offset: point(px(0.0), px(4.0)), blur_radius: px(14.0 + 26.0 * e), spread_radius: px(e * 4.0) }])
        .child(render_track_cover(tr, px(radius)))
        .into_any_element()
}

fn badge(ctx: &WidgetCtx<'_>, tr: &Track) -> AnyElement {
    let app = ctx.app;
    let tier = app.audio.build_ledger(tr, &app.session.dsp, app.session.volume_mode, app.session.volume).derive_tier();
    let rate = if tr.is_dsd { "DSD".to_string() } else { format!("{}/{}", tr.bit_depth, tr.sample_rate / 1000) };
    div()
        .flex()
        .items_center()
        .gap(px(4.0))
        .text_size(px(10.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(ctx.ink.accent)
        .child(div().size(px(5.0)).rounded(px(3.0)).bg(ctx.ink.accent))
        .child(format!("{rate} · {}", tier.badge()))
        .into_any_element()
}

fn transport(ctx: &WidgetCtx<'_>, big: f32) -> AnyElement {
    let k = ctx.ink;
    let btn = |id: &'static str, icon: &'static str, f: fn(&mut crate::state::OrbisApp)| {
        div()
            .id(id)
            .size(px(big * 0.8))
            .rounded(px(99.0))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(|s| s.bg(k.track))
            .on_click(ctx.act(f))
            .child(icon_svg(icon, big * 0.4, k.ink))
    };
    div()
        .flex()
        .items_center()
        .justify_center()
        .gap(px(8.0))
        .child(btn("np-prev", "prev-fill", |a| a.move_track(-1, false)))
        .child(
            div()
                .id("np-play")
                .size(px(big))
                .rounded(px(99.0))
                .bg(k.ink)
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .on_click(ctx.act(|a| a.toggle_play()))
                .child(play_pause_icon(
                    "np-morph",
                    ctx.app.is_playing(),
                    big * 0.42,
                    if k.ink.r + k.ink.g + k.ink.b > 1.5 { rgb(0x111114) } else { rgb(0xffffff) },
                )),
        )
        .child(btn("np-next", "next-fill", |a| a.move_track(1, false)))
        .into_any_element()
}

fn progress(ctx: &WidgetCtx<'_>, tr: &Track) -> AnyElement {
    let el = ctx.app.audio.elapsed();
    let frac = (el / tr.duration.max(0.1)).clamp(0.0, 1.0) as f32;
    let k = ctx.ink;
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(4.0))
        .child(div().w_full().h(px(4.0)).rounded(px(2.0)).bg(k.track).child(div().h_full().w(gpui::relative(frac)).rounded(px(2.0)).bg(k.ink)))
        .child(
            div()
                .flex()
                .justify_between()
                .text_size(px(9.5))
                .text_color(k.subtle)
                .child(format_clock(el))
                .child(format!("-{}", format_clock((tr.duration - el).max(0.0)))),
        )
        .into_any_element()
}

/// `width` must be definite: gpui caches the first (probe) measure of nowrap text, which truncates to "…".
fn titles(ctx: &WidgetCtx<'_>, tr: &Track, title_px: f32, width: f32) -> AnyElement {
    let font = |el: gpui::Div| if ctx.skin == WidgetSkin::Neon { el.font_family("Menlo") } else { el };
    div()
        .w(px(width))
        .flex()
        .flex_col()
        .gap(px(2.0))
        .child(
            font(div())
                .w(px(width))
                .text_size(px(title_px))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(ctx.ink.ink)
                .truncate()
                .child(if ctx.skin == WidgetSkin::Neon { tr.title.to_uppercase() } else { tr.title.clone() }),
        )
        .child(div().w(px(width)).text_size(px(title_px * 0.8)).text_color(ctx.ink.subtle).truncate().child(tr.artist.clone()))
        .into_any_element()
}

pub fn render(ctx: &WidgetCtx<'_>) -> AnyElement {
    let loc = ctx.app.session.locale;
    let Some(tr) = ctx.app.current_track().cloned() else {
        return div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(8.0))
            .child(icon_svg("orbit", 28.0, ctx.ink.accent))
            .child(div().text_size(px(12.0)).text_color(ctx.ink.subtle).child(t(loc, "widgets.nothing_playing")))
            .into_any_element();
    };
    let r = crate::desktop_widgets::skin::skin_tokens(ctx.skin).radius;
    match ctx.size() {
        WidgetSize::S => div()
            .size_full()
            .p(px(14.0))
            .flex()
            .flex_col()
            .justify_between()
            .child(cover(ctx, &tr, ctx.h * 0.5, r * 0.6))
            .child(if ctx.hovered { transport(ctx, 30.0) } else { titles(ctx, &tr, 12.5, ctx.w - 28.0) })
            .into_any_element(),
        WidgetSize::M => div()
            .size_full()
            .p(px(14.0))
            .flex()
            .gap(px(14.0))
            .child(cover(ctx, &tr, ctx.h - 28.0, r * 0.6))
            .child(
                div()
                    .w(px(ctx.w - 28.0 - (ctx.h - 28.0) - 14.0))
                    .flex()
                    .flex_col()
                    .justify_between()
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .flex_col()
                            .gap(px(6.0))
                            .child(titles(ctx, &tr, 15.0, ctx.w - 28.0 - (ctx.h - 28.0) - 14.0))
                            .child(badge(ctx, &tr)),
                    )
                    .child(if ctx.hovered { transport(ctx, 34.0) } else { progress(ctx, &tr) }),
            )
            .into_any_element(),
        WidgetSize::L => div()
            .size_full()
            .p(px(16.0))
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(
                div().flex().gap(px(14.0)).items_center().child(cover(ctx, &tr, 120.0, r * 0.6)).child(
                    div()
                        .w(px(ctx.w - 32.0 - 120.0 - 14.0))
                        .flex()
                        .flex_col()
                        .gap(px(8.0))
                        .child(titles(ctx, &tr, 17.0, ctx.w - 32.0 - 120.0 - 14.0))
                        .child(badge(ctx, &tr)),
                ),
            )
            .child(div().flex_1().min_h(px(0.0)).child(super::spectrum::render_waveform(ctx)))
            .child(progress(ctx, &tr))
            .child(transport(ctx, 40.0))
            .into_any_element(),
    }
}
