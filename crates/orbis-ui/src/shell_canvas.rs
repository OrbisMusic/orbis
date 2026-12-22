//! Paints mods' `canvas` pictures: quads where the shape allows, tessellated paths otherwise, with the numbers of now.

use crate::shell_style::color;
use gpui::{
    App, Background, BorderStyle, Bounds, ContentMask, FillOptions, FillRule, FontWeight, Hsla, IntoElement, LineCap, LineJoin, Path, PathBuilder, PathStyle,
    Pixels, Point, SharedString, StrokeOptions, Styled, TextRun, Window, canvas, linear_color_stop, linear_gradient, point, px, quad, size, transparent_black,
};
use orbis_deck::SemanticColors;
use orbis_shell::{AudioLevels, CanvasOp, CanvasOps, Ink, Num, PaintSpec, SpectrumLook, visit_ops};
use std::cell::RefCell;
use std::f32::consts::TAU;
use std::rc::Rc;
use usvg::tiny_skia_path::{PathSegment as Seg, Point as Dot};

/// The moment a frame is drawn at: the animation clock and the music.
pub(crate) struct Beat {
    pub ms: u64,
    pub channels: [f32; 2],
    pub speakers: [f32; 2],
    pub spectrum: Vec<u8>,
    pub position: f32,
}

impl Beat {
    pub fn levels(&self) -> AudioLevels<'_> {
        AudioLevels { channels: self.channels, speakers: self.speakers, spectrum: &self.spectrum, position: self.position }
    }
}

/// All the numbers an outline depends on: while they stay the same, so does its tessellation.
type Key = [f32; 10];

struct Made {
    key: Key,
    fill: Option<Path<Pixels>>,
    stroke: Option<Path<Pixels>>,
}

/// One canvas, with what is worked out once per picture.
pub(crate) struct Picture {
    ops: CanvasOps,
    colors: Rc<SemanticColors>,
    /// The outlines of its `path` steps, in order.
    paths: Vec<Vec<Seg>>,
    /// Tessellated outlines by step.
    made: RefCell<Vec<Option<Made>>>,
}

impl Picture {
    pub fn new(ops: CanvasOps, colors: Rc<SemanticColors>) -> Self {
        let (mut steps, mut paths) = (0, Vec::new());
        visit_ops(&ops, &mut |op| {
            steps += 1;
            if let CanvasOp::Path { d, .. } = op {
                paths.push(parse_path(d));
            }
        });
        Self { ops, colors, paths, made: RefCell::new((0..steps).map(|_| None).collect()) }
    }
}

/// The element that paints `picture` over its whole box.
pub(crate) fn render(picture: Rc<Picture>, beat: Rc<Beat>, zoom: f32) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, (), window, cx| {
            let at = At { x: f32::from(bounds.origin.x), y: f32::from(bounds.origin.y), turn: 0.0, scale: zoom, opacity: 1.0 };
            window.with_content_mask(Some(ContentMask { bounds }), |window| {
                let mut made = picture.made.borrow_mut();
                let mut painter = Painter { pic: &picture, levels: beat.levels(), ms: beat.ms, made: &mut made, step: 0, path: 0 };
                painter.run(&picture.ops, at, window, cx);
            });
        },
    )
    .size_full()
}

/// Where a group stands: its origin in the window, how it is turned (radians) and scaled, and how solid it is.
#[derive(Clone, Copy)]
struct At {
    x: f32,
    y: f32,
    turn: f32,
    scale: f32,
    opacity: f32,
}

impl At {
    fn point(self, x: f32, y: f32) -> Point<Pixels> {
        let (sin, cos) = self.turn.sin_cos();
        point(px(self.x + self.scale * (x * cos - y * sin)), px(self.y + self.scale * (x * sin + y * cos)))
    }

    fn is_upright(self) -> bool {
        self.turn.abs() < 1e-4
    }
}

struct Painter<'a> {
    pic: &'a Picture,
    levels: AudioLevels<'a>,
    ms: u64,
    made: &'a mut Vec<Option<Made>>,
    /// Steps and `path` steps passed so far.
    step: usize,
    path: usize,
}

