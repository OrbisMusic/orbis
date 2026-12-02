use orbis_types::BiquadCoeffs;

#[derive(Debug, Clone, Default)]
pub struct SlewedSection {
    pub cur: BiquadCoeffs,
    pub target: BiquadCoeffs,
    pub z1: [f64; 2],
    pub z2: [f64; 2],
    /// `cur` has reached `target`: no more per-sample slewing. Cleared whenever `target` changes.
    pub settled: bool,
    /// Settled on identity coefficients: the section is skipped entirely.
    pub bypass: bool,
}

impl SlewedSection {
    pub fn set_target(&mut self, target: BiquadCoeffs) {
        self.target = target;
        self.settled = false;
        self.bypass = false;
    }

    /// One per-sample slew step; snaps to `target` once within 1e-9 so later samples skip the work.
    #[inline]
    pub fn slew(&mut self, alpha: f64) {
        if self.settled {
            return;
        }
        self.cur.slew_towards(&self.target, alpha);
        let (c, t) = (&self.cur, &self.target);
        let near = [c.b0 - t.b0, c.b1 - t.b1, c.b2 - t.b2, c.a1 - t.a1, c.a2 - t.a2].iter().all(|d| d.abs() < 1e-9);
        if near {
            self.cur = self.target;
            self.settled = true;
            self.bypass = self.target.is_identity();
        }
    }

    #[inline]
    pub fn is_settled_identity(&self) -> bool {
        self.cur.is_identity() && self.target.is_identity()
    }
}

#[cfg(test)]
#[path = "biquad_tests.rs"]
mod tests;
