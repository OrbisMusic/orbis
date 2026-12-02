use gpui::{
    App, Bounds, Element, ElementId, GlobalElementId, Hsla, InspectorElementId, IntoElement, LayoutId, Pixels, Style, TransformationMatrix, Window, px,
};
use std::time::{Duration, Instant};

const VIEWBOX: f32 = 24.0;
const MORPH_DURATION: Duration = Duration::from_millis(220);
/// The morph is drawn as one of these pre-generated SVG frames (each rasterized once into the
/// sprite atlas), never as a vector path: any `paint_path` makes GPUI allocate full-window MSAA
/// textures (~105 MB, see the orbis patch in vendor/gpui metal_renderer.rs) mid-animation.
const MORPH_FRAMES: u32 = 24;
const FRAME_PREFIX: &str = "icons/morph-";

type Quad = [(f32, f32); 4];

// YouTube-style 2-quad split morph in a 24x24 viewBox:
// Play triangle splits vertically down the center into two symmetric Pause bars.
const PLAY_LEFT: Quad = [(5.0, 2.2), (13.1, 7.1), (13.1, 16.9), (5.0, 21.8)];
const PLAY_RIGHT: Quad = [(13.1, 7.1), (21.2, 12.0), (21.2, 12.0), (13.1, 16.9)];
const PAUSE_LEFT: Quad = [(4.2, 2.6), (9.6, 2.6), (9.6, 21.4), (4.2, 21.4)];
const PAUSE_RIGHT: Quad = [(14.4, 2.6), (19.8, 2.6), (19.8, 21.4), (14.4, 21.4)];

pub fn play_pause_icon(id: impl Into<ElementId>, is_playing: bool, size_px: f32, color: impl Into<Hsla>) -> PlayPauseIcon {
    PlayPauseIcon { id: id.into(), is_playing, size_px, color: color.into() }
}

pub struct PlayPauseIcon {
    id: ElementId,
    is_playing: bool,
    size_px: f32,
    color: Hsla,
}

#[derive(Clone, Copy)]
struct MorphState {
    target: bool,
    from: f32,
    progress: f32,
    started_at: Instant,
    duration: Duration,
}

impl MorphState {
    fn snapped(is_playing: bool, now: Instant) -> Self {
        let p = if is_playing { 1.0 } else { 0.0 };
        Self { target: is_playing, from: p, progress: p, started_at: now, duration: Duration::ZERO }
    }

    fn advance(&mut self, is_playing: bool, now: Instant) -> bool {
        if self.target != is_playing {
            self.from = self.progress;
            self.target = is_playing;
            self.started_at = now;
            let to = if is_playing { 1.0 } else { 0.0 };
            let dist = (to - self.from).abs();
            self.duration = MORPH_DURATION.mul_f32(dist.sqrt().max(0.25));
        }
        if self.duration.is_zero() {
            return false;
        }
        let to = if self.target { 1.0 } else { 0.0 };
        let elapsed = now.saturating_duration_since(self.started_at).as_secs_f32();
        let raw = (elapsed / self.duration.as_secs_f32()).clamp(0.0, 1.0);
        if raw < 1.0 {
            self.progress = self.from + (to - self.from) * ease_standard(raw);
            true
        } else {
            self.progress = to;
            self.duration = Duration::ZERO;
            false
        }
    }
}

impl IntoElement for PlayPauseIcon {
    type Element = Self;
    fn into_element(self) -> Self::Element {
        self
    }
}

impl Element for PlayPauseIcon {
    type RequestLayoutState = f32;
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        global_id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let now = Instant::now();
        let is_playing = self.is_playing;
        // `id()` is always Some, so gpui always passes a global id; without one there is no state to animate.
        let progress = match global_id {
            Some(global_id) => window.with_element_state(global_id, |prev: Option<MorphState>, window| {
                let mut state = prev.unwrap_or_else(|| MorphState::snapped(is_playing, now));
                if state.advance(is_playing, now) {
                    window.request_animation_frame();
                }
                (state.progress, state)
            }),
            None => MorphState::snapped(is_playing, now).progress,
        };
        let mut style = Style::default();
        style.size.width = px(self.size_px).into();
        style.size.height = px(self.size_px).into();
        style.flex_shrink = 0.0;
        (window.request_layout(style, [], cx), progress)
    }

    fn prepaint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, _: Bounds<Pixels>, _: &mut f32, _: &mut Window, _: &mut App) {}

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        progress: &mut Self::RequestLayoutState,
        _: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        if f32::from(bounds.size.width) <= 0.0 || f32::from(bounds.size.height) <= 0.0 {
            return;
        }
        let frame = (progress.clamp(0.0, 1.0) * MORPH_FRAMES as f32).round() as u32;
        let svg = format!("{FRAME_PREFIX}{frame}.svg");
        let _ = window.paint_svg(bounds, svg.into(), TransformationMatrix::unit(), self.color, cx);
    }
}

