use crate::region_views::Dirty;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Bounds, Context, InteractiveElement, IntoElement, MouseButton, MouseDownEvent, ParentElement, Styled, canvas, div, fill, point, px, size,
};

/// Most hairline bars the seek bar draws; the play head moves one bar at a time.
pub const MAX_WAVE_COLS: usize = 260;

pub fn render_waveform_seekbar(wave_bars: Vec<u8>, progress: f32, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let entity_wave = cx.entity().downgrade();
    div()
        .id("wave-seek-hitbox")
        .flex_1()
        .h(p.px(30.0))
        .cursor_pointer()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                if let Some(b) = this.wave_bounds
                    && b.size.width > px(0.0)
                {
                    let ratio = (ev.position.x - b.origin.x) / b.size.width;
                    if ratio.is_finite() {
                        let rel_x = ratio.clamp(0.0, 1.0);
                        let dur = this.current_track().map(|t| t.duration).unwrap_or(0.0);
                        this.seek_to(f64::from(rel_x) * dur);
                        this.invalidate(Dirty::ClockSecond, cx);
                    }
                }
            }),
        )
        .child(
            canvas(
                move |bounds, _, cx| {
                    let _ = entity_wave.update(cx, |app, _| app.wave_bounds = Some(bounds));
                },
                move |bounds, _, window, _| {
                    let w = f32::from(bounds.size.width);
                    let h = f32::from(bounds.size.height);
                    if w <= 2.0 || wave_bars.is_empty() {
                        return;
                    }
                    // Fine hairline bars: one every ~3.6px, 1.6px wide.
                    let cols = ((w / 3.6) as usize).clamp(48, MAX_WAVE_COLS);
                    let max_v = f32::from(*wave_bars.iter().max().unwrap_or(&1).max(&1));
                    let step = w / cols as f32;
                    let bar_w = (step * 0.44).clamp(1.2, 2.0);
                    let head = ((progress.clamp(0.0, 1.0) * cols as f32) as usize).min(cols - 1);
                    for i in 0..cols {
                        let sample_idx = (i * wave_bars.len()) / cols;
                        let norm = f32::from(wave_bars[sample_idx]) / max_v;
                        let is_head = i == head && progress > 0.0;
                        let bar_h = (norm.powf(1.25) * (h - 2.0)).max(3.0);
                        let bw = bar_w;
                        let x = f32::from(bounds.origin.x) + (i as f32 + 0.5) * step - bw * 0.5;
                        let y = f32::from(bounds.origin.y) + (h - bar_h) * 0.5;
                        let color = if is_head {
                            p.ink
                        } else if i < head {
                            p.accent
                        } else {
                            p.wave_idle
                        };
                        window.paint_quad(fill(Bounds { origin: point(px(x), px(y)), size: size(px(bw), px(bar_h)) }, color).corner_radii(p.px(bw * 0.5)));
                    }
                },
            )
            .size_full(),
        )
        .into_any_element()
}
