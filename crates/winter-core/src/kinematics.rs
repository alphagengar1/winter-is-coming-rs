//! Decides how much snow a moving window loses, from its velocity and acceleration.
//!
//! Snow rides along with its window. What dislodges it:
//! - nothing, while the window moves slowly and steadily;
//! - a thin trickle of powder at moderate speed;
//! - a sideways jerk makes part of the pile lag behind and slide along the top;
//! - hard acceleration (a sudden start, an abrupt stop) breaks some of it away;
//! - shaking loosens the pile, so each further jolt throws more than the last.

/// What one update of a moving window does to the snow on it.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct ShedResult {
    /// Fraction of the pile that leaves the window as powder (0...0.9)
    pub fraction: f64,
    /// How far part of the pile slides along the window (px, signed; opposite to the acceleration)
    pub slide: f64,
    /// Fraction of the pile that takes part in the slide
    pub slide_fraction: f64,
}

#[derive(Clone, Debug)]
pub struct WindowKinematics {
    pub tau: f64,
    vx: f64,
    vy: f64,
    prev_vx: f64,
    prev_vy: f64,
    looseness: f64,
}

impl Default for WindowKinematics {
    fn default() -> Self {
        Self { tau: 0.08, vx: 0.0, vy: 0.0, prev_vx: 0.0, prev_vy: 0.0, looseness: 0.0 }
    }
}

impl WindowKinematics {
    /// Below this filtered acceleration (px/s²) nothing breaks away
    pub const ACCEL_START: f64 = 5_000.0;
    /// At this acceleration a settled pile loses the most a single jolt can take
    pub const ACCEL_FULL: f64 = 26_000.0;
    /// Sideways acceleration (px/s²) above which snow starts to slide
    pub const SLIDE_START: f64 = 2_500.0;
    /// Speed (px/s) above which powder starts to trickle off
    pub const TRICKLE_START: f64 = 500.0;
    /// Sustained speed (px/s) above which snow streams off
    pub const STREAM_START: f64 = 1_400.0;

    pub fn new() -> Self {
        Self::default()
    }
    pub fn vx(&self) -> f64 {
        self.vx
    }
    pub fn vy(&self) -> f64 {
        self.vy
    }
    /// Filtered velocity before the latest update: what loose snow keeps when the window jerks away
    pub fn prev_vx(&self) -> f64 {
        self.prev_vx
    }
    pub fn prev_vy(&self) -> f64 {
        self.prev_vy
    }
    /// 0 = settled, 1 = thoroughly shaken
    pub fn looseness(&self) -> f64 {
        self.looseness
    }
    pub fn speed(&self) -> f64 {
        self.vx.hypot(self.vy)
    }

    pub fn reset(&mut self) {
        self.vx = 0.0;
        self.vy = 0.0;
        self.prev_vx = 0.0;
        self.prev_vy = 0.0;
        self.looseness = 0.0;
    }

    /// Feed one displacement sample.
    pub fn update(&mut self, dx: f64, dy: f64, dt: f64) -> ShedResult {
        let mut out = ShedResult::default();
        if dt <= 0.0 {
            return out;
        }
        let k = 1.0 - (-dt / self.tau).exp();
        let nvx = self.vx + (dx / dt - self.vx) * k;
        let nvy = self.vy + (dy / dt - self.vy) * k;
        let ax = (nvx - self.vx) / dt;
        let accel = (nvx - self.vx).hypot(nvy - self.vy) / dt;
        self.prev_vx = self.vx;
        self.prev_vy = self.vy;
        self.vx = nvx;
        self.vy = nvy;
        self.looseness *= (-dt / 0.7).exp();

        let start = Self::ACCEL_START * (1.0 - 0.4 * self.looseness);
        if accel > start {
            let t = ((accel - start) / (Self::ACCEL_FULL - start)).min(1.0);
            out.fraction += 0.6 * t * (1.0 + 1.5 * self.looseness);
            self.looseness = (self.looseness + 0.1 + 0.45 * t).min(1.0);
        }
        if ax.abs() > Self::SLIDE_START {
            out.slide = (if ax > 0.0 { -1.0 } else { 1.0 }) * ((ax.abs() - Self::SLIDE_START) / 900.0).min(18.0);
            out.slide_fraction = (0.15 + ax.abs() / 40_000.0).min(0.6);
        }
        let v = self.vx.hypot(self.vy);
        if v > Self::TRICKLE_START {
            out.fraction += ((v - Self::TRICKLE_START) / 4000.0).min(0.25) * dt;
        }
        if v > Self::STREAM_START {
            out.fraction += ((v - Self::STREAM_START) / 3000.0).min(0.5) * dt * 4.0;
        }
        out.fraction = out.fraction.min(0.9);
        out
    }
}
