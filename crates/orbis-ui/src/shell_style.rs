//! Applies `orbis-shell` `StyleSpec` and Layout v2 box props onto GPUI elements.

use crate::theme::{Palette, parse_hex_rgba};
use gpui::{
    CursorStyle, Div, FontWeight, Rgba, Styled, linear_color_stop, linear_gradient, px, relative,
};
use orbis_deck::{BackgroundSpec, NodePadding, NodeProps, SemanticColors, ShadowSpec};
use orbis_shell::{AnimClock, AnimProp, AnimSample, AnimSpec, StyleSpec, resolve_color};

/// Resolves a semantic token (`surface`, `$accent`) or hex literal to a color.
pub fn color(value: &str, colors: &SemanticColors) -> Option<Rgba> {
    parse_hex_rgba(resolve_color(value, colors))
}

/// Applies a mod `StyleSpec` (logical px, scaled by zoom) onto `el`.
pub fn apply_style<E: Styled>(mut el: E, s: &StyleSpec, c: &SemanticColors, p: Palette) -> E {
    let z = |v: f32| p.px(v);
    let on = |b: Option<bool>| b == Some(true);
    if on(s.flex) {
        el = el.flex();
    }
    if on(s.flex_1) {
        el = el.flex_1();
    }
    match s.flex_dir.as_deref() {
        Some("row") => el = el.flex_row(),
        Some("col" | "column") => el = el.flex_col(),
        _ => {}
    }
    if on(s.flex_wrap) {
        el = el.flex_wrap();
    }
    if let Some(v) = s.flex_shrink {
        el.style().flex_shrink = Some(v);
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
    let sizes: [(Option<f32>, fn(E, gpui::Pixels) -> E); 6] = [
        (s.w, |e, v| e.w(v)),
        (s.h, |e, v| e.h(v)),
        (s.min_w, |e, v| e.min_w(v)),
        (s.min_h, |e, v| e.min_h(v)),
        (s.max_w, |e, v| e.max_w(v)),
        (s.max_h, |e, v| e.max_h(v)),
    ];
    for (val, set) in sizes {
        if let Some(v) = val {
            el = set(el, z(v));
        }
    }
    el = match s.items.as_deref() {
        Some("start") => el.items_start(),
        Some("center") => el.items_center(),
        Some("end") => el.items_end(),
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
    let spacing: [(Option<f32>, fn(E, gpui::Pixels) -> E); 13] = [
        (s.gap, |e, v| e.gap(v)),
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
        (s.border, |e, v| e.border(v)),
        (s.rounded, |e, v| e.rounded(v)),
    ];
    for (val, set) in spacing {
        if let Some(v) = val {
            el = set(el, z(v));
        }
    }
    if let Some(col) = s.bg.as_deref().and_then(|v| color(v, c)) {
        el = el.bg(col);
    }
    if let Some(g) = &s.gradient
        && let (Some(a), Some(b)) = (color(&g.from, c), color(&g.to, c))
    {
        let stops = (linear_color_stop(a, 0.0), linear_color_stop(b, 1.0));
        el = el.bg(linear_gradient(g.angle.unwrap_or(180.0), stops.0, stops.1));
    }
    if let Some(col) = s.border_color.as_deref().and_then(|v| color(v, c)) {
        el = el.border_color(col);
    }
    if on(s.rounded_full) {
        el = el.rounded_full();
    }
    if s.shadow.is_some() {
        el = el.shadow_md();
    }
    if let Some(o) = s.opacity {
        el = el.opacity(o);
    }
    if let Some(v) = s.text_size {
        el = el.text_size(z(v));
    }
    if let Some(w) = s.font_weight.as_deref().and_then(|w| w.parse::<f32>().ok()) {
        el = el.font_weight(FontWeight(w));
    } else if s.font_weight.as_deref() == Some("bold") {
        el = el.font_weight(FontWeight::BOLD);
    }
    if let Some(col) = s.text_color.as_deref().and_then(|v| color(v, c)) {
        el = el.text_color(col);
    }
    if let Some(f) = &s.font_family {
        el = el.font_family(f.clone());
    }
    if on(s.truncate) {
        el = el.truncate();
    }
    el = match s.overflow.as_deref() {
        Some("hidden") => el.overflow_hidden(),
        _ => el,
    };
    if s.position.as_deref() == Some("absolute") {
        el = el.absolute();
    } else if s.position.as_deref() == Some("relative") {
        el = el.relative();
    }
    let insets: [(Option<f32>, fn(E, gpui::Pixels) -> E); 4] = [
        (s.top, |e, v| e.top(v)),
        (s.right, |e, v| e.right(v)),
        (s.bottom, |e, v| e.bottom(v)),
        (s.left, |e, v| e.left(v)),
    ];
    for (val, set) in insets {
        if let Some(v) = val {
            el = set(el, z(v));
        }
    }
    if s.cursor.as_deref() == Some("pointer") {
        el = el.cursor(CursorStyle::PointingHand);
    }
    el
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
    if matches!(
        &n.shadow,
        Some(ShadowSpec::Enabled(true) | ShadowSpec::Preset(_))
    ) {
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

/// Samples native animations: scalar props apply to `el`; returns (frame text, rotation deg).
pub fn apply_anims(
    el: &mut gpui::Stateful<gpui::Div>,
    anims: &[AnimSpec],
    elapsed_ms: u64,
    p: Palette,
) -> (Option<String>, Option<f32>) {
    let (mut frame, mut rot) = (None, None);
    for anim in anims {
        let transition = matches!(anim, AnimSpec::Transition { .. });
        match AnimClock::sample(anim, elapsed_ms) {
            AnimSample::Frame(s) => frame = Some(s),
            AnimSample::RotationDeg(d) => rot = Some(d),
            AnimSample::Scalar { prop, value } => {
                let st = el.style();
                match prop {
                    AnimProp::Opacity => st.opacity = Some(value.clamp(0.0, 1.0)),
                    // Transition samples are 0..1 progress, meaningful only for opacity.
                    _ if transition => {}
                    AnimProp::Width => st.size.width = Some(p.px(value).into()),
                    AnimProp::Height => st.size.height = Some(p.px(value).into()),
                    AnimProp::Left => st.inset.left = Some(p.px(value).into()),
                    AnimProp::Top => st.inset.top = Some(p.px(value).into()),
                    AnimProp::Rotation => rot = Some(value),
                }
            }
        }
    }
    (frame, rot)
}
