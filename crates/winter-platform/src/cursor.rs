//! Cursor velocity smoothing (`Festive/CursorTracker.swift`).

/// Seconds after the last key press during which the user counts as typing.
pub const TYPING_HOLD: f64 = 1.2;

/// Position and smoothed velocity of the cursor in global coordinates. Pure; the macOS
/// `CursorTracker` feeds it the real mouse location.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CursorMotion {
    pub x: f64,
    pub y: f64,
    pub vx: f64,
    pub vy: f64,
}

impl CursorMotion {
    pub const fn at(x: f64, y: f64) -> Self {
        Self { x, y, vx: 0.0, vy: 0.0 }
    }

    /// Move to `(x, y)` after `dt` seconds. Velocity follows the raw speed with a time constant of
    /// 1/20 s.
    pub fn update(&mut self, dt: f64, x: f64, y: f64) {
        if dt > 0.0 {
            let k = (dt * 20.0).min(1.0);
            self.vx += ((x - self.x) / dt - self.vx) * k;
            self.vy += ((y - self.y) / dt - self.vy) * k;
        }
        self.x = x;
        self.y = y;
    }

    #[inline]
    pub fn speed(&self) -> f64 {
        self.vx.hypot(self.vy)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converges_to_constant_velocity() {
        let mut c = CursorMotion::at(0.0, 0.0);
        let dt = 1.0 / 60.0;
        for i in 1..=60 {
            c.update(dt, i as f64 * 5.0, 0.0);
        }
        assert!((c.vx - 300.0).abs() < 1.0, "vx {}", c.vx);
        assert!(c.vy.abs() < 1e-9);
        assert!((c.speed() - c.vx.abs()).abs() < 1e-9);
    }

    #[test]
    fn decays_when_still() {
        let mut c = CursorMotion { x: 0.0, y: 0.0, vx: 500.0, vy: 0.0 };
        for _ in 0..60 {
            c.update(1.0 / 60.0, 0.0, 0.0);
        }
        assert!(c.speed() < 1e-3);
    }

    #[test]
    fn zero_dt_does_not_produce_nan() {
        let mut c = CursorMotion::at(0.0, 0.0);
        c.update(0.0, 10.0, 0.0);
        assert!(c.vx.is_finite());
        assert_eq!(c.x, 10.0);
    }
}