impl Painter<'_> {
    fn num(&self, n: &Num) -> f32 {
        n.at(self.ms, &self.levels)
    }

    fn nums<const N: usize>(&self, list: [&Num; N]) -> [f32; N] {
        list.map(|n| self.num(n))
    }

    fn run(&mut self, ops: &[CanvasOp], at: At, window: &mut Window, cx: &mut App) {
        for op in ops {
            let step = self.step;
            self.step += 1;
            match op {
                CanvasOp::Rect { x, y, w, h, r, paint } => {
                    let [x, y, w, h, r] = self.nums([x, y, w, h, r]);
                    self.rect(step, [x, y, w, h], r, paint, at, window);
                }
                CanvasOp::Circle { x, y, r, paint } => {
                    let [x, y, r] = self.nums([x, y, r]);
                    // Round all over, it looks the same however it is turned.
                    let c = at.point(x, y);
                    let still = At { x: f32::from(c.x), y: f32::from(c.y), turn: 0.0, ..at };
                    self.rect(step, [-r, -r, r * 2.0, r * 2.0], r, paint, still, window);
                }
                CanvasOp::Line { x1, y1, x2, y2, paint } => {
                    let ends = self.nums([x1, y1, x2, y2]);
                    self.line(step, ends, paint, at, window);
                }
                CanvasOp::Arc { x, y, r, from, to, paint } => {
                    let [x, y, r, from, to] = self.nums([x, y, r, from, to]);
                    self.outline(step, &[x, y, r, from, to], paint, at, window, |filled| {
                        let mut segs = arc(x, y, r, from, to);
                        if filled && (to - from).abs() < 360.0 {
                            segs.extend([Seg::LineTo(Dot::from_xy(x, y)), Seg::Close]);
                        }
                        segs
                    });
                }
                CanvasOp::Path { paint, .. } => {
                    let segs = self.pic.paths.get(self.path);
                    self.path += 1;
                    if let Some(segs) = segs.filter(|s| !s.is_empty()) {
                        self.outline(step, &[], paint, at, window, |_| segs.clone());
                    }
                }
                CanvasOp::Text { value, x, y, size, color, align, weight, font } => {
                    let [x, y, size] = self.nums([x, y, size]);
                    let size = size * at.scale;
                    let Some(ink) = self.flat(color, at).filter(|_| size > 0.5 && !value.is_empty()) else { continue };
                    let mut face = window.text_style().font();
                    if let Some(name) = font {
                        face.family = name.clone().into();
                    }
                    if let Some(w) = weight {
                        face.weight = FontWeight(*w);
                    }
                    // One line: shaping refuses more.
                    let text: SharedString = if value.contains('\n') { value.replace('\n', " ").into() } else { value.clone().into() };
                    let run = TextRun { len: text.len(), font: face, color: ink, background_color: None, underline: None, strikethrough: None };
                    let line = window.text_system().shape_line(text, px(size), &[run], None);
                    let shift = match align.as_deref() {
                        Some("center") => 0.5,
                        Some("right") => 1.0,
                        _ => 0.0,
                    };
                    let (p, height) = (at.point(x, y), px(size * 1.4));
                    let _ = line.paint(point(p.x - line.width * shift, p.y - height / 2.0), height, window, cx);
                }
                CanvasOp::Spectrum { x, y, w, h, bars, gap, r, inner, look, paint } => {
                    let [x, y, w, h, gap, r, inner] = self.nums([x, y, w, h, gap, r, inner]);
                    self.spectrum(step, [x, y, w, h], *bars, [gap, r, inner], *look, paint, at, window);
                }
                CanvasOp::Group { x, y, rotate, scale, opacity, ops } => {
                    let [x, y, rotate, scale, opacity] = self.nums([x, y, rotate, scale, opacity]);
                    let to = at.point(x, y);
                    let inner = At {
                        x: f32::from(to.x),
                        y: f32::from(to.y),
                        turn: at.turn + rotate.to_radians(),
                        scale: at.scale * scale.max(0.0),
                        opacity: at.opacity * opacity.clamp(0.0, 1.0),
                    };
                    self.run(ops, inner, window, cx);
                }
            }
        }
    }

    fn ink(&self, ink: &Ink, at: At) -> Option<Background> {
        let bg: Background = match ink {
            Ink::Color(c) => color(c, &self.pic.colors)?.into(),
            Ink::Gradient(g) => linear_gradient(
                g.angle.unwrap_or(180.0) + at.turn.to_degrees(),
                linear_color_stop(color(&g.from, &self.pic.colors)?, 0.0),
                linear_color_stop(color(&g.to, &self.pic.colors)?, 1.0),
            ),
        };
        Some(bg.opacity(at.opacity))
    }

    /// One colour for what cannot take a gradient: its first.
    fn flat(&self, ink: &Ink, at: At) -> Option<Hsla> {
        let (Ink::Color(name) | Ink::Gradient(orbis_shell::GradientSpec { from: name, .. })) = ink;
        Some(Hsla::from(color(name, &self.pic.colors)?).opacity(at.opacity))
    }

    fn rect(&mut self, step: usize, [x, y, w, h]: [f32; 4], r: f32, paint: &PaintSpec, at: At, window: &mut Window) {
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        let r = r.clamp(0.0, w.min(h) / 2.0);
        if !at.is_upright() || !paint.dash.is_empty() || matches!(paint.stroke, Some(Ink::Gradient(_))) {
            self.outline(step, &[x, y, w, h, r], paint, at, window, |_| rounded_rect(x, y, w, h, r));
            return;
        }
        let line = paint.stroke.as_ref().and_then(|s| self.flat(s, at));
        // The outline runs along the middle of the edge, as it does for every other shape.
        let width = if line.is_some() { self.num(&paint.width).max(0.0) * at.scale } else { 0.0 };
        let (from, radius) = (at.point(x, y), if r > 0.0 { r * at.scale + width / 2.0 } else { 0.0 });
        let bounds = Bounds::new(point(from.x - px(width / 2.0), from.y - px(width / 2.0)), size(px(w * at.scale + width), px(h * at.scale + width)));
        let fill = paint.fill.as_ref().and_then(|f| self.ink(f, at)).unwrap_or_else(|| transparent_black().into());
        window.paint_quad(quad(bounds, px(radius), fill, px(width), line.unwrap_or_else(transparent_black), BorderStyle::default()));
    }

    fn line(&mut self, step: usize, [x1, y1, x2, y2]: [f32; 4], paint: &PaintSpec, at: At, window: &mut Window) {
        let straight = x1 == x2 || y1 == y2;
        if !straight || !at.is_upright() || !paint.dash.is_empty() {
            self.outline(step, &[x1, y1, x2, y2], paint, at, window, |_| vec![Seg::MoveTo(Dot::from_xy(x1, y1)), Seg::LineTo(Dot::from_xy(x2, y2))]);
            return;
        }
        let Some(ink) = paint.stroke.as_ref().and_then(|s| self.ink(s, at)) else { return };
        let half = self.num(&paint.width).max(0.0) / 2.0;
        // Round ends reach past the line's own.
        let over = |along: bool| if along && !paint.round { 0.0 } else { half };
        let (ox, oy) = (over(y1 == y2), over(x1 == x2));
        let (from, to) = (at.point(x1.min(x2) - ox, y1.min(y2) - oy), at.point(x1.max(x2) + ox, y1.max(y2) + oy));
        let radius = if paint.round { half * at.scale } else { 0.0 };
        window.paint_quad(quad(Bounds::from_corners(from, to), px(radius), ink, px(0.0), transparent_black(), BorderStyle::default()));
    }

    #[allow(clippy::too_many_arguments)]
    fn spectrum(
        &mut self,
        step: usize,
        [x, y, w, h]: [f32; 4],
        bars: u8,
        [gap, r, inner]: [f32; 3],
        look: SpectrumLook,
        paint: &PaintSpec,
        at: At,
        window: &mut Window,
    ) {
        let n = bars.max(1);
        let slot = w / f32::from(n);
        let levels = self.levels;
        let level = |i: u8| levels.band(i, n).clamp(0.0, 1.0);
        match look {
            SpectrumLook::Bars | SpectrumLook::Mirror => {
                let wide = (slot - gap).max(0.5);
                for i in 0..n {
                    let tall = (level(i) * h).max(1.0);
                    let top = if look == SpectrumLook::Bars { y + h - tall } else { y + (h - tall) / 2.0 };
                    let bar = [x + slot * f32::from(i) + (slot - wide) / 2.0, top, wide, tall];
                    self.rect(step, bar, r, paint, at, window);
                }
            }
            SpectrumLook::Line => {
                let top = |i: u8| Dot::from_xy(x + slot * (f32::from(i) + 0.5), y + h * (1.0 - level(i)));
                let tops: Vec<Dot> = (0..n).map(top).collect();
                // The line is another with every frame.
                self.made[step] = None;
                self.outline(step, &[], paint, at, window, |filled| through(&tops, filled.then_some(y + h)));
            }
            SpectrumLook::Ring => {
                let (cx, cy) = (x + w / 2.0, y + h / 2.0);
                let reach = (w.min(h) / 2.0 - inner).max(0.0);
                let spokes: Vec<Seg> = (0..n)
                    .flat_map(|i| {
                        let (sin, cos) = (TAU * f32::from(i) / f32::from(n)).sin_cos();
                        let out = inner + (level(i) * reach).max(1.0);
                        [Seg::MoveTo(Dot::from_xy(cx + inner * sin, cy - inner * cos)), Seg::LineTo(Dot::from_xy(cx + out * sin, cy - out * cos))]
                    })
                    .collect();
                let wide = (TAU * inner / f32::from(n) - gap).max(0.5);
                let spoke = PaintSpec { fill: None, stroke: paint.fill.clone().or_else(|| paint.stroke.clone()), width: Num::Fixed(wide), ..paint.clone() };
                self.made[step] = None;
                self.outline(step, &[], &spoke, at, window, |_| spokes.clone());
            }
        }
    }

    /// Fills and strokes the outline `segs(filled)`, which depends on `nums` alone.
    fn outline(&mut self, step: usize, nums: &[f32], paint: &PaintSpec, at: At, window: &mut Window, segs: impl Fn(bool) -> Vec<Seg>) {
        let width = self.num(&paint.width).max(0.0) * at.scale;
        let mut key: Key = [0.0; 10];
        key[..5].copy_from_slice(&[at.x, at.y, at.turn, at.scale, width]);
        key[5..5 + nums.len()].copy_from_slice(nums);
        if self.made[step].as_ref().is_none_or(|m| m.key != key) {
            let fill = paint.fill.as_ref().and_then(|_| {
                let style = PathStyle::Fill(FillOptions::default().with_fill_rule(FillRule::NonZero));
                trace(PathBuilder::default().with_style(style), &segs(true), at)
            });
            let stroke = paint.stroke.as_ref().filter(|_| width > 0.0).and_then(|_| {
                let (cap, join) = if paint.round { (LineCap::Round, LineJoin::Round) } else { (LineCap::Butt, LineJoin::Miter) };
                let style = PathStyle::Stroke(StrokeOptions::default().with_line_width(width).with_line_cap(cap).with_line_join(join));
                let pen = PathBuilder::default().with_style(style);
                // A dash of no length would never come to the end of the line.
                let dash: Vec<Pixels> = paint.dash.iter().take(16).map(|d| px((d * at.scale).max(0.5))).collect();
                trace(if dash.is_empty() { pen } else { pen.dash_array(&dash) }, &segs(false), at)
            });
            self.made[step] = Some(Made { key, fill, stroke });
        }
        let Some(made) = &self.made[step] else { return };
        for (path, ink) in [(&made.fill, &paint.fill), (&made.stroke, &paint.stroke)] {
            if let (Some(path), Some(ink)) = (path, ink.as_ref().and_then(|i| self.ink(i, at))) {
                window.paint_path(path.clone(), ink);
            }
        }
    }
}

