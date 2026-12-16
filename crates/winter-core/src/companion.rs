//! Motion of the thing that accompanies the cursor (the sleigh, or the hat).

use serde::{Deserialize, Serialize};

/// What accompanies the cursor
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum CursorPreset {
    #[default]
    None,
    Sleigh,
    Hat,
}

impl CursorPreset {
    pub const ALL: [CursorPreset; 3] = [CursorPreset::None, CursorPreset::Sleigh, CursorPreset::Hat];

    pub fn display_name(self) -> &'static str {
        match self {
            CursorPreset::None => "Normal Cursor",
            CursorPreset::Sleigh => "Santa Sleigh",
            CursorPreset::Hat => "Santa Hat",
        }
    }
}

/// The real cursor is never touched. The companion is a separate object that chases a point beside
/// the cursor on a critically damped spring, so it arrives smoothly, a little late, without overshoot.
/// Everything the artwork needs to look alive is derived here from that motion.
#[derive(Clone, Debug)]
pub struct CursorCompanion {
    pub x: f64,
    pub y: f64,
    pub vx: f64,
    pub vy: f64,
    /// Nose-up (+) or nose-down (-) lean, radians
    pub tilt: f64,
    /// +1 facing right, -1 facing left; passes smoothly through 0 while turning round
    pub facing: f64,
    /// Phase of the gallop cycle, radians
    pub gallop: f64,
    /// 0 = standing, 1 = full gallop
    pub stride: f64,
    /// Seconds the cursor has been at rest
    pub idle_time: f64,
    /// Vertical hover offset (px) while idle
    pub hover: f64,
    heading: f64,
    clock: f64,
    placed: bool,
}

impl Default for CursorCompanion {
    fn default() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            vx: 0.0,
            vy: 0.0,
            tilt: 0.0,
            facing: 1.0,
            gallop: 0.0,
            stride: 0.0,
            idle_time: 0.0,
            hover: 0.0,
            heading: 1.0,
            clock: 0.0,
            placed: false,
        }
    }
}

impl CursorCompanion {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn speed(&self) -> f64 {
        self.vx.hypot(self.vy)
    }

    /// - `offset_x`: how far behind the cursor (against the direction it faces) the companion rides
    /// - `offset_y`: how far above the cursor
    /// - `w`: spring rate in rad/s; lower means a longer delay
    #[allow(clippy::too_many_arguments)]
    pub fn update(&mut self, dt: f64, cursor_x: f64, cursor_y: f64, offset_x: f64, offset_y: f64, w: f64) {
        if dt <= 0.0 {
            return;
        }
        self.clock += dt;
        let tx = cursor_x - self.heading * offset_x;
        let ty = cursor_y + offset_y;
        // First use, or the cursor jumped to another display: appear there instead of streaking across
        if !self.placed || (tx - self.x).hypot(ty - self.y) > 2500.0 {
            self.x = tx;
            self.y = ty;
            self.vx = 0.0;
            self.vy = 0.0;
            self.placed = true;
        }
        let ax = w * w * (tx - self.x) - 2.0 * w * self.vx;
        let ay = w * w * (ty - self.y) - 2.0 * w * self.vy;
        self.vx += ax * dt;
        self.vy += ay * dt;
        self.x += self.vx * dt;
        self.y += self.vy * dt;

        let v = self.vx.hypot(self.vy);
        // Turn round only for a decided change of direction, so small jitters do not flip it
        if self.vx > 45.0 {
            self.heading = 1.0;
        } else if self.vx < -45.0 {
            self.heading = -1.0;
        }
        self.facing += (self.heading - self.facing) * (dt / 0.14).min(1.0);

        // Lean into climbs and dives, and rock back a little when accelerating
        let lean = (self.vy.atan2(self.vx.abs() + 140.0) * 0.7 + ax * self.heading * 0.00004).clamp(-0.35, 0.35);
        self.tilt += (lean - self.tilt) * (dt / 0.12).min(1.0);

        if v > 18.0 {
            self.idle_time = 0.0;
            self.stride += ((v / 260.0).min(1.0) - self.stride) * (dt / 0.15).min(1.0);
            self.gallop += (5.0 + (v / 70.0).min(11.0)) * dt;
        } else {
            self.idle_time += dt;
            // At rest: the team shifts its feet slowly and the whole thing hovers
            self.stride += (0.12 - self.stride) * (dt / 0.4).min(1.0);
            self.gallop += 1.6 * dt;
        }
        let rest = (self.idle_time / 0.6).min(1.0);
        self.hover = (self.clock * 2.1).sin() * 2.2 * rest;
    }
}
