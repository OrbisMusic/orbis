use gpui::{
    App, Bounds, Element, ElementId, GlobalElementId, Hsla, InspectorElementId, IntoElement,
    LayoutId, Path, Pixels, Point, Style, Window, point, px,
};
use std::time::{Duration, Instant};

const VIEWBOX: f32 = 24.0;
const MORPH_DURATION: Duration = Duration::from_millis(220);

type Quad = [(f32, f32); 4];

// YouTube-style 2-quad split morph in a 24x24 viewBox:
// Play triangle splits vertically down the center into two symmetric Pause bars.
const PLAY_LEFT: Quad = [(6.4, 3.9), (13.0, 7.95), (13.0, 16.05), (6.4, 20.1)];
const PLAY_RIGHT: Quad = [(13.0, 7.95), (19.6, 12.0), (19.6, 12.0), (13.0, 16.05)];
const PAUSE_LEFT: Quad = [(5.4, 4.1), (9.8, 4.1), (9.8, 19.9), (5.4, 19.9)];
const PAUSE_RIGHT: Quad = [(14.2, 4.1), (18.6, 4.1), (18.6, 19.9), (14.2, 19.9)];

pub fn play_pause_icon(
    id: impl Into<ElementId>,
    is_playing: bool,
    size_px: f32,
    color: impl Into<Hsla>,
) -> PlayPauseIcon {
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
        let progress = window.with_element_state(global_id.unwrap(), |prev: Option<MorphState>, window| {
            let mut state = prev.unwrap_or_else(|| MorphState::snapped(is_playing, now));
            if state.advance(is_playing, now) {
                window.request_animation_frame();
            }
            (state.progress, state)
        });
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
        _: &mut App,
    ) {
        if f32::from(bounds.size.width) > 0.0 && f32::from(bounds.size.height) > 0.0 {
            window.paint_path(build_morph_path(bounds, *progress), self.color);
        }
    }
}

/// Material/YouTube standard easing: cubic-bezier(0.4, 0.0, 0.2, 1.0).
fn ease_standard(t: f32) -> f32 {
    if t <= 0.0 { return 0.0; }
    if t >= 1.0 { return 1.0; }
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

fn map_pt(bounds: Bounds<Pixels>, (vx, vy): (f32, f32)) -> Point<Pixels> {
    let sx = f32::from(bounds.size.width) / VIEWBOX;
    let sy = f32::from(bounds.size.height) / VIEWBOX;
    point(bounds.origin.x + px(vx * sx), bounds.origin.y + px(vy * sy))
}

fn push_solid_tri(path: &mut Path<Pixels>, a: Point<Pixels>, b: Point<Pixels>, c: Point<Pixels>) {
    let s = point(0.0, 1.0);
    path.push_triangle((a, b, c), (s, s, s));
}

fn push_quad(path: &mut Path<Pixels>, bounds: Bounds<Pixels>, q: Quad) {
    let [p0, p1, p2, p3] = q.map(|pt| map_pt(bounds, pt));
    push_solid_tri(path, p0, p1, p2);
    push_solid_tri(path, p0, p2, p3);
}

fn build_morph_path(bounds: Bounds<Pixels>, progress: f32) -> Path<Pixels> {
    let t = progress.clamp(0.0, 1.0);
    // At rest in Play, paint a single seamless triangle to avoid any interior MSAA crack.
    if t <= 0.001 {
        let (p0, p1, p2) = (map_pt(bounds, PLAY_LEFT[0]), map_pt(bounds, PLAY_RIGHT[1]), map_pt(bounds, PLAY_LEFT[3]));
        let mut path = Path::new(p0);
        push_solid_tri(&mut path, p0, p1, p2);
        return path;
    }
    let (left, right) = morph_quads(t);
    let mut path = Path::new(map_pt(bounds, left[0]));
    push_quad(&mut path, bounds, left);
    push_quad(&mut path, bounds, right);
    path
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::size;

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
    fn build_morph_path_handles_full_range() {
        let bounds = Bounds { origin: point(px(10.0), px(20.0)), size: size(px(16.0), px(16.0)) };
        for t in [0.0, 0.0005, 0.25, 0.5, 0.75, 1.0] {
            let _ = build_morph_path(bounds, t);
        }
    }
}