fn trace(mut pen: PathBuilder, segs: &[Seg], at: At) -> Option<Path<Pixels>> {
    let to = |p: Dot| at.point(p.x, p.y);
    for seg in segs {
        match *seg {
            Seg::MoveTo(p) => pen.move_to(to(p)),
            Seg::LineTo(p) => pen.line_to(to(p)),
            Seg::QuadTo(c, p) => pen.curve_to(to(p), to(c)),
            Seg::CubicTo(a, b, p) => pen.cubic_bezier_to(to(p), to(a), to(b)),
            Seg::Close => pen.close(),
        }
    }
    pen.build().ok()
}

/// How far a cubic curve's handles reach for an arc of `turn` radians, in radii.
fn handle(turn: f32) -> f32 {
    4.0 / 3.0 * (turn / 4.0).tan()
}

/// Part of a circle, from and to degrees clockwise from 12 o'clock; never more than once around.
fn arc(x: f32, y: f32, r: f32, from: f32, to: f32) -> Vec<Seg> {
    let sweep = (to - from).clamp(-360.0, 360.0).to_radians();
    let parts = (sweep.abs() / (TAU / 4.0) - 1e-3).ceil().max(1.0);
    let (each, k) = (sweep / parts, handle(sweep / parts) * r);
    let on = |a: f32| (x + r * a.sin(), y - r * a.cos());
    let mut a = from.to_radians();
    let start = on(a);
    let mut out = vec![Seg::MoveTo(Dot::from_xy(start.0, start.1))];
    for _ in 0..parts as u32 {
        let b = a + each;
        let ((x0, y0), (x1, y1)) = (on(a), on(b));
        out.push(Seg::CubicTo(Dot::from_xy(x0 + k * a.cos(), y0 + k * a.sin()), Dot::from_xy(x1 - k * b.cos(), y1 - k * b.sin()), Dot::from_xy(x1, y1)));
        a = b;
    }
    out
}

