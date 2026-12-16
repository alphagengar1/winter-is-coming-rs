//! Adaptive window-poll rate (`SnowModel.step` and `docs/perf.md`).
//!
//! `CGWindowListCopyWindowInfo` is the most expensive system call in the app (about 1.7 ms), so the poll
//! rate follows activity:
//! - every frame (60 Hz) while a mouse button is down (a window may be dragged);
//! - 30 Hz for 1 s after a layout change;
//! - 10 Hz until 6 s after the change;
//! - 5 Hz while the desktop stays quiet.

/// Decides when to poll the window list. Pure; time comes from the `dt` values passed in.
#[derive(Clone, Debug)]
pub struct PollScheduler {
    time: f64,
    acc: f64,
    last_change: f64,
}

impl Default for PollScheduler {
    fn default() -> Self {
        Self::new()
    }
}

impl PollScheduler {
    /// The first call to [`tick`](Self::tick) always polls.
    pub const fn new() -> Self {
        // `acc` starts at 1 s so the first tick is due, as `pollAcc = 1.0` in the Swift model
        Self { time: 0.0, acc: 1.0, last_change: -100.0 }
    }

    /// Poll interval in seconds for the given state.
    pub fn interval(dragging: bool, quiet_seconds: f64) -> f64 {
        if dragging {
            1.0 / 60.0
        } else if quiet_seconds < 1.0 {
            1.0 / 30.0
        } else if quiet_seconds < 6.0 {
            1.0 / 10.0
        } else {
            1.0 / 5.0
        }
    }

    /// Advance by `dt`. Returns `Some(elapsed)` when a poll is due: the time since the previous poll,
    /// which is the `dt` to hand to `SurfaceManager::update`.
    pub fn tick(&mut self, dt: f64, dragging: bool) -> Option<f64> {
        self.time += dt;
        self.acc += dt;
        let interval = Self::interval(dragging, self.time - self.last_change);
        if self.acc >= interval - 1e-9 {
            let elapsed = self.acc;
            self.acc = 0.0;
            Some(elapsed)
        } else {
            None
        }
    }

    /// Call after a poll when the layout changed (`SurfaceManager::layout_version` moved) or a window
    /// is still in limbo. This restarts the fast 30 Hz phase.
    pub fn note_change(&mut self) {
        self.last_change = self.time;
    }

    /// Seconds since the last [`note_change`](Self::note_change).
    pub fn quiet_seconds(&self) -> f64 {
        self.time - self.last_change
    }

    /// Current interval, for diagnostics.
    pub fn current_interval(&self, dragging: bool) -> f64 {
        Self::interval(dragging, self.quiet_seconds())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn polls_in(s: &mut PollScheduler, seconds: f64, dragging: bool) -> usize {
        let dt = 1.0 / 60.0;
        let n = (seconds / dt).round() as usize;
        (0..n).filter(|_| s.tick(dt, dragging).is_some()).count()
    }

    #[test]
    fn first_tick_polls() {
        let mut s = PollScheduler::new();
        assert!(s.tick(1.0 / 60.0, false).is_some());
    }

    #[test]
    fn rates_follow_activity() {
        let mut s = PollScheduler::new();
        s.tick(1.0 / 60.0, false);
        s.note_change();
        // 30 Hz for the first second
        let fast = polls_in(&mut s, 1.0, false);
        assert!((29..=31).contains(&fast), "fast {fast}");
        // 10 Hz for the next five seconds
        let mid = polls_in(&mut s, 5.0, false);
        assert!((49..=51).contains(&mid), "mid {mid}");
        // 5 Hz at rest
        let slow = polls_in(&mut s, 10.0, false);
        assert!((49..=51).contains(&slow), "slow {slow}");
        // every frame while dragging
        let drag = polls_in(&mut s, 1.0, true);
        assert!((59..=60).contains(&drag), "drag {drag}");
    }

    #[test]
    fn elapsed_is_time_since_last_poll() {
        let mut s = PollScheduler::new();
        s.tick(0.0, false);
        let mut got = None;
        for _ in 0..20 {
            if let Some(e) = s.tick(0.05, false) {
                got = Some(e);
                break;
            }
        }
        assert!((got.unwrap() - 0.2).abs() < 1e-9);
    }
}
