//! Adaptive quality: thins the snowfall when frames cost too much, and restores it when there is room.

#[derive(Clone, Debug)]
pub struct QualityGovernor {
    /// CPU time per frame (ms) the app allows itself for simulation plus sprite updates
    pub budget_ms: f64,
    scale: f64,
    smoothed_cost_ms: f64,
}

impl Default for QualityGovernor {
    fn default() -> Self {
        Self { budget_ms: 4.0, scale: 1.0, smoothed_cost_ms: 0.0 }
    }
}

impl QualityGovernor {
    pub const MINIMUM_SCALE: f64 = 0.35;
    /// Scale ceiling while the system is constrained (Low Power Mode, thermal pressure)
    pub const CONSTRAINED_SCALE: f64 = 0.6;

    pub fn new() -> Self {
        Self::default()
    }
    pub fn scale(&self) -> f64 {
        self.scale
    }
    pub fn smoothed_cost_ms(&self) -> f64 {
        self.smoothed_cost_ms
    }

    /// Report one frame's cost. `dt` is the time since the last report.
    pub fn report(&mut self, frame_cost_ms: f64, dt: f64, constrained: bool) {
        if dt <= 0.0 {
            return;
        }
        self.smoothed_cost_ms += (frame_cost_ms - self.smoothed_cost_ms) * (dt / 0.75).min(1.0);
        let ceiling = if constrained { Self::CONSTRAINED_SCALE } else { 1.0 };
        if self.smoothed_cost_ms > self.budget_ms {
            self.scale -= 0.15 * dt; // back off within a few seconds
        } else if self.smoothed_cost_ms < self.budget_ms * 0.6 {
            self.scale += 0.05 * dt; // recover slowly, so it does not oscillate
        }
        if self.scale > ceiling {
            self.scale = ceiling.max(self.scale - 0.3 * dt);
        }
        self.scale = self.scale.max(Self::MINIMUM_SCALE).min(1.0);
    }
}
