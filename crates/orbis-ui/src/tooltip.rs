//! Hover tooltip with an arrow for icon-only buttons: `.icon_tip("Queue", p)`.
use crate::assets::icon_svg;
use crate::theme::Palette;
use crate::theme_metrics::DEFAULT_UI_FONT;
use gpui::{
    Bounds, Context, IntoElement, ParentElement, Pixels, Point, Render, SharedString, StatefulInteractiveElement,
    Styled, TextRun, Transformation, Window, canvas, div, font, prelude::*, px, radians,
};
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

/// gpui already waits 500ms before building the tooltip; this makes the total 1s.
const EXTRA_DELAY: Duration = Duration::from_millis(500);

pub(crate) trait IconTip: StatefulInteractiveElement + ParentElement + Sized {
    fn icon_tip(self, text: impl Into<SharedString>, p: Palette) -> Self {
        let text = text.into();
        // The tooltip builder only knows the mouse; an invisible canvas records the element's
        // window bounds each frame so the arrow can point at the element's center.
        let anchor: Rc<Cell<Option<Bounds<Pixels>>>> = Rc::default();
        let probe = anchor.clone();
        self.child(
            canvas(move |b, _, _| probe.set(Some(b)), |_, _, _, _| {}).absolute().top_0().left_0().size_full(),
        )
        .tooltip(move |window, cx| {
            let mouse = window.mouse_position();
            let anchor = anchor.get().unwrap_or(Bounds::new(mouse, Default::default()));
            let text = text.clone();
            cx.new(|cx: &mut Context<Tip>| {
                cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(EXTRA_DELAY).await;
                    this.update(cx, |t, cx| {
                        t.shown = true;
                        cx.notify();
                    })
                    .ok();
                })
                .detach();
                Tip { text, mouse, anchor, p, shown: false }
            })
            .into()
        })
    }
}

impl<T: StatefulInteractiveElement + ParentElement> IconTip for T {}

pub(crate) struct Tip {
    text: SharedString,
    mouse: Point<Pixels>,
    anchor: Bounds<Pixels>,
    p: Palette,
    shown: bool,
}

impl Render for Tip {
    fn render(&mut self, window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        if !self.shown {
            return div().into_any_element();
        }
        let p = self.p;
        let (pad_x, pad_y, arrow, gap) = (p.px(8.0), p.px(4.0), p.px(10.0), p.px(4.0));
        let font_size = p.text(11.5);
        let line_h = font_size * 1.4;
        let run = TextRun {
            len: self.text.len(),
            font: font(DEFAULT_UI_FONT),
            color: p.ink.into(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let text_w = window.text_system().shape_line(self.text.clone(), font_size, &[run], None).width;
        let bw2 = p.bw() * 2.0;
        let (w, h) = (text_w + pad_x * 2.0 + bw2 + px(1.0), line_h + pad_y * 2.0 + bw2);
        let half_arrow = arrow / 2.0;
        let Place { bubble_x, bubble_y, arrow_x, above } =
            place(self.anchor, w, h, arrow, gap, p.px(6.0), window.viewport_size().width);
        // gpui paints the tooltip root at mouse + 1px; offset back to window coords.
        let origin = self.mouse + gpui::point(px(1.0), px(1.0));
        let mut arrow_svg = icon_svg("tip-arrow", 0.0, p.modal).w(arrow).h(half_arrow);
        if above {
            arrow_svg = arrow_svg.with_transformation(Transformation::rotate(radians(std::f32::consts::PI)));
        }
        div()
            .child(
                div()
                    .absolute()
                    .left(bubble_x - origin.x)
                    .top(bubble_y - origin.y)
                    .w(w)
                    .h(h)
                    .px(pad_x)
                    .rounded(p.r(6.0))
                    .bg(p.modal)
                    .border(p.bw())
                    .border_color(p.edge)
                    .shadow_md()
                    .flex()
                    .items_center()
                    .font_family(DEFAULT_UI_FONT)
                    .text_size(font_size)
                    .line_height(line_h)
                    .text_color(p.ink)
                    .whitespace_nowrap()
                    .child(self.text.clone()),
            )
            .child(
                div()
                    .absolute()
                    .left(bubble_x + arrow_x - origin.x)
                    // Overlap the border by 1px so the arrow merges into the bubble.
                    .top(if above { bubble_y + h - px(1.0) } else { bubble_y - half_arrow + px(1.0) } - origin.y)
                    .child(arrow_svg),
            )
            .into_any_element()
    }
}

struct Place {
    bubble_x: Pixels,
    bubble_y: Pixels,
    arrow_x: Pixels,
    above: bool,
}

/// Bubble `w`×`h` centered on `anchor`: above it unless that leaves the window, then below.
/// Kept inside the window; the arrow stays over the anchor's center, `inset` from the bubble ends.
fn place(anchor: Bounds<Pixels>, w: Pixels, h: Pixels, arrow: Pixels, gap: Pixels, inset: Pixels, vp_w: Pixels) -> Place {
    let half_arrow = arrow / 2.0;
    let mid = anchor.origin.x + anchor.size.width / 2.0;
    let above = anchor.top() > h + half_arrow + gap + px(4.0);
    // min before max: a bubble wider than the window pins to the left edge instead of going negative.
    let bubble_x = (mid - w / 2.0).min(vp_w - w - px(4.0)).max(px(4.0));
    let bubble_y = if above { anchor.top() - gap - half_arrow - h } else { anchor.bottom() + gap + half_arrow };
    let arrow_x = (mid - bubble_x - half_arrow).min(w - arrow - inset).max(inset);
    Place { bubble_x, bubble_y, arrow_x, above }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{point, size};

    fn run(x: f32, y: f32, vp_w: f32) -> Place {
        let anchor = Bounds::new(point(px(x), px(y)), size(px(30.0), px(30.0)));
        place(anchor, px(80.0), px(24.0), px(10.0), px(4.0), px(6.0), px(vp_w))
    }

    #[test]
    fn centered_above_in_open_space() {
        let r = run(500.0, 500.0, 1200.0);
        assert!(r.above);
        assert_eq!(r.bubble_x, px(475.0)); // center 515 - 40
        assert_eq!(r.bubble_x + r.arrow_x + px(5.0), px(515.0)); // arrow tip over icon center
        assert_eq!(r.bubble_y + px(24.0) + px(5.0) + px(4.0), px(500.0)); // clears icon top by gap
    }

    #[test]
    fn flips_below_near_top() {
        let r = run(500.0, 10.0, 1200.0);
        assert!(!r.above);
        assert_eq!(r.bubble_y, px(10.0 + 30.0 + 4.0 + 5.0));
    }

    #[test]
    fn right_edge_keeps_arrow_on_icon() {
        let r = run(1160.0, 500.0, 1200.0);
        assert_eq!(r.bubble_x, px(1200.0 - 80.0 - 4.0));
        assert_eq!(r.bubble_x + r.arrow_x + px(5.0), px(1175.0));
    }

    #[test]
    fn wider_than_window_pins_left() {
        assert_eq!(run(10.0, 500.0, 60.0).bubble_x, px(4.0));
    }
}
