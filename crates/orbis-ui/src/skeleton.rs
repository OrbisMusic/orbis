use crate::theme::Palette;
use gpui::{AnyElement, Background, Div, IntoElement, ParentElement, Rgba, Styled, div, linear_color_stop, linear_gradient, relative};

/// Horizontal gradient endpoints `(start, end)` tuned for both light and dark canvases.
pub fn skeleton_tone(p: Palette) -> (Rgba, Rgba) {
    let is_light = (p.canvas.r + p.canvas.g + p.canvas.b) > 1.5;
    let (a_start, a_end) = if is_light { (0.085, 0.035) } else { (0.11, 0.04) };
    (Rgba { a: a_start, ..p.ink }, Rgba { a: a_end, ..p.ink })
}

/// Horizontal gradient fill for any skeleton block.
pub fn skeleton_fill(p: Palette) -> Background {
    let (start, end) = skeleton_tone(p);
    linear_gradient(90.0, linear_color_stop(start, 0.0), linear_color_stop(end, 1.0))
}

/// Base skeleton surface with a subtle horizontal gradient; caller sizes and rounds it.
pub fn skeleton_box(p: Palette) -> Div {
    div().bg(skeleton_fill(p))
}

/// Fixed-width skeleton bar in scaled pixels.
pub fn skeleton_bar_px(w: f32, h: f32, p: Palette) -> Div {
    skeleton_box(p).w(p.px(w)).h(p.px(h)).rounded(p.r(5.0))
}

/// Percentage-width skeleton bar inside a flex cell.
pub fn skeleton_bar_pct(pct: f32, h: f32, p: Palette) -> Div {
    skeleton_box(p).w(relative(pct / 100.0)).max_w_full().h(p.px(h)).rounded(p.r(5.0))
}

/// Wraps skeleton rows with a vertical gradient fade into the active theme canvas.
pub fn skeleton_fade_list(rows: impl IntoIterator<Item = AnyElement>, p: Palette) -> AnyElement {
    let clear = Rgba { a: 0.0, ..p.canvas };
    div()
        .relative()
        .w_full()
        .flex()
        .flex_col()
        .children(rows)
        .child(div().absolute().inset_0().bg(linear_gradient(180.0, linear_color_stop(clear, 0.0), linear_color_stop(p.canvas, 1.0))))
        .into_any_element()
}

/// Wraps horizontal skeleton cards with a right-edge gradient fade into the active theme canvas.
pub fn skeleton_fade_row(items: impl IntoIterator<Item = AnyElement>, gap: f32, p: Palette) -> AnyElement {
    let clear = Rgba { a: 0.0, ..p.canvas };
    div()
        .relative()
        .flex_1()
        .min_w_0()
        .overflow_hidden()
        .flex()
        .items_start()
        .gap(p.px(gap))
        .children(items)
        .child(div().absolute().inset_0().bg(linear_gradient(90.0, linear_color_stop(clear, 0.0), linear_color_stop(p.canvas, 1.0))))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::skeleton_tone;
    use crate::theme::Palette;
    use orbis_types::{ColorMode, DeckThemeId};

    #[test]
    fn skeleton_tone_adapts_to_light_and_dark_modes() {
        let dark = Palette::from_theme(DeckThemeId::ObsidianLavender, ColorMode::Dark);
        let light = Palette::from_theme(DeckThemeId::ObsidianLavender, ColorMode::Light);
        let (ds, de) = skeleton_tone(dark);
        let (ls, le) = skeleton_tone(light);
        assert!(ds.a > de.a && ls.a > le.a);
        assert_ne!(ds.r, ls.r);
    }
}
