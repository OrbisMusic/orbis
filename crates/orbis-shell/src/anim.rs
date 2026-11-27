use crate::spec::{UiNodeKind, UiNodeSpec};
use serde::{Deserialize, Serialize};
use std::time::Duration;

/// Native refresh cadence (Hz) used when a UI tree has active animations or audio meters.
pub const TARGET_REFRESH_HZ: u32 = 120;

/// Target frame interval (`~8.333ms`) corresponding to [`TARGET_REFRESH_HZ`].
pub const FRAME_INTERVAL_120HZ: Duration = Duration::from_nanos(8_333_333);

/// Animatable style or transform property targeted by [`AnimSpec`].
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum AnimProp {
    Opacity,
    Width,
    Height,
    Left,
    Top,
    Rotation,
}

/// Native GPU-driven animation declaration attached to a [`UiNodeSpec`].
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AnimSpec {
    Frames {
        frames: Vec<String>,
        period_ms: u32,
    },
    Spin {
        period_ms: u32,
    },
    Loop {
        prop: AnimProp,
        from: f32,
        to: f32,
        period_ms: u32,
    },
    Transition {
        prop: AnimProp,
        duration_ms: u32,
    },
}

/// Deterministic sampled output produced by [`AnimClock::sample`].
#[derive(Debug, Clone, PartialEq)]
pub enum AnimSample {
    Frame(String),
    Scalar { prop: AnimProp, value: f32 },
    RotationDeg(f32),
}

/// Pure, deterministic 120Hz animation clock sampler.
pub struct AnimClock;

impl AnimClock {
    /// Samples `anim` at `elapsed_ms` milliseconds without wall-clock side effects.
    #[must_use]
    pub fn sample(anim: &AnimSpec, elapsed_ms: u64) -> AnimSample {
        match anim {
            AnimSpec::Frames { frames, period_ms } => sample_frames(frames, *period_ms, elapsed_ms),
            AnimSpec::Spin { period_ms } => sample_spin(*period_ms, elapsed_ms),
            AnimSpec::Loop {
                prop,
                from,
                to,
                period_ms,
            } => sample_loop(*prop, *from, *to, *period_ms, elapsed_ms),
            AnimSpec::Transition { prop, duration_ms } => {
                sample_transition(*prop, *duration_ms, elapsed_ms)
            }
        }
    }
}

fn sample_frames(frames: &[String], period_ms: u32, elapsed_ms: u64) -> AnimSample {
    if frames.is_empty() {
        return AnimSample::Frame(String::new());
    }
    if period_ms == 0 {
        return AnimSample::Frame(frames[0].clone());
    }
    let period = u128::from(period_ms);
    let phase_ms = u128::from(elapsed_ms) % period;
    let idx = ((phase_ms * frames.len() as u128) / period) as usize;
    AnimSample::Frame(frames[idx.min(frames.len() - 1)].clone())
}

fn sample_spin(period_ms: u32, elapsed_ms: u64) -> AnimSample {
    if period_ms == 0 {
        return AnimSample::RotationDeg(0.0);
    }
    let period = u64::from(period_ms);
    let phase = (elapsed_ms % period) as f64 / period as f64;
    AnimSample::RotationDeg((phase * 360.0) as f32)
}

fn sample_loop(prop: AnimProp, from: f32, to: f32, period_ms: u32, elapsed_ms: u64) -> AnimSample {
    if period_ms == 0 {
        return AnimSample::Scalar { prop, value: from };
    }
    let period = u64::from(period_ms);
    let phase = (elapsed_ms % period) as f64 / period as f64;
    // Triangle ping-pong wave returns smoothly to `from` at each period boundary.
    let wave = if phase <= 0.5 {
        phase * 2.0
    } else {
        (1.0 - phase) * 2.0
    };
    AnimSample::Scalar {
        prop,
        value: from + (to - from) * wave as f32,
    }
}

fn sample_transition(prop: AnimProp, duration_ms: u32, elapsed_ms: u64) -> AnimSample {
    let progress = if duration_ms == 0 {
        1.0
    } else {
        (elapsed_ms as f64 / f64::from(duration_ms)).clamp(0.0, 1.0) as f32
    };
    AnimSample::Scalar {
        prop,
        value: progress,
    }
}

/// Returns `true` when any node in `root` declares animations or a live audio visual primitive.
///
/// Drives Phase 4C's 120Hz active vs 0Hz idle render scheduling invariant.
#[must_use]
pub fn tree_has_live_motion(root: &UiNodeSpec) -> bool {
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        if !node.anims.is_empty()
            || matches!(
                node.kind,
                UiNodeKind::VuMeter { .. }
                    | UiNodeKind::Spectrum { .. }
                    | UiNodeKind::Waveform { .. }
            )
        {
            return true;
        }
        stack.extend(node.children.iter());
    }
    false
}
