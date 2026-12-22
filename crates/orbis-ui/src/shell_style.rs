//! Applies `orbis-shell` `StyleSpec` and Layout v2 box props onto GPUI elements.

use crate::cover::Turn;
use crate::shell_canvas::Beat;
use crate::shell_motion::Tween;
use crate::theme::{Palette, parse_hex_rgba};
use gpui::{
    AlignItems, AlignSelf, BoxShadow, Corners, CursorStyle, DefiniteLength, Div, FontWeight, Hsla, JustifyContent, Pixels, Rgba, SharedString, StyleRefinement,
    Styled, linear_color_stop, linear_gradient, point, px, relative,
};
use orbis_deck::{BackgroundSpec, NodePadding, NodeProps, SemanticColors, ShadowSpec};
use orbis_shell::{AnimClock, AnimProp, AnimSample, AnimSpec, ShadowLayer, StyleSpec, UiNodeSpec, resolve_color};

/// Resolves a semantic token (`surface`, `$accent`) or hex literal to a color.
pub fn color(value: &str, colors: &SemanticColors) -> Option<Rgba> {
    parse_hex_rgba(resolve_color(value, colors))
}

type PxSetter<E> = (Option<f32>, fn(E, Pixels) -> E);
type PartSetter<E> = (Option<f32>, fn(E, DefiniteLength) -> E);

