//! orbis patch: clicks, `.active()` and tooltips repaint only the view that owns the element.
//!
//! A window whose root is not cached holds two cached leaf views, A (the interactive element)
//! and B (plain). Interacting with A must re-render A and never B.

use crate::{
    self as gpui, AnyView, AppContext, Context, InteractiveElement, IntoElement, Modifiers,
    MouseButton, ParentElement, Render, StatefulInteractiveElement, StyleRefinement, Styled,
    TestAppContext, VisualTestContext, Window, div, point, px,
};
use std::{cell::Cell, rc::Rc, time::Duration};

#[derive(Clone, Default)]
struct Counts {
    a: Rc<Cell<usize>>,
    b: Rc<Cell<usize>>,
    clicks: Rc<Cell<usize>>,
    tooltips: Rc<Cell<usize>>,
}

#[derive(Clone, Copy)]
enum Body {
    Plain,
    Button,
    Drag,
}

struct Leaf {
    body: Body,
    renders: Rc<Cell<usize>>,
    counts: Counts,
}

impl Render for Leaf {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.renders.set(self.renders.get() + 1);
        let leaf = div().id("leaf").size_full();
        match self.body {
            Body::Plain => leaf,
            Body::Button => {
                let clicks = self.counts.clicks.clone();
                let tooltips = self.counts.tooltips.clone();
                leaf.cursor_pointer()
                    .active(|style| style.opacity(0.5))
                    .on_click(move |_, _, _| clicks.set(clicks.get() + 1))
                    .tooltip(move |_, cx| cx.new(|_| Tip(tooltips.clone())).into())
            }
            Body::Drag => leaf.on_drag(Payload, |_, _, _, cx| cx.new(|_| Payload)),
        }
    }
}

/// Counts every frame the tooltip is drawn in.
struct Tip(Rc<Cell<usize>>);

impl Render for Tip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.0.set(self.0.get() + 1);
        div().w(px(10.)).h(px(10.))
    }
}

struct Payload;

impl Render for Payload {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().w(px(10.)).h(px(10.))
    }
}

/// Not cached, like the app's root: A at x 0..100, B at x 100..200.
struct Root {
    a: AnyView,
    b: AnyView,
}

impl Render for Root {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let slot = || StyleRefinement::default().w(px(100.)).h(px(100.));
        div()
            .flex()
            .child(self.a.clone().cached(slot()))
            .child(self.b.clone().cached(slot()))
    }
}

fn open(cx: &mut TestAppContext, body: Body) -> (Counts, &mut VisualTestContext) {
    let counts = Counts::default();
    let c = counts.clone();
    let (_, cx) = cx.add_window_view(move |_, cx| Root {
        a: cx
            .new(|_| Leaf {
                body,
                renders: c.a.clone(),
                counts: c.clone(),
            })
            .into(),
        b: cx
            .new(|_| Leaf {
                body: Body::Plain,
                renders: c.b.clone(),
                counts: c.clone(),
            })
            .into(),
    });
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    assert!(counts.a.get() > 0 && counts.b.get() > 0, "both leaves drawn once");
    (counts, cx)
}

const IN_A: f32 = 50.;
const IN_B: f32 = 150.;
const LEFT: MouseButton = MouseButton::Left;

#[gpui::test]
fn tooltip_and_click_repaint_only_owner_view(cx: &mut TestAppContext) {
    let (counts, cx) = open(cx, Body::Button);
    let b_before = counts.b.get();

    // Hover A until its tooltip shows.
    let a_before = counts.a.get();
    cx.simulate_mouse_move(point(px(IN_A), px(IN_A)), None, Modifiers::default());
    cx.executor().advance_clock(Duration::from_millis(600));
    cx.run_until_parked();
    assert!(counts.tooltips.get() > 0, "the tooltip is still drawn");
    assert!(counts.a.get() > a_before, "A repaints for its tooltip");
    assert_eq!(counts.b.get(), b_before, "showing A's tooltip re-rendered B");

    // Leave A: the tooltip hides.
    cx.simulate_mouse_move(point(px(IN_B), px(IN_A)), None, Modifiers::default());
    let tooltips_after_leave = counts.tooltips.get();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    assert_eq!(counts.tooltips.get(), tooltips_after_leave, "the tooltip hid");
    let b_before = counts.b.get();

    // Press and release on A.
    let a_before = counts.a.get();
    cx.simulate_mouse_down(point(px(IN_A), px(IN_A)), LEFT, Modifiers::default());
    cx.simulate_mouse_up(point(px(IN_A), px(IN_A)), LEFT, Modifiers::default());
    assert_eq!(counts.clicks.get(), 1, "on_click runs exactly once");
    assert!(counts.a.get() > a_before, "A repaints its pressed state");
    assert_eq!(counts.b.get(), b_before, "clicking A re-rendered B");
}

#[gpui::test]
fn drag_starts_from_cached_view(cx: &mut TestAppContext) {
    let (_, cx) = open(cx, Body::Drag);

    cx.simulate_mouse_down(point(px(IN_A), px(IN_A)), LEFT, Modifiers::default());
    let away = point(px(IN_A + 30.), px(IN_A + 30.));
    cx.simulate_mouse_move(away, LEFT, Modifiers::default());
    assert!(cx.update(|_, cx| cx.has_active_drag()), "on_drag in cached A starts a drag");

    cx.simulate_mouse_up(away, LEFT, Modifiers::default());
    assert!(!cx.update(|_, cx| cx.has_active_drag()), "mouse up ends the drag");
}