fn rounded_rect(x: f32, y: f32, w: f32, h: f32, r: f32) -> Vec<Seg> {
    let dot = Dot::from_xy;
    let (x1, y1, k) = (x + w, y + h, r * (1.0 - handle(TAU / 4.0)));
    vec![
        Seg::MoveTo(dot(x + r, y)),
        Seg::LineTo(dot(x1 - r, y)),
        Seg::CubicTo(dot(x1 - k, y), dot(x1, y + k), dot(x1, y + r)),
        Seg::LineTo(dot(x1, y1 - r)),
        Seg::CubicTo(dot(x1, y1 - k), dot(x1 - k, y1), dot(x1 - r, y1)),
        Seg::LineTo(dot(x + r, y1)),
        Seg::CubicTo(dot(x + k, y1), dot(x, y1 - k), dot(x, y1 - r)),
        Seg::LineTo(dot(x, y + r)),
        Seg::CubicTo(dot(x, y + k), dot(x + k, y), dot(x + r, y)),
        Seg::Close,
    ]
}

/// A smooth line through `dots`; with a `floor`, the shape between the line and that height.
fn through(dots: &[Dot], floor: Option<f32>) -> Vec<Seg> {
    let (Some(first), Some(last)) = (dots.first(), dots.last()) else { return Vec::new() };
    let mut out = vec![Seg::MoveTo(*first)];
    // Each dot pulls the line towards it; the line passes half way between neighbours.
    out.extend(dots.windows(2).map(|d| Seg::QuadTo(d[0], Dot::from_xy(f32::midpoint(d[0].x, d[1].x), f32::midpoint(d[0].y, d[1].y)))));
    out.push(Seg::LineTo(*last));
    if let Some(y) = floor {
        out.extend([Seg::LineTo(Dot::from_xy(last.x, y)), Seg::LineTo(Dot::from_xy(first.x, y)), Seg::Close]);
    }
    out
}

