//! The spherical-head quantities HeadSpace derives from its config (`orbis-dsp`'s `HeadSpace` and the Settings stage).

use crate::HeadSpaceConfig;
use std::f64::consts::PI;

/// Average adult head radius (m) and speed of sound (m/s) for the spherical-head model.
pub const HEAD_RADIUS_M: f64 = 0.0875;
pub const SPEED_OF_SOUND: f64 = 343.0;
/// Brown & Duda (1998) head-shadow minimum and the incidence angle where it occurs.
const ALPHA_MIN: f64 = 0.1;
const THETA_MIN_DEG: f64 = 150.0;

/// Physical quantities the head model derives from a config, for display and tests.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HeadModel {
    /// Interaural time difference of each speaker (µs).
    pub itd_us: f64,
    /// Far-ear / near-ear level at high frequency (dB), from the head shadow.
    pub shadow_db: f64,
    /// Brown-Duda alpha for the far (contralateral) and near (ipsilateral) ear.
    pub alpha_far: f64,
    pub alpha_near: f64,
}

impl HeadModel {
    pub fn from_config(cfg: &HeadSpaceConfig) -> Self {
        let c = cfg.sanitized();
        let az = (c.angle_deg / 2.0).to_radians();
        // Woodworth ray-traced ITD around a rigid sphere.
        let itd = HEAD_RADIUS_M / SPEED_OF_SOUND * (az + az.sin());
        let alpha = |incidence_deg: f64| (1.0 + ALPHA_MIN / 2.0) + (1.0 - ALPHA_MIN / 2.0) * (incidence_deg / THETA_MIN_DEG * PI).cos();
        // Incidence is measured from each ear's axis: the far ear sees 90° + azimuth, the near ear 90° - azimuth.
        let half = c.angle_deg / 2.0;
        let (alpha_far, alpha_near) = (alpha(90.0 + half), alpha(90.0 - half));
        Self { itd_us: itd * 1e6, shadow_db: 20.0 * (alpha_far / alpha_near).log10(), alpha_far, alpha_near }
    }
}
