use crate::carousel_drag::{CarouselKind, visual_dx};
use crate::state::{ActiveNav, OrbisApp};
use crate::theme::{Palette, is_light, lerp_rgba};
use crate::topbar::render_topbar;
use actions::render_hero_dots;
use gpui::{
    Animation, AnimationExt, AnyElement, Context, Font, FontStyle, FontWeight, InteractiveElement, IntoElement, MouseButton, MouseDownEvent, ParentElement,
    Rgba, SharedString, StatefulInteractiveElement, Styled, StyledText, TextRun, div, ease_out_quint, font, prelude::FluentBuilder, rgb,
};
use slide::render_hero_slide;
use std::time::{Duration, Instant};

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

/// Height of the page title block (`render_topbar`) the hero runs up behind.
const TITLE_H: f32 = 100.0;
/// Bottom strip where the backdrop dissolves into a dark page; into a light one it only turns to grey fog, so there it ends crisp.
const FADE_H: f32 = 56.0;
/// The titlebar floats over the hero; a press there moves the window, not the carousel.
const TITLEBAR_H: f32 = 42.0;

fn hero_height(app: &OrbisApp, with_title: bool, light_page: bool) -> f32 {
    let body = if app.layout.content_w < 680.0 { 256.0 } else { 292.0 };
    body + if with_title { TITLE_H } else { 0.0 } + if light_page { 0.0 } else { FADE_H }
}

impl OrbisApp {
    /// Home's hero runs up behind the page title and the titlebar, unless deck widgets sit between them.
    pub(crate) fn hero_behind_title(&self) -> bool {
        self.session.slots.show_hero
            && !self.pages.shelf.is_empty()
            && !self.hero_mix_indices().is_empty()
            && !crate::deck_materializer::has_deck_stage_widgets(self)
    }

    /// Whether any of Home's hero shows: not covered by an overlay, and not scrolled away.
    pub(crate) fn hero_in_view(&self) -> bool {
        let covered = self.karaoke_open || self.visualizer.open || self.modal.is_some() || self.mini_player.active || self.wizard.active;
        let p = self.render_palette();
        let h = p.px(hero_height(self, true, is_light(p.canvas)));
        self.nav == ActiveNav::Home
            && !covered
            && self.session.slots.show_hero
            && !self.pages.shelf.is_empty()
            && self.nav_history.current_scroll().offset().y + h > p.px(0.0)
    }

    /// The titlebar floats over the hero photo of a light page (until the page scrolls past it), so it needs light icons.
    pub(crate) fn titlebar_on_photo(&self) -> bool {
        if self.nav != ActiveNav::Home || self.karaoke_open || self.visualizer.open {
            return false;
        }
        let p = self.render_palette();
        if !is_light(p.canvas) || !self.hero_behind_title() {
            return false;
        }
        let scroll = self.nav_history.current_scroll();
        let top = scroll.bounds().top();
        top < p.px(TITLEBAR_H) && top + scroll.offset().y + p.px(hero_height(self, true, true)) >= p.px(TITLEBAR_H)
    }
}

/// Edge-to-edge mix carousel; `with_title` draws the page title over the backdrop's top.
pub fn render_hero(app: &OrbisApp, with_title: bool, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    // `feature_index` is a position in the curated slide list; `mix_idx` indexes `app.mixes`.
    let picks = app.hero_mix_indices();
    let mix_count = picks.len().max(1);
    let last = mix_count - 1;
    let idx = app.session.feature_index.min(last);
    if picks.get(idx).is_none() {
        return div().into_any_element();
    }
    let light_page = is_light(p.canvas);
    let p = p.over_photo(app.session.theme);
    let dots = render_hero_dots(mix_count, idx, p, cx);
    let cw = app.layout.content_w;
    let hero_w = app.layout.bleed_w();
    let pad_x = app.layout.main_pad_x;
    let top_h = if with_title { TITLE_H } else { 0.0 };
    let compact = cw < 680.0;
    let hero_h = hero_height(app, with_title, light_page);
    let fade_h = if light_page { 0.0 } else { FADE_H };
    let title_sz = if cw >= 820.0 {
        54.0
    } else if cw >= 620.0 {
        40.0
    } else {
        30.0
    };

    let held = app.carousel_drag.is_some_and(|d| d.kind == CarouselKind::Hero);
    let drag_dx = visual_dx(app.carousel_dx(CarouselKind::Hero), idx == 0, idx >= last);
    let settle_dur = Duration::from_millis(360);
    let settle = (!held).then(|| app.active_settle(CarouselKind::Hero, settle_dur)).flatten();

    let mut track = div().relative().flex().flex_row().flex_shrink_0().ml(p.px(-(idx as f32 * hero_w))).min_h(p.px(hero_h));
    for (s_idx, &mix_idx) in picks.iter().enumerate() {
        // Auto-play wraps forward: the last slide leaves to the left while the first comes in, so it sits just before it.
        let wraps = s_idx == last && idx == 0 && settle.is_some_and(|s| s.from_idx == last && s.from_px > 0.0);
        let card = render_hero_slide(app, s_idx, mix_idx, compact, hero_h, top_h, fade_h, pad_x, title_sz, p, cx);
        track = track.child(div().relative().when(wraps, |el| el.left(p.px(-(mix_count as f32) * hero_w))).w(p.px(hero_w)).flex_shrink_0().child(card));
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

    div()
        .id("home-hero")
        .debug_selector(|| "home-hero".into())
        .on_hover(cx.listener(|this, hovered: &bool, _, _| {
            this.hero_hovered = *hovered;
            this.hero_shown_at = Instant::now();
        }))
        .relative()
        .w(p.px(hero_w))
        .flex_shrink_0()
        .min_h(p.px(hero_h))
        .bg(p.canvas)
        .overflow_hidden()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, ev: &MouseDownEvent, _, _| {
                if ev.position.y < p.px(TITLEBAR_H) {
                    return;
                }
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
        .when(with_title, |el| el.child(div().absolute().top_0().left(p.px(pad_x)).child(render_topbar(p, app.session.locale))))
        .child(
            div()
                .absolute()
                .right(p.px(pad_x))
                .bottom(p.px(fade_h + 14.0))
                .flex()
                .items_center()
                .gap(p.px(10.0))
                .child(div().text_size(p.text(11.0)).text_color(backdrop_ink(p, 0.9)).child(format!("{:02} / {:02}", idx + 1, mix_count)))
                .child(div().flex().items_center().children(dots)),
        )
        .into_any_element()
}
