//! A few-millisecond ramp around the output's hard edges: pause, resume, and the first frames of a new stream
//! generation (seek, track load). Steady playback passes every sample through untouched.

/// Gain change per frame: a full ramp takes 256 frames (about 5 ms at 48 kHz).
const STEP: f32 = 1.0 / 256.0;

#[derive(Debug, Clone)]
pub struct Declick {
    gain: f32,
    /// 0 right after a generation change (the held tail), 1 once the new stream has taken over.
    blend: f32,
    gen_seen: u32,
    last: [f64; 2],
    held: [f64; 2],
}

impl Default for Declick {
    fn default() -> Self {
        Self::new()
    }
}

impl Declick {
    pub const fn new() -> Self {
        Self { gain: 1.0, blend: 1.0, gen_seen: 0, last: [0.0; 2], held: [0.0; 2] }
    }

    /// Call once per callback with the current stream generation: a new one starts from the last output frame, not from a jump.
    #[inline]
    pub fn set_generation(&mut self, gen_now: u32) {
        if gen_now != self.gen_seen {
            self.gen_seen = gen_now;
            self.blend = 0.0;
            self.held = self.last;
        }
    }

    /// Advances the pause ramp by one frame. `false` once paused and faded out: no frame is read, the output is silence.
    #[inline]
    pub fn tick(&mut self, playing: bool) -> bool {
        if playing {
            self.gain = (self.gain + STEP).min(1.0);
            return true;
        }
        self.gain = (self.gain - STEP).max(0.0);
        if self.gain <= 0.0 {
            self.last = [0.0; 2];
            return false;
        }
        true
    }

    /// The frame to output for the `raw` frame read from the ring.
    #[inline]
    pub fn apply(&mut self, raw: [f64; 2]) -> [f64; 2] {
        if self.blend >= 1.0 && self.gain >= 1.0 {
            self.last = raw;
            return raw;
        }
        let b = f64::from(self.blend);
        self.blend = (self.blend + STEP).min(1.0);
        let mixed = [raw[0] * b + self.held[0] * (1.0 - b), raw[1] * b + self.held[1] * (1.0 - b)];
        self.last = mixed;
        let g = f64::from(self.gain);
        [mixed[0] * g, mixed[1] * g]
    }
}
