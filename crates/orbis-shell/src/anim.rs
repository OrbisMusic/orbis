use crate::canvas::ops_motion;
use crate::spec::{UiNodeKind, UiNodeSpec};
use serde::{Deserialize, Serialize};
use std::time::Duration;

/// Native refresh cadence (Hz) used when a UI tree has active animations or audio meters.
pub const TARGET_REFRESH_HZ: u32 = 120;

/// Target frame interval (`~8.333ms`) corresponding to [`TARGET_REFRESH_HZ`].
pub const FRAME_INTERVAL_120HZ: Duration = Duration::from_nanos(8_333_333);

/// Animatable style or transform property targeted by [`AnimSpec`].
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum AnimProp {
    #[default]
    Opacity,
    Width,
    Height,
    Left,
    Top,
    /// Of icons, pictures, drawings and covers.
    Rotation,
    /// Of icons, pictures, drawings and covers.
    Scale,
    /// Colours change with [`AnimSpec::Transition`] only.
    Bg,
    TextColor,
    BorderColor,
}

/// How a movement speeds up and slows down.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Ease {
    #[default]
    Linear,
    In,
    Out,
    InOut,
    /// Goes a little too far and comes back.
    Back,
}

impl Ease {
    /// The part of the way done at `t`, both 0..=1 (`Back` passes 1 on its way).
    #[must_use]
    pub fn at(self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        let u = 1.0 - t;
        match self {
            Self::Linear => t,
            Self::In => t * t * t,
            Self::Out => 1.0 - u * u * u,
            Self::InOut if t < 0.5 => 4.0 * t * t * t,
            Self::InOut => 1.0 - 4.0 * u * u * u,
            Self::Back => 1.0 - u * u * (2.7 * u - 1.7),
        }
    }
}

/// What a loop does when it reaches `to`.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Wave {
    /// Goes back the way it came.
    #[default]
    PingPong,
    /// Starts again at `from`.
    Repeat,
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
        #[serde(default)]
        prop: AnimProp,
        from: f32,
        to: f32,
        period_ms: u32,
        #[serde(default)]
        ease: Ease,
        #[serde(default)]
        wave: Wave,
    },
    /// When a render changes `prop`, the element moves there instead of jumping.
    Transition {
        prop: AnimProp,
        duration_ms: u32,
        #[serde(default)]
        ease: Ease,
        #[serde(default)]
        delay_ms: u32,
        /// Where an element that has just appeared starts; without it, it appears in place.
        #[serde(default)]
        from: Option<f32>,
    },
    /// Follows the music from `from` (silence) to `to` (full level), in `steps` steps (0 = smooth).
    Level {
        #[serde(default)]
        prop: AnimProp,
        source: LevelSource,
        from: f32,
        to: f32,
        #[serde(default)]
        band: u8,
        #[serde(default)]
        of: u8,
        #[serde(default)]
        steps: u8,
    },
}

impl AnimSpec {
    /// Whether it moves by itself, playing or not. A zero period never moves; a transition moves only after a change.
    #[must_use]
    pub fn follows_clock(&self) -> bool {
        matches!(*self, Self::Frames { period_ms, .. } | Self::Spin { period_ms } | Self::Loop { period_ms, .. } if period_ms > 0)
    }

    /// Whether it moves while music plays.
    #[must_use]
    pub fn follows_music(&self) -> bool {
        matches!(self, Self::Level { .. })
    }
}

/// What an [`AnimSpec::Level`] follows.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum LevelSource {
    Left,
    Right,
    SpeakerLeft,
    SpeakerRight,
    /// The loudest part of band `band` when the spectrum is cut into `of` bands.
    Band,
    /// How far the track has played, 0..=1.
    Position,
}

/// The music at this moment; everything but the spectrum (0..=255) is 0..=1.
#[derive(Debug, Clone, Copy, Default)]
pub struct AudioLevels<'a> {
    pub channels: [f32; 2],
    pub speakers: [f32; 2],
    pub spectrum: &'a [u8],
    pub position: f32,
}

