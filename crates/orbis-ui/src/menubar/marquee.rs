use std::time::Instant;

pub const ITEM_HEIGHT: f64 = 22.0;
pub const MAX_ITEM_WIDTH: f64 = 192.0;
pub const ICON_ZONE_W: f64 = 17.0;
pub const RIGHT_PAD: f64 = 6.0;
pub const TEXT_VIEWPORT_MAX: f64 = MAX_ITEM_WIDTH - ICON_ZONE_W - RIGHT_PAD;
pub const LOOP_GAP: f64 = 38.0;
pub const FADE_PT: f64 = 10.0;

const START_PAUSE_SECS: f64 = 1.4;
const SCROLL_PT_PER_SEC: f64 = 26.0;
const MAX_LABEL_CHARS: usize = 200;

fn clean_segment(raw: &str) -> String {
    raw.trim().chars().filter(|c| !c.is_control()).take(MAX_LABEL_CHARS).collect()
}

pub fn format_now_playing(title: &str, artist: &str) -> String {
    let t = clean_segment(title);
    let a = clean_segment(artist);
    let joined = match (t.is_empty(), a.is_empty()) {
        (false, false) => format!("{t} — {a}"),
        (false, true) => t,
        (true, false) => a,
        (true, true) => String::new(),
    };
    if joined.chars().count() > MAX_LABEL_CHARS {
        let mut s: String = joined.chars().take(MAX_LABEL_CHARS - 1).collect();
        s.push('…');
        s
    } else {
        joined
    }
}

pub struct MarqueeState {
    pub text: String,
    pub text_width: f64,
    elapsed_secs: f64,
    last_tick: Instant,
}

impl Default for MarqueeState {
    fn default() -> Self {
        Self::new()
    }
}

impl MarqueeState {
    pub fn new() -> Self {
        Self {
            text: String::new(),
            text_width: 0.0,
            elapsed_secs: 0.0,
            last_tick: Instant::now(),
        }
    }

    pub fn clear(&mut self) {
        self.text.clear();
        self.text_width = 0.0;
        self.elapsed_secs = 0.0;
    }

    pub fn set_text(&mut self, text: String, text_width: f64, now: Instant) {
        self.text = text;
        self.text_width = if text_width.is_finite() { text_width.clamp(0.0, 2048.0) } else { 0.0 };
        self.elapsed_secs = 0.0;
        self.last_tick = now;
    }

    pub fn is_scrolling(&self) -> bool {
        self.text_width > TEXT_VIEWPORT_MAX
    }

    pub fn item_width(&self) -> f64 {
        if self.is_scrolling() {
            MAX_ITEM_WIDTH
        } else {
            (ICON_ZONE_W + self.text_width + RIGHT_PAD).ceil().clamp(44.0, MAX_ITEM_WIDTH)
        }
    }

    pub fn cycle_width(&self) -> f64 {
        self.text_width + LOOP_GAP
    }

    pub fn advance(&mut self, now: Instant) -> f64 {
        let dt = now.saturating_duration_since(self.last_tick).as_secs_f64().min(0.25);
        self.last_tick = now;
        if !self.is_scrolling() {
            return 0.0;
        }
        let cycle = self.cycle_width();
        let scroll_secs = cycle / SCROLL_PT_PER_SEC;
        let total_loop = START_PAUSE_SECS + scroll_secs;
        self.elapsed_secs = (self.elapsed_secs + dt) % total_loop;
        if self.elapsed_secs <= START_PAUSE_SECS {
            0.0
        } else {
            ((self.elapsed_secs - START_PAUSE_SECS) * SCROLL_PT_PER_SEC).min(cycle)
        }
    }
}

/// Applies smooth alpha fade on left and right edges of the scrolling text viewport
/// inside a premultiplied 32-bit RGBA bitmap with explicit `row_stride` bytes per row,
/// leaving the fixed music note icon untouched.
pub fn apply_edge_fade_strided(
    rgba: &mut [u8],
    px_w: usize,
    px_h: usize,
    row_stride: usize,
    clip_left_px: usize,
    clip_right_px: usize,
    fade_px: usize,
) {
    if fade_px == 0 || px_w == 0 || px_h == 0 || row_stride < px_w * 4 || clip_right_px <= clip_left_px {
        return;
    }
    let left = clip_left_px.min(px_w);
    let right = clip_right_px.min(px_w);
    let span = right.saturating_sub(left);
    let f = fade_px.min(span / 2);
    if f == 0 {
        return;
    }
    for y in 0..px_h {
        let row = y * row_stride;
        for i in 0..f {
            let factor = ((i * 255) / f) as u16;
            scale_pixel(rgba, row + (left + i) * 4, factor);
            scale_pixel(rgba, row + (right - 1 - i) * 4, factor);
        }
    }
}

#[inline]
fn scale_pixel(rgba: &mut [u8], idx: usize, factor: u16) {
    if idx + 3 < rgba.len() {
        for c in 0..4 {
            rgba[idx + c] = ((u16::from(rgba[idx + c]) * factor) / 255) as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn formats_now_playing_cleanly() {
        assert_eq!(format_now_playing("Blue Hour", "Ryuichi"), "Blue Hour — Ryuichi");
        assert_eq!(format_now_playing("Solo Track", "  "), "Solo Track");
        assert_eq!(format_now_playing("", "Artist"), "Artist");
    }

    #[test]
    fn marquee_dwells_then_scrolls_and_loops() {
        let t0 = Instant::now();
        let mut m = MarqueeState::new();
        m.set_text("Short".into(), 60.0, t0);
        assert!(!m.is_scrolling());
        assert_eq!(m.advance(t0 + Duration::from_secs(3)), 0.0);

        m.set_text("Very Long Audiophile Track Title — Artist".into(), 260.0, t0);
        assert!(m.is_scrolling());
        assert_eq!(m.item_width(), MAX_ITEM_WIDTH);
        // Dwell inside first 1.4s stays at 0.0.
        let mut t = t0;
        for _ in 0..5 {
            t += Duration::from_millis(200);
            assert_eq!(m.advance(t), 0.0);
        }
        // Advancing past 1.4s starts scrolling smoothly.
        for _ in 0..4 {
            t += Duration::from_millis(200);
            let _ = m.advance(t);
        }
        assert!(m.advance(t + Duration::from_millis(200)) > 10.0);
    }

    #[test]
    fn edge_fade_tapers_viewport_edges_and_preserves_icon_zone() {
        let (w, h, stride) = (40, 2, 40 * 4 + 16);
        let mut buf = vec![255_u8; stride * h];
        apply_edge_fade_strided(&mut buf, w, h, stride, 10, 38, 6);
        // Left icon zone (<10) stays untouched on both rows despite 16-byte stride padding.
        assert_eq!(buf[5 * 4 + 3], 255);
        assert_eq!(buf[stride + 5 * 4 + 3], 255);
        // Viewport left edge (10) fades to 0, center (24) stays 255, right edge (37) fades to 0.
        assert_eq!(buf[10 * 4 + 3], 0);
        assert!(buf[13 * 4 + 3] > 80 && buf[13 * 4 + 3] < 200);
        assert_eq!(buf[24 * 4 + 3], 255);
        assert_eq!(buf[37 * 4 + 3], 0);
        assert_eq!(buf[stride + 10 * 4 + 3], 0);
        assert_eq!(buf[stride + 37 * 4 + 3], 0);
    }
}