/// Applies a mod `StyleSpec` (logical px, scaled by zoom) onto `el`; `mono` is what the font `mono` stands for.
pub fn apply_style<E: Styled>(mut el: E, s: &StyleSpec, c: &SemanticColors, mono: &SharedString, p: Palette) -> E {
    let z = |v: f32| p.px(v);
    let on = |b: Option<bool>| b == Some(true);
    let tint = |v: &Option<String>| v.as_deref().and_then(|v| color(v, c));
    if on(s.flex) {
        el = el.flex();
    }
    if on(s.flex_1) {
        el = el.flex_1();
    }
    if s.grid_cols.is_some() || s.grid_rows.is_some() {
        el = el.grid();
    }
    el = match s.flex_dir.as_deref() {
        Some("row") => el.flex_row(),
        Some("col" | "column") => el.flex_col(),
        Some("row_reverse") => el.flex_row_reverse(),
        Some("col_reverse") => el.flex_col_reverse(),
        _ => el,
    };
    if on(s.flex_wrap) {
        el = el.flex_wrap();
    }
    if on(s.size_full) {
        el = el.size_full();
    }
    if on(s.w_full) {
        el = el.w_full();
    }
    if on(s.h_full) {
        el = el.h_full();
    }
    let lengths: [PxSetter<E>; 35] = [
        (s.w, |e, v| e.w(v)),
        (s.h, |e, v| e.h(v)),
        (s.min_w, |e, v| e.min_w(v)),
        (s.min_h, |e, v| e.min_h(v)),
        (s.max_w, |e, v| e.max_w(v)),
        (s.max_h, |e, v| e.max_h(v)),
        (s.flex_basis, |e, v| e.flex_basis(v)),
        // The whole before its sides: the later one wins.
        (s.gap, |e, v| e.gap(v)),
        (s.gap_x, |e, v| e.gap_x(v)),
        (s.gap_y, |e, v| e.gap_y(v)),
        (s.p, |e, v| e.p(v)),
        (s.px, |e, v| e.px(v)),
        (s.py, |e, v| e.py(v)),
        (s.pt, |e, v| e.pt(v)),
        (s.pb, |e, v| e.pb(v)),
        (s.pl, |e, v| e.pl(v)),
        (s.pr, |e, v| e.pr(v)),
        (s.m, |e, v| e.m(v)),
        (s.mx, |e, v| e.mx(v)),
        (s.my, |e, v| e.my(v)),
        (s.mt, |e, v| e.mt(v)),
        (s.mb, |e, v| e.mb(v)),
        (s.ml, |e, v| e.ml(v)),
        (s.mr, |e, v| e.mr(v)),
        (s.border, |e, v| e.border(v)),
        (s.border_t, |e, v| e.border_t(v)),
        (s.border_b, |e, v| e.border_b(v)),
        (s.border_l, |e, v| e.border_l(v)),
        (s.border_r, |e, v| e.border_r(v)),
        (s.top, |e, v| e.top(v)),
        (s.right, |e, v| e.right(v)),
        (s.bottom, |e, v| e.bottom(v)),
        (s.left, |e, v| e.left(v)),
        (s.rounded, |e, v| e.rounded(v)),
        (s.text_size, |e, v| e.text_size(v)),
    ];
    for (val, set) in lengths {
        if let Some(v) = val {
            el = set(el, z(v));
        }
    }
    if on(s.rounded_full) {
        el = el.rounded_full();
    }
    let corners: [PxSetter<E>; 4] = [
        (s.rounded_tl, |e, v| e.rounded_tl(v)),
        (s.rounded_tr, |e, v| e.rounded_tr(v)),
        (s.rounded_bl, |e, v| e.rounded_bl(v)),
        (s.rounded_br, |e, v| e.rounded_br(v)),
    ];
    for (val, set) in corners {
        if let Some(v) = val {
            el = set(el, z(v));
        }
    }
    if let Some(part) = s.percent.as_deref() {
        let parts: [PartSetter<E>; 11] = [
            (part.w, |e, v| e.w(v)),
            (part.h, |e, v| e.h(v)),
            (part.min_w, |e, v| e.min_w(v)),
            (part.min_h, |e, v| e.min_h(v)),
            (part.max_w, |e, v| e.max_w(v)),
            (part.max_h, |e, v| e.max_h(v)),
            (part.flex_basis, |e, v| e.flex_basis(v)),
            (part.top, |e, v| e.top(v)),
            (part.right, |e, v| e.right(v)),
            (part.bottom, |e, v| e.bottom(v)),
            (part.left, |e, v| e.left(v)),
        ];
        for (val, set) in parts {
            if let Some(v) = val {
                el = set(el, relative(v / 100.0));
            }
        }
    }
    el = match s.items.as_deref() {
        Some("start") => el.items_start(),
        Some("center") => el.items_center(),
        Some("end") => el.items_end(),
        Some("baseline") => el.items_baseline(),
        _ => el,
    };
    el = match s.justify.as_deref() {
        Some("start") => el.justify_start(),
        Some("center") => el.justify_center(),
        Some("end") => el.justify_end(),
        Some("between") => el.justify_between(),
        Some("around") => el.justify_around(),
        _ => el,
    };
    if let Some(col) = tint(&s.bg) {
        el = el.bg(col);
    }
    if let Some(g) = &s.gradient
        && let (Some(a), Some(b)) = (color(&g.from, c), color(&g.to, c))
    {
        el = el.bg(linear_gradient(g.angle.unwrap_or(180.0), linear_color_stop(a, 0.0), linear_color_stop(b, 1.0)));
    }
    if let Some(col) = tint(&s.border_color) {
        el = el.border_color(col);
    }
    if on(s.border_dashed) {
        el = el.border_dashed();
    }
    el = match s.shadow.as_deref() {
        Some("none") => el.shadow_none(),
        Some("sm") => el.shadow_sm(),
        Some("lg") => el.shadow_lg(),
        Some("xl") => el.shadow_xl(),
        Some(_) => el.shadow_md(),
        None => el,
    };
    if !s.shadows.is_empty() {
        let layer = |l: &ShadowLayer| BoxShadow {
            color: tint(&l.color).map_or_else(|| gpui::black().opacity(0.35), Hsla::from),
            offset: point(z(l.x), z(l.y)),
            blur_radius: z(l.blur),
            spread_radius: z(l.spread),
        };
        el = el.shadow(s.shadows.iter().take(MAX_SHADOWS).map(layer).collect());
    }
    if let Some(o) = s.opacity {
        el = el.opacity(o);
    }
    if let Some(w) = s.font_weight.as_deref() {
        let weight = match w {
            "bold" => Some(FontWeight::BOLD),
            "semibold" => Some(FontWeight::SEMIBOLD),
            "medium" => Some(FontWeight::MEDIUM),
            _ => w.parse::<f32>().ok().map(FontWeight),
        };
        if let Some(weight) = weight {
            el = el.font_weight(weight);
        }
    }
    if let Some(col) = tint(&s.text_color) {
        el = el.text_color(col);
    }
    if let Some(f) = &s.font_family {
        el = el.font_family(if f == "mono" { mono.clone() } else { f.clone().into() });
    }
    if on(s.italic) {
        el = el.italic();
    }
    if on(s.underline) {
        el = el.underline();
    }
    if on(s.line_through) {
        el = el.line_through();
    }
    el = match s.text_align.as_deref() {
        Some("left") => el.text_left(),
        Some("center") => el.text_center(),
        Some("right") => el.text_right(),
        _ => el,
    };
    if let Some(v) = s.line_height {
        el = el.line_height(relative(v));
    }
    if let Some(n) = s.line_clamp {
        el = el.line_clamp(usize::from(n));
    }
    if on(s.nowrap) {
        el = el.whitespace_nowrap();
    }
    if on(s.truncate) {
        el = el.truncate();
    }
    if s.overflow.as_deref() == Some("hidden") {
        el = el.overflow_hidden();
    }
    el = match s.position.as_deref() {
        Some("absolute") => el.absolute(),
        Some("relative") => el.relative(),
        _ => el,
    };
    if let Some(cur) = s.cursor.as_deref().and_then(cursor) {
        el = el.cursor(cur);
    }
    if let Some(n) = s.col_span {
        el = el.col_span(n);
    }
    if let Some(n) = s.row_span {
        el = el.row_span(n);
    }
    // What GPUI has no builder for, or only one with a fixed value.
    let st = el.style();
    st.flex_grow = s.flex_grow.or(st.flex_grow);
    st.flex_shrink = s.flex_shrink.or(st.flex_shrink);
    if s.aspect.is_some_and(|a| a > 0.0) {
        st.aspect_ratio = s.aspect;
    }
    st.grid_cols = s.grid_cols.or(st.grid_cols);
    st.grid_rows = s.grid_rows.or(st.grid_rows);
    if s.items.as_deref() == Some("stretch") {
        st.align_items = Some(AlignItems::Stretch);
    }
    if s.justify.as_deref() == Some("evenly") {
        st.justify_content = Some(JustifyContent::SpaceEvenly);
    }
    st.align_self = match s.align_self.as_deref() {
        Some("start") => Some(AlignSelf::FlexStart),
        Some("center") => Some(AlignSelf::Center),
        Some("end") => Some(AlignSelf::FlexEnd),
        Some("stretch") => Some(AlignSelf::Stretch),
        _ => st.align_self,
    };
    el
}

