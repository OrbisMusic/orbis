//! The Home hero's title must get a box as tall as the lines it paints (a wrapped title used to paint its last
//! line over the description below).
use gpui::{
    AnyView, AppContext, AvailableSpace, Bounds, FontStyle, HighlightStyle, InteractiveElement, IntoElement, ParentElement, Pixels, Render,
    StatefulInteractiveElement, StyleRefinement, Styled, StyledText, TestAppContext, TextLayout, canvas, div, point, px, size,
};
use std::cell::RefCell;

const TITLE: &str = "Monday night Classical Crossover upbeat";

thread_local! {
    /// The title box's painted bounds and the title's text layout, from the last frame.
    static TITLE_BOX: RefCell<Option<Bounds<Pixels>>> = const { RefCell::new(None) };
    static TITLE_TEXT: RefCell<Option<TextLayout>> = const { RefCell::new(None) };
}

/// The Home stage as the app builds it: RegionView wrapper > scroll column > stack > hero > max-width content column.
struct Stage {
    title_px: f32,
}

impl Render for Stage {
    fn render(&mut self, _: &mut gpui::Window, _: &mut gpui::Context<'_, Self>) -> impl IntoElement {
        let sz = self.title_px;
        let text = StyledText::new(TITLE).with_highlights([(13..TITLE.len(), HighlightStyle { font_style: Some(FontStyle::Italic), ..Default::default() })]);
        TITLE_TEXT.with(|c| *c.borrow_mut() = Some(text.layout().clone()));
        let probe = canvas(|b, _, _| TITLE_BOX.with(|c| *c.borrow_mut() = Some(b)), |_, _, _, _| {}).absolute().size_full();
        let hero = div()
            .relative()
            .w_full()
            .min_w(px(0.))
            .min_h(px(292.))
            .overflow_hidden()
            .child(div().absolute().top_0().bottom_0().w_full())
            .child(div().absolute().inset_0())
            .child(
                div()
                    .relative()
                    .w_full()
                    .min_h(px(292.))
                    .px(px(36.))
                    .pt(px(24.))
                    .pb(px(26.))
                    .flex()
                    .flex_col()
                    .justify_center()
                    .max_w(px(620.))
                    .child(div().flex().items_center().gap(px(8.)).text_size(px(11.)).child("MADE FOR YOU"))
                    .child(div().id("hero-title").relative().mt(px(8.)).text_size(px(sz)).line_height(px(sz * 1.12)).cursor_pointer().child(probe).child(text))
                    .child(div().mt(px(6.)).text_size(px(14.)).child("What you play at this time of day."))
                    .child(div().mt(px(8.)).flex().items_center().gap(px(8.)).text_size(px(12.)).child("2 tracks")),
            );
        div().size_full().flex().flex_col().child(
            div().id("main-scroll").flex_1().min_w(px(0.)).h_full().px(px(24.)).overflow_y_scroll().flex().flex_col().child(div().h(px(56.))).child(
                div()
                    .w_full()
                    .min_w(px(0.))
                    .flex_shrink_0()
                    .flex()
                    .flex_col()
                    .gap(px(14.))
                    .child(div().w_full().flex_shrink_0().child(hero))
                    .child(div().w_full().flex_shrink_0().h(px(900.))),
            ),
        )
    }
}

#[gpui::test]
fn wrapped_hero_title_box_holds_every_painted_line(cx: &mut TestAppContext) {
    let cx = cx.add_empty_window();
    // Fractional sizes: the UI zoom scales every text size.
    for title_px in [30.0_f32, 36.8, 40.0, 49.68, 54.0] {
        let view: AnyView = cx.update(|_, cx| cx.new(|_| Stage { title_px }).into());
        for win_w in (520..1700).step_by(9).map(|w| w as f32 + 0.5) {
            let space = size(AvailableSpace::Definite(px(win_w)), AvailableSpace::Definite(px(800.)));
            let view = view.clone();
            // The app mounts the stage as a cached slot view beside the sidebar.
            cx.draw(point(px(0.), px(0.)), space, move |_, _| {
                div()
                    .flex()
                    .w(px(win_w))
                    .h(px(800.))
                    .child(div().w(px(200.)).flex_shrink_0())
                    .child(view.cached(StyleRefinement::default().flex_1().size_full().min_w(px(0.)).min_h(px(0.))))
            });
            let boxed = TITLE_BOX.with(|c| c.borrow().expect("title painted"));
            let text = TITLE_TEXT.with(|c| c.borrow().clone().expect("title laid out"));
            let last = text.position_for_index(TITLE.len() - 1).expect("last glyph laid out");
            let painted_bottom = last.y + text.line_height();
            assert!(painted_bottom <= boxed.bottom() + px(0.5), "title {title_px}px, window {win_w}px: last line ends at {painted_bottom:?}, box {boxed:?}");
        }
    }
}