impl AudioLevels<'_> {
    fn read(&self, source: LevelSource, band: u8, of: u8) -> f32 {
        match source {
            LevelSource::Left => self.channels[0],
            LevelSource::Right => self.channels[1],
            LevelSource::SpeakerLeft => self.speakers[0],
            LevelSource::SpeakerRight => self.speakers[1],
            LevelSource::Band => self.band(band, of),
            LevelSource::Position => self.position,
        }
    }

    /// The loudest part, 0..=1, of band `band` when the spectrum is cut into `of` bands.
    #[must_use]
    pub fn band(&self, band: u8, of: u8) -> f32 {
        let (band, of, n) = (usize::from(band), usize::from(of.max(1)), self.spectrum.len());
        let (a, b) = (band * n / of, (band + 1) * n / of);
        f32::from(self.spectrum.get(a..b.max(a + 1)).and_then(|s| s.iter().max()).copied().unwrap_or(0)) / 255.0
    }

    /// Where a [`AnimSpec::Level`] stands now; `None` for the animations that follow the clock.
    #[must_use]
    pub fn sample(&self, anim: &AnimSpec) -> Option<AnimSample> {
        let AnimSpec::Level { prop, source, from, to, band, of, steps } = *anim else { return None };
        let v = self.read(source, band, of);
        let v = if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 };
        let v = if steps == 0 { v } else { (v * f32::from(steps)).floor() / f32::from(steps) };
        Some(AnimSample::Scalar { prop, value: from + (to - from) * v })
    }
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
            AnimSpec::Loop { prop, from, to, period_ms, ease, wave } => {
                let part = loop_phase(*period_ms, *wave, elapsed_ms).map_or(0.0, |t| ease.at(t));
                AnimSample::Scalar { prop: *prop, value: from + (to - from) * part }
            }
            // The part of the way done, since the change at 0 ms.
            AnimSpec::Transition { prop, duration_ms, ease, delay_ms, .. } => {
                let ms = elapsed_ms.saturating_sub(u64::from(*delay_ms));
                let t = if *duration_ms == 0 { 1.0 } else { (ms as f64 / f64::from(*duration_ms)).min(1.0) as f32 };
                AnimSample::Scalar { prop: *prop, value: if t >= 1.0 { 1.0 } else { ease.at(t) } }
            }
            // The clock does not move it: at rest, as in silence.
            AnimSpec::Level { prop, from, .. } => AnimSample::Scalar { prop: *prop, value: *from },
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

/// How far a loop is on its way from `from` to `to`, 0..=1; `None` when it stands still.
fn loop_phase(period_ms: u32, wave: Wave, elapsed_ms: u64) -> Option<f32> {
    let period = u64::from(period_ms);
    let phase = elapsed_ms.checked_rem(period)? as f64 / period as f64;
    Some(match wave {
        Wave::Repeat => phase,
        // There and back: `from` again at each period boundary.
        Wave::PingPong if phase <= 0.5 => phase * 2.0,
        Wave::PingPong => (1.0 - phase) * 2.0,
    } as f32)
}

/// `(follows the clock, follows the music)` for one element, its children left out.
#[must_use]
pub fn node_motion(node: &UiNodeSpec) -> (bool, bool) {
    let (clock, music) = match &node.kind {
        UiNodeKind::VuMeter { .. } | UiNodeKind::Spectrum { .. } | UiNodeKind::Waveform { .. } => (false, true),
        UiNodeKind::Canvas { ops } => ops_motion(ops),
        _ => (false, false),
    };
    (clock || node.anims.iter().any(AnimSpec::follows_clock), music || node.anims.iter().any(AnimSpec::follows_music))
}

/// Returns `true` when any node in `root` declares animations or a live audio visual primitive.
///
/// Drives Phase 4C's 120Hz active vs 0Hz idle render scheduling invariant.
#[must_use]
pub fn tree_has_live_motion(root: &UiNodeSpec) -> bool {
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        if !node.anims.is_empty() || node_motion(node) != (false, false) {
            return true;
        }
        stack.extend(node.children.iter());
    }
    false
}
