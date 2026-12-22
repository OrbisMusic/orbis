//! The display list of a mod's `canvas`: shapes the UI draws itself, with numbers that may follow the clock or the music
//! without running JavaScript.

use crate::anim::{AnimClock, AnimSample, AnimSpec, AudioLevels};
use crate::style::GradientSpec;
use serde::{Deserialize, Serialize};
use std::ops::Deref;
use std::sync::Arc;

/// A number of a [`CanvasOp`]: fixed, or sampled from an animation at every frame.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(untagged)]
pub enum Num {
    Fixed(f32),
    Live(Box<AnimSpec>),
}

impl Default for Num {
    fn default() -> Self {
        Self::Fixed(0.0)
    }
}

fn one() -> Num {
    Num::Fixed(1.0)
}

impl Num {
    /// Its value now; `elapsed_ms` is the app's animation clock.
    #[must_use]
    pub fn at(&self, elapsed_ms: u64, levels: &AudioLevels<'_>) -> f32 {
        match self {
            Self::Fixed(v) => *v,
            Self::Live(anim) => match levels.sample(anim).unwrap_or_else(|| AnimClock::sample(anim, elapsed_ms)) {
                AnimSample::Scalar { value, .. } | AnimSample::RotationDeg(value) => value,
                AnimSample::Frame(_) => 0.0,
            },
        }
    }
}

/// A colour token, a hex colour or a gradient.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(untagged)]
pub enum Ink {
    Color(String),
    Gradient(GradientSpec),
}

/// How a shape is filled and outlined; a shape with neither is not drawn.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct PaintSpec {
    pub fill: Option<Ink>,
    pub stroke: Option<Ink>,
    pub width: Num,
    /// Lengths of the outline's dashes and gaps.
    pub dash: Vec<f32>,
    /// Round line ends and corners.
    pub round: bool,
}

/// The shapes a spectrum can take.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SpectrumLook {
    /// Bars standing on the box's bottom edge.
    #[default]
    Bars,
    /// Bars growing both ways from the box's middle.
    Mirror,
    /// One line through the tops.
    Line,
    /// Bars around a circle in the middle of the box, whose radius is `inner`.
    Ring,
}

/// One step of a `canvas` picture, in the canvas's own points; angles are degrees, clockwise.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum CanvasOp {
    Rect {
        x: Num,
        y: Num,
        w: Num,
        h: Num,
        #[serde(default)]
        r: Num,
        paint: PaintSpec,
    },
    Circle {
        x: Num,
        y: Num,
        r: Num,
        paint: PaintSpec,
    },
    Line {
        x1: Num,
        y1: Num,
        x2: Num,
        y2: Num,
        paint: PaintSpec,
    },
    /// Part of a circle; 0 degrees is 12 o'clock. A fill makes it a slice.
    Arc {
        x: Num,
        y: Num,
        r: Num,
        from: Num,
        to: Num,
        paint: PaintSpec,
    },
    /// An SVG path (`d`).
    Path {
        d: String,
        paint: PaintSpec,
    },
    /// Text whose line is centred on `y`.
    Text {
        value: String,
        x: Num,
        y: Num,
        size: Num,
        color: Ink,
        /// `left`, `center` or `right` of `x`.
        #[serde(default)]
        align: Option<String>,
        #[serde(default)]
        weight: Option<f32>,
        #[serde(default)]
        font: Option<String>,
    },
    /// The live spectrum.
    Spectrum {
        x: Num,
        y: Num,
        w: Num,
        h: Num,
        bars: u8,
        #[serde(default)]
        gap: Num,
        #[serde(default)]
        r: Num,
        #[serde(default)]
        inner: Num,
        #[serde(default)]
        look: SpectrumLook,
        paint: PaintSpec,
    },
    /// Everything in `ops`, moved to (`x`, `y`), then turned and scaled about that point.
    Group {
        x: Num,
        y: Num,
        #[serde(default)]
        rotate: Num,
        #[serde(default = "one")]
        scale: Num,
        #[serde(default = "one")]
        opacity: Num,
        ops: Vec<CanvasOp>,
    },
}

impl CanvasOp {
    fn nums(&self) -> Vec<&Num> {
        match self {
            Self::Rect { x, y, w, h, r, paint } => vec![x, y, w, h, r, &paint.width],
            Self::Circle { x, y, r, paint } => vec![x, y, r, &paint.width],
            Self::Line { x1, y1, x2, y2, paint } => vec![x1, y1, x2, y2, &paint.width],
            Self::Arc { x, y, r, from, to, paint } => vec![x, y, r, from, to, &paint.width],
            Self::Path { paint, .. } => vec![&paint.width],
            Self::Text { x, y, size, .. } => vec![x, y, size],
            Self::Spectrum { x, y, w, h, gap, r, inner, paint, .. } => vec![x, y, w, h, gap, r, inner, &paint.width],
            Self::Group { x, y, rotate, scale, opacity, .. } => vec![x, y, rotate, scale, opacity],
        }
    }
}

/// The steps of one canvas, shared so that the UI can hold them while it paints.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(from = "Vec<CanvasOp>", into = "Vec<CanvasOp>")]
pub struct CanvasOps(Arc<[CanvasOp]>);

impl Deref for CanvasOps {
    type Target = [CanvasOp];
    fn deref(&self) -> &[CanvasOp] {
        &self.0
    }
}

impl From<Vec<CanvasOp>> for CanvasOps {
    fn from(ops: Vec<CanvasOp>) -> Self {
        Self(ops.into())
    }
}

impl From<CanvasOps> for Vec<CanvasOp> {
    fn from(ops: CanvasOps) -> Self {
        ops.0.to_vec()
    }
}

/// Calls `f` for every step, groups' own steps included.
pub fn visit_ops<'a>(ops: &'a [CanvasOp], f: &mut impl FnMut(&'a CanvasOp)) {
    for op in ops {
        f(op);
        if let CanvasOp::Group { ops, .. } = op {
            visit_ops(ops, f);
        }
    }
}

/// `(follows the clock, follows the music)` for a picture.
#[must_use]
pub fn ops_motion(ops: &[CanvasOp]) -> (bool, bool) {
    let (mut clock, mut music) = (false, false);
    visit_ops(ops, &mut |op| {
        music |= matches!(op, CanvasOp::Spectrum { .. });
        for n in op.nums() {
            if let Num::Live(a) = n {
                clock |= a.follows_clock();
                music |= a.follows_music();
            }
        }
    });
    (clock, music)
}