/// The outline an SVG path's `d` describes; empty when it cannot be read.
fn parse_path(d: &str) -> Vec<Seg> {
    if d.contains(['"', '<', '&']) {
        return Vec::new();
    }
    let svg = format!(r##"<svg xmlns="http://www.w3.org/2000/svg" width="1" height="1"><path stroke="#000" d="{d}"/></svg>"##);
    let Ok(tree) = usvg::Tree::from_str(&svg, &usvg::Options::default()) else { return Vec::new() };
    let mut found = Vec::new();
    for node in tree.root().children() {
        if let usvg::Node::Path(path) = node {
            found.extend(path.data().segments());
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn end(segs: &[Seg]) -> (f32, f32) {
        match segs.last() {
            Some(Seg::CubicTo(_, _, p) | Seg::LineTo(p)) => (p.x.round(), p.y.round()),
            _ => (f32::NAN, f32::NAN),
        }
    }

    #[test]
    fn an_arc_runs_clockwise_from_the_top() {
        let quarter = arc(100.0, 100.0, 50.0, 0.0, 90.0);
        assert_eq!((quarter.len(), end(&quarter)), (2, (150.0, 100.0)));
        assert_eq!(end(&arc(100.0, 100.0, 50.0, 0.0, -90.0)), (50.0, 100.0));
        let round = arc(100.0, 100.0, 50.0, 0.0, 1000.0);
        assert_eq!((round.len(), end(&round)), (5, (100.0, 50.0)));
    }

    #[test]
    fn a_path_is_read_and_a_broken_one_is_nothing() {
        assert_eq!(end(&parse_path("M0 0 H10 V20")), (10.0, 20.0));
        assert!(parse_path("not a path").is_empty() && parse_path("M0 0\"/><script/>").is_empty());
    }

    #[test]
    fn a_group_turns_about_its_own_origin() {
        let at = At { x: 10.0, y: 20.0, turn: 90.0_f32.to_radians(), scale: 2.0, opacity: 1.0 };
        let p = at.point(5.0, 0.0);
        assert!((f32::from(p.x) - 10.0).abs() < 1e-3 && (f32::from(p.y) - 30.0).abs() < 1e-3);
    }
}