/// Each layer is blurred on its own.
const MAX_SHADOWS: usize = 6;

fn cursor(name: &str) -> Option<CursorStyle> {
    Some(match name {
        "default" => CursorStyle::Arrow,
        "pointer" => CursorStyle::PointingHand,
        "text" => CursorStyle::IBeam,
        "crosshair" => CursorStyle::Crosshair,
        "grab" => CursorStyle::OpenHand,
        "grabbing" => CursorStyle::ClosedHand,
        "ew-resize" => CursorStyle::ResizeLeftRight,
        "ns-resize" => CursorStyle::ResizeUpDown,
        "not-allowed" => CursorStyle::OperationNotAllowed,
        "none" => CursorStyle::None,
        _ => return None,
    })
}

/// The corners `apply_style` gives the node's box, for the pictures in it: a box cannot clip its children round.
pub fn corners(s: &StyleSpec, p: Palette) -> Corners<Pixels> {
    let all = if s.rounded_full == Some(true) { px(9999.0) } else { p.px(s.rounded.unwrap_or(0.0)) };
    let of = |v: Option<f32>| v.map_or(all, |v| p.px(v));
    Corners { top_left: of(s.rounded_tl), top_right: of(s.rounded_tr), bottom_right: of(s.rounded_br), bottom_left: of(s.rounded_bl) }
}

