//! Paints the Float Amp and Cobalt Amp windows: the pictures are rasterised once, in the background, and everything else is quads and text.

use super::Skin;
use super::float::{Align, Area, Float, Op, Spacing, Text};
use super::float_art::Sprite;
use crate::theme_metrics::DEFAULT_UI_FONT;
use gpui::{
    App, BorderStyle, Bounds, ContentMask, Corners, FontWeight, Image, ImageFormat, IntoElement, PathBuilder, Pixels, Point, RenderImage, ShapedLine, Styled,
    TextRun, Window, canvas, font, linear_color_stop, linear_gradient, point, px, quad, rgb, size,
};
use std::collections::HashMap;
use std::sync::Arc;

/// Picture pixels per skin pixel: sharp at double size on a Retina display.
const SCALE: f32 = 4.0;

pub type Sprites = Arc<HashMap<Sprite, Arc<RenderImage>>>;

/// Rasterises every picture of `skin` (about 7 MB); `render` is gpui's SVG renderer. Slow, so not on the UI thread.
pub fn rasterize(skin: Skin, render: impl Fn(Image) -> anyhow::Result<Arc<RenderImage>>) -> Sprites {
    let one = |s: Sprite| Some((s, render_svg(s.svg(SCALE), &render)?));
    Arc::new(Sprite::all(skin).into_iter().filter_map(one).collect())
}

/// One picture at the size it names.
pub(crate) fn render_svg(svg: String, render: impl Fn(Image) -> anyhow::Result<Arc<RenderImage>>) -> Option<Arc<RenderImage>> {
    let img = render(Image::from_bytes(ImageFormat::Svg, svg.into_bytes())).ok()?;
    let (size, mut px) = (img.size(0), img.as_bytes(0)?.to_vec());
    // The renderer answers premultiplied RGBA; gpui paints straight BGRA.
    for p in px.as_chunks_mut::<4>().0 {
        p.swap(0, 2);
        let a = u16::from(p[3]).max(1);
        for c in &mut p[..3] {
            *c = (u16::from(*c) * 255 / a).min(255) as u8;
        }
    }
    let img = image::RgbaImage::from_raw(size.width.0 as u32, size.height.0 as u32, px)?;
    Some(Arc::new(RenderImage::new([image::Frame::new(img)])))
}

/// Draws `art` at `scale`; pictures are left out until they are ready.
pub fn paint(art: Float, scale: f32, sprites: Option<Sprites>) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, _, window, cx| {
            let at = |[x, y, w, h]: Area| {
                let p = |v: f32| px(v * scale);
                Bounds::new(point(bounds.origin.x + p(x), bounds.origin.y + p(y)), size(p(w), p(h)))
            };
            for op in art.0 {
                match op {
                    Op::Sprite(s, area) => image(s, at(area), sprites.as_ref(), window),
                    Op::Tile(s, area) => window.with_content_mask(Some(ContentMask { bounds: at(area) }), |window| {
                        let ([x, y, w, _], (sw, sh)) = (area, s.size());
                        for i in 0..(w / sw).ceil().max(0.0) as i32 {
                            image(s, at([x + i as f32 * sw, y, sw, sh]), sprites.as_ref(), window);
                        }
                    }),
                    Op::Box { area, radii: (t, b), top, bottom, line } => {
                        let most = area[2].min(area[3]) / 2.0;
                        let (t, b) = (px(t.min(most) * scale), px(b.min(most) * scale));
                        let radii = Corners { top_left: t, top_right: t, bottom_right: b, bottom_left: b };
                        let (color, width) = line.unwrap_or((0, 0.0));
                        let fill = linear_gradient(180.0, linear_color_stop(rgb(top), 0.0), linear_color_stop(rgb(bottom), 1.0));
                        window.paint_quad(quad(at(area), radii, fill, px(width * scale), rgb(color), BorderStyle::Solid));
                    }
                    Op::Text(t) => {
                        let [ox, oy] = [bounds.origin.x, bounds.origin.y];
                        let origin = point(ox + px(t.x * scale), oy + px(t.y * scale));
                        match t.clip {
                            Some(w) => {
                                let room = at([t.x, t.y - t.size, w, t.size * 2.0]);
                                window.with_content_mask(Some(ContentMask { bounds: room }), |window| text(&t, origin, scale, window, cx));
                            }
                            None => text(&t, origin, scale, window, cx),
                        }
                    }
                    Op::Curve(points, color, width) => {
                        let mut path = PathBuilder::stroke(px(width * scale));
                        for (i, (x, y)) in points.into_iter().enumerate() {
                            let p = at([x, y, 0.0, 0.0]).origin;
                            if i == 0 { path.move_to(p) } else { path.line_to(p) }
                        }
                        if let Ok(path) = path.build() {
                            window.paint_path(path, rgb(color));
                        }
                    }
                }
            }
        },
    )
    .absolute()
    .size_full()
}

fn image(s: Sprite, bounds: Bounds<Pixels>, sprites: Option<&Sprites>, window: &mut Window) {
    if let Some(img) = sprites.and_then(|m| m.get(&s)) {
        let _ = window.paint_image(bounds, Corners::default(), img.clone(), 0, false);
    }
}

/// Paints `t` with the middle of its capitals on `origin`.
fn text(t: &Text, origin: Point<Pixels>, scale: f32, window: &mut Window, cx: &mut App) {
    let mut face = font(DEFAULT_UI_FONT);
    face.weight = FontWeight(t.weight);
    let em = px(t.size * scale);
    let shape = |s: String, window: &Window| {
        let run = TextRun { len: s.len(), font: face.clone(), color: rgb(t.color).into(), background_color: None, underline: None, strikethrough: None };
        window.text_system().shape_line(s.into(), em, &[run], None)
    };
    // SF's capitals are 0.705 em tall.
    let mut put = |line: &ShapedLine, x: Pixels, window: &mut Window| {
        let _ = line.paint(point(x, origin.y + em * 0.3525 - line.ascent), line.ascent + line.descent, window, cx);
    };
    let start = |w: Pixels| match t.align {
        Align::Left => origin.x,
        Align::Center => origin.x - w / 2.0,
        Align::Right => origin.x - w,
    };
    let (track, cell) = match t.spacing {
        Spacing::Font => {
            let line = shape(t.text.clone(), window);
            put(&line, start(line.width), window);
            return;
        }
        Spacing::Track(v) => (px(v * scale), None),
        Spacing::Cell(v) => (px(0.0), Some(px(v * scale))),
    };
    let letters: Vec<ShapedLine> = t.text.chars().map(|c| shape(c.to_string(), window)).collect();
    let room = |l: &ShapedLine| cell.unwrap_or(l.width + track);
    let mut x = start(letters.iter().fold(px(0.0), |w, l| w + room(l)) - track);
    for l in &letters {
        put(l, x + cell.map_or(px(0.0), |c| (c - l.width) / 2.0), window);
        x += room(l);
    }
}