/// Material/YouTube standard easing: cubic-bezier(0.4, 0.0, 0.2, 1.0).
fn ease_standard(t: f32) -> f32 {
    if t <= 0.0 {
        return 0.0;
    }
    if t >= 1.0 {
        return 1.0;
    }
    let mut u = t;
    for _ in 0..6 {
        let x = ((1.6 * u - 1.8) * u + 1.2) * u;
        let dx = (4.8 * u - 3.6) * u + 1.2;
        u = (u - (x - t) / dx).clamp(0.0, 1.0);
    }
    u * u * (3.0 - 2.0 * u)
}

fn lerp_quad(a: Quad, b: Quad, t: f32) -> Quad {
    std::array::from_fn(|i| (a[i].0 + (b[i].0 - a[i].0) * t, a[i].1 + (b[i].1 - a[i].1) * t))
}

fn morph_quads(t: f32) -> (Quad, Quad) {
    let t = t.clamp(0.0, 1.0);
    (lerp_quad(PLAY_LEFT, PAUSE_LEFT, t), lerp_quad(PLAY_RIGHT, PAUSE_RIGHT, t))
}

/// SVG bytes for `icons/morph-<frame>.svg` (frame `0..=MORPH_FRAMES`), served by `OrbisAssets`.
pub fn morph_frame_svg(asset_path: &str) -> Option<Vec<u8>> {
    let frame: u32 = asset_path.strip_prefix(FRAME_PREFIX)?.strip_suffix(".svg")?.parse().ok()?;
    if frame > MORPH_FRAMES {
        return None;
    }
    let quad = |q: Quad| format!("M{} {}L{} {}L{} {}L{} {}Z", q[0].0, q[0].1, q[1].0, q[1].1, q[2].0, q[2].1, q[3].0, q[3].1);
    let d = if frame == 0 {
        // At rest in Play, one seamless triangle (no seam between the two halves).
        let (a, b, c) = (PLAY_LEFT[0], PLAY_RIGHT[1], PLAY_LEFT[3]);
        format!("M{} {}L{} {}L{} {}Z", a.0, a.1, b.0, b.1, c.0, c.1)
    } else {
        let (left, right) = morph_quads(frame as f32 / MORPH_FRAMES as f32);
        format!("{}{}", quad(left), quad(right))
    };
    Some(format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {VIEWBOX} {VIEWBOX}" fill="black"><path d="{d}"/></svg>"#).into_bytes())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn ease_standard_boundaries_and_monotonicity() {
        assert_eq!(ease_standard(0.0), 0.0);
        assert_eq!(ease_standard(1.0), 1.0);
        let mid = ease_standard(0.5);
        assert!(mid > 0.7 && mid < 0.85, "expected fast-out-slow-in midpoint, got {mid}");
        let mut prev = 0.0;
        for i in 1..=20 {
            let cur = ease_standard(i as f32 / 20.0);
            assert!(cur >= prev);
            prev = cur;
        }
    }

    #[test]
    fn play_and_pause_quads_match_geometry_invariants() {
        let (pl, pr) = morph_quads(0.0);
        assert_eq!(pl[1], pr[0]);
        assert_eq!(pl[2], pr[3]);
        assert_eq!(pr[1], pr[2]);
        let (ql, qr) = morph_quads(1.0);
        assert!(((ql[1].0 - ql[0].0) - (qr[1].0 - qr[0].0)).abs() < 1e-4);
        assert!(((ql[0].0 + qr[1].0) * 0.5 - 12.0).abs() < 1e-4);
    }

    #[test]
    fn morph_state_snaps_on_mount_and_reverses_mid_flight() {
        let t0 = Instant::now();
        let mut state = MorphState::snapped(false, t0);
        assert_eq!(state.progress, 0.0);
        assert!(!state.advance(false, t0));
        assert!(state.advance(true, t0));
        let mid_time = t0 + Duration::from_millis(80);
        assert!(state.advance(true, mid_time));
        let mid_p = state.progress;
        assert!(mid_p > 0.0 && mid_p < 1.0);
        assert!(state.advance(false, mid_time));
        assert!((state.progress - mid_p).abs() < 1e-5);
        assert!(!state.advance(false, mid_time + Duration::from_secs(1)));
        assert_eq!(state.progress, 0.0);
    }

    #[test]
    fn morph_frames_parse_as_svg_and_reject_out_of_range() {
        for f in 0..=MORPH_FRAMES {
            let svg = String::from_utf8(morph_frame_svg(&format!("icons/morph-{f}.svg")).expect("frame in range")).unwrap();
            assert!(svg.starts_with("<svg") && svg.contains(r#"d="M"#) && !svg.contains("NaN"), "{svg}");
        }
        assert!(morph_frame_svg(&format!("icons/morph-{}.svg", MORPH_FRAMES + 1)).is_none());
        assert!(morph_frame_svg("icons/morph-x.svg").is_none());
    }
}