/// Applies Layout v2 node box props (padding, gap, background, border, radius, shadow).
pub fn apply_node_box(mut el: Div, n: &NodeProps, c: &SemanticColors, p: Palette) -> Div {
    match n.padding {
        Some(NodePadding::Uniform(v)) => el = el.p(p.px(v)),
        Some(NodePadding::Symmetric([y, x])) => el = el.py(p.px(y)).px(p.px(x)),
        None => {}
    }
    if let Some(g) = n.gap {
        el = el.gap(p.px(g));
    }
    match &n.background {
        Some(BackgroundSpec::Solid(v)) => {
            if let Some(col) = color(v, c) {
                el = el.bg(col);
            }
        }
        Some(BackgroundSpec::Gradient { gradient, angle }) => {
            if let (Some(a), Some(b)) = (color(&gradient[0], c), color(&gradient[1], c)) {
                let (a, b) = (linear_color_stop(a, 0.0), linear_color_stop(b, 1.0));
                el = el.bg(linear_gradient(*angle, a, b));
            }
        }
        // shortcut: image backgrounds are not painted yet; add when a shipped theme needs one.
        Some(BackgroundSpec::Image { .. }) | None => {}
    }
    if let Some(b) = &n.border {
        el = el.border(px(b.width * p.m.zoom));
        if let Some(col) = color(&b.color, c) {
            el = el.border_color(col);
        }
    }
    if let Some(r) = n.radius {
        el = el.rounded(p.r(r)).overflow_hidden();
    }
    if matches!(&n.shadow, Some(ShadowSpec::Enabled(true) | ShadowSpec::Preset(_))) {
        el = el.shadow_lg();
    }
    el
}

/// Flex weight for `{ weight }` sized children.
pub fn flex_weight<E: Styled>(mut el: E, weight: f32) -> E {
    let st = el.style();
    st.flex_grow = Some(weight.max(0.0));
    st.flex_shrink = Some(1.0);
    el.flex_basis(relative(0.0))
}

/// What moves of one element in this frame, beyond its style.
pub(crate) struct Moved {
    /// The text of the current `frames` step.
    pub frame: Option<String>,
    pub turn: Turn,
}

/// Puts this frame's animations of `node`, its element being `id`, onto `st`.
pub(crate) fn apply_anims(st: &mut StyleRefinement, node: &UiNodeSpec, tweens: &[Tween], beat: &Beat, p: Palette) -> Moved {
    let mut out = Moved { frame: None, turn: Turn { degrees: node.style.rotate.unwrap_or(0.0), scale: node.style.scale.unwrap_or(1.0) } };
    for t in tweens {
        if let Some(v) = t.at(beat.ms) {
            set_prop(st, &mut out.turn, t.prop, v, p);
        }
    }
    let levels = beat.levels();
    for anim in node.anims.iter().filter(|a| !matches!(a, AnimSpec::Transition { .. })) {
        match levels.sample(anim).unwrap_or_else(|| AnimClock::sample(anim, beat.ms)) {
            AnimSample::Frame(s) => out.frame = Some(s),
            AnimSample::RotationDeg(d) => out.turn.degrees = d,
            AnimSample::Scalar { prop, value } => set_prop(st, &mut out.turn, prop, [value, 0.0, 0.0, 0.0], p),
        }
    }
    out
}

/// `v` is a number in its first place, or a colour's red, green, blue and alpha.
fn set_prop(st: &mut StyleRefinement, turn: &mut Turn, prop: AnimProp, v: [f32; 4], p: Palette) {
    let tint = || Hsla::from(Rgba { r: v[0], g: v[1], b: v[2], a: v[3] });
    match prop {
        AnimProp::Opacity => st.opacity = Some(v[0].clamp(0.0, 1.0)),
        AnimProp::Width => st.size.width = Some(p.px(v[0]).into()),
        AnimProp::Height => st.size.height = Some(p.px(v[0]).into()),
        AnimProp::Left => st.inset.left = Some(p.px(v[0]).into()),
        AnimProp::Top => st.inset.top = Some(p.px(v[0]).into()),
        AnimProp::Rotation => turn.degrees = v[0],
        AnimProp::Scale => turn.scale = v[0],
        AnimProp::Bg => st.background = Some(tint().into()),
        AnimProp::TextColor => st.text.get_or_insert_with(Default::default).color = Some(tint()),
        AnimProp::BorderColor => st.border_color = Some(tint()),
    }
}
