use orbis_types::AudioTargetInfo;
use std::time::Instant;

mod render;
#[cfg(test)]
mod tests;

pub use render::render_output_picker;

const EXPAND_SECS: f32 = 0.24;
const COLLAPSE_SECS: f32 = 0.19;

pub struct OutputPickerState {
    pub open: bool,
    from: f32,
    pub progress: f32,
    started_at: Instant,
    pub devices: Vec<AudioTargetInfo>,
}

impl Default for OutputPickerState {
    fn default() -> Self {
        Self::new()
    }
}

impl OutputPickerState {
    pub fn new() -> Self {
        Self { open: false, from: 0.0, progress: 0.0, started_at: Instant::now(), devices: Vec::new() }
    }

    pub fn set_open(&mut self, open: bool, devices: Option<Vec<AudioTargetInfo>>) {
        if let Some(list) = devices {
            self.devices = list;
        }
        if self.open == open {
            return;
        }
        let (cur, _) = self.eval_at(Instant::now());
        self.from = cur;
        self.progress = cur;
        self.open = open;
        self.started_at = Instant::now();
    }

    pub fn step(&mut self) -> (f32, bool) {
        let (val, animating) = self.eval_at(Instant::now());
        self.progress = val;
        (val, animating)
    }

    fn eval_at(&self, now: Instant) -> (f32, bool) {
        reveal_eval(self.open, self.from, self.started_at, now)
    }
}

/// Shared open/close curve (output picker, spectrogram drawer): ease-out quartic in, cubic out,
/// duration scaled by the distance left. Returns (progress, still animating).
pub(crate) fn reveal_eval(open: bool, from: f32, started_at: Instant, now: Instant) -> (f32, bool) {
    let target = if open { 1.0 } else { 0.0 };
    let dist = (target - from).abs();
    if dist < 1e-4 {
        return (target, false);
    }
    let dur = ((if open { EXPAND_SECS } else { COLLAPSE_SECS }) * dist).max(0.08);
    let raw = (now.saturating_duration_since(started_at).as_secs_f32() / dur).clamp(0.0, 1.0);
    let eased = if open { 1.0 - (1.0 - raw).powi(4) } else { 1.0 - (1.0 - raw).powi(3) };
    ((from + (target - from) * eased).clamp(0.0, 1.0), raw < 1.0)
}

pub(crate) fn device_icon(name: &str) -> &'static str {
    let lower = name.to_ascii_lowercase();
    if lower.contains("airpod")
        || lower.contains("headphone")
        || lower.contains("earpod")
        || lower.contains("buds")
        || lower.contains("beats")
        || lower.contains("wh-")
        || lower.contains("wf-")
    {
        "headphones"
    } else if lower.contains("display") || lower.contains("hdmi") || lower.contains("monitor") || lower.contains("apple tv") || lower.contains("airplay") {
        "monitor"
    } else {
        "speaker"
    }
}
