use crate::carousel_drag::{CarouselKind, hero_layout, hero_scroll_x, hero_viewport_w, visual_dx};
use crate::state::OrbisApp;
use crate::theme::{Palette, lerp_rgba};
use actions::render_hero_dots;
use gpui::{
    Animation, AnimationExt, AnyElement, Context, Font, FontStyle, FontWeight, InteractiveElement, IntoElement, MouseButton, MouseDownEvent, ParentElement,
    Rgba, SharedString, Styled, StyledText, TextRun, div, ease_out_quint, font, rgb,
};
use slide::render_hero_slide;
use std::time::Duration;

mod actions;
mod slide;

/// Accent tints for text/buttons over a mix backdrop: it is a dark photo in every mode, so mix toward white/near-black, not theme ink.
pub(crate) fn backdrop_tints(p: Palette) -> (Rgba, Rgba) {
    (lerp_rgba(rgb(0xffffff), p.accent, 0.3), lerp_rgba(rgb(0x242032), p.accent, 0.35))
}

/// Text on the always-dark mix backdrop: near-white leaning to the accent, so it follows the theme in both modes.
pub(crate) fn backdrop_ink(p: Palette, alpha: f32) -> Rgba {
    Rgba { a: alpha, ..lerp_rgba(rgb(0xffffff), p.accent, 0.08) }
}

/// Bundled for mix title tails (OFL, see assets/fonts/PlayfairDisplay-OFL.txt); registered at launch.
pub(crate) const MIX_ITALIC_FONT: &str = "Playfair Display";

/// Mix title as one paragraph: `first` in the UI font, then an italic Playfair Display tail. One paragraph, not a
/// wrapping flex of two texts, so a wrapped tail never overlaps the text below.
pub(crate) fn mix_title_text(first: &str, last: &str, ui_font: SharedString, ink: Rgba, tint: Rgba) -> StyledText {
    let head = format!("{first} ");
    let title = format!("{head}{last}");
    let run = |len: usize, family: SharedString, style: FontStyle, color: Rgba| TextRun {
        len,
        font: Font { family, weight: FontWeight::MEDIUM, style, ..font(MIX_ITALIC_FONT) },
        color: color.into(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let runs = vec![run(head.len(), ui_font, FontStyle::Normal, ink), run(last.len(), MIX_ITALIC_FONT.into(), FontStyle::Italic, tint)];
    StyledText::new(title).with_runs(runs)
}

pub fn render_hero(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    // `feature_index` is a position in the curated slide list; `mix_idx` indexes `app.mixes`.
    let picks = app.hero_mix_indices();
    let mix_count = picks.len().max(1);
    let last = mix_count - 1;
    let idx = app.session.feature_index.min(last);
    if picks.get(idx).is_none() {
        return div().into_any_element();
    }
    let dots = render_hero_dots(mix_count, idx, p, cx);
    let cw = app.layout.content_w;
    let hero_w = hero_viewport_w(cw, app.layout.main_pad_x, mix_count);
    let compact = cw < 680.0;
    let hero_h = if compact { 256.0 } else { 292.0 };
    let pad_x = if compact { 22.0 } else { 36.0 };
    let title_sz = if cw >= 820.0 {
        54.0
    } else if cw >= 620.0 {
        40.0
    } else {
        30.0
    };

    let (slide_w, gap) = hero_layout(hero_w, mix_count);
    let step = slide_w + gap;
    let scroll_x = hero_scroll_x(idx, last, hero_w);
    let held = app.carousel_drag.is_some_and(|d| d.kind == CarouselKind::Hero);
    let drag_dx = visual_dx(app.carousel_dx(CarouselKind::Hero), idx == 0, idx >= last);
    let settle_dur = Duration::from_millis(360);
    let settle = (!held).then(|| app.active_settle(CarouselKind::Hero, settle_dur)).flatten();

    let (min_slide, max_slide) = if let Some(s) = settle {
        (idx.min(s.from_idx).saturating_sub(1), (idx.max(s.from_idx) + 1).min(last))
    } else {
        (idx.saturating_sub(1), (idx + 1).min(last))
    };

    let mut track = div().relative().w_full().min_h(p.px(hero_h));
    for (s_idx, &mix_idx) in picks.iter().enumerate().take(max_slide + 1).skip(min_slide) {
        let x = s_idx as f32 * step - scroll_x;
        let card = render_hero_slide(app, s_idx, mix_idx, compact, hero_h, pad_x, title_sz, p, cx);
        if s_idx == idx {
            track = track.child(div().relative().w(p.px(slide_w)).left(p.px(x)).child(card));
        } else {
            track = track.child(div().absolute().top_0().bottom_0().w(p.px(slide_w)).left(p.px(x)).child(card));
        }
    }
    let track = if held {
        track.left(p.px(drag_dx)).into_any_element()
    } else if let Some(s) = settle {
        track
            .with_animation(SharedString::from(format!("hero-settle-{}", s.seq)), Animation::new(settle_dur).with_easing(ease_out_quint()), move |el, t| {
                el.left(p.px(s.from_px * (1.0 - t)))
            })
            .into_any_element()
    } else {
        track.into_any_element()
    };

    let dots_right = if idx < last && mix_count > 1 { hero_w - slide_w + 20.0 } else { 22.0 };

    div()
        .relative()
        .w(p.px(hero_w))
        .flex_shrink_0()
        .min_h(p.px(hero_h))
        .overflow_hidden()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, ev: &MouseDownEvent, _, _| {
                this.begin_carousel_drag(CarouselKind::Hero, ev.position.x);
            }),
        )
        // A real drag swallows the release so buttons/dots under the pointer don't fire.
        .capture_any_mouse_up(cx.listener(|this, _, _, cx| {
            if this.carousel_drag.is_some_and(|d| d.kind == CarouselKind::Hero && d.moved()) {
                this.finish_carousel_drag();
                cx.stop_propagation();
                this.invalidate_each(
                    [
                        crate::region_views::Dirty::Local(crate::render_counters::ViewKey::Slot(orbis_deck::NativeSlot::Hero)),
                        crate::region_views::Dirty::Local(crate::render_counters::ViewKey::Slot(orbis_deck::NativeSlot::Home)),
                    ],
                    cx,
                );
            }
        }))
        .child(track)
        .child(
            div()
                .absolute()
                .right(p.px(dots_right))
                .bottom(p.px(14.0))
                .flex()
                .items_center()
                .gap(p.px(10.0))
                .child(div().text_size(p.text(11.0)).text_color(backdrop_ink(p, 0.9)).child(format!("{:02} / {:02}", idx + 1, mix_count)))
                .child(div().flex().items_center().children(dots)),
        )
        .into_any_element()
}
