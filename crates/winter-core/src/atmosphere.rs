//! Rare things that happen in the winter sky, Christmas light layout, and the wandering character.

use crate::random::{noise, SeededRng};

/// Each event acts through the existing systems (weather, wind, powder particles), so it obeys the
/// same physics and looks like part of the same world.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AtmosEvent {
    ShootingStar,
    Gust,
    Formation,
    Intensity,
    BlownPowder,
}

impl AtmosEvent {
    pub const ALL: [AtmosEvent; 5] =
        [AtmosEvent::ShootingStar, AtmosEvent::Gust, AtmosEvent::Formation, AtmosEvent::Intensity, AtmosEvent::BlownPowder];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Happening {
    Event(AtmosEvent),
    Flyover,
}

/// Decides when something rare happens. It keeps the sky quiet: events are minutes apart, never two
/// at once, and a Santa flyover has the stage to itself.
#[derive(Clone, Debug)]
pub struct EventDirector {
    /// Small atmospheric events on or off
    pub events_enabled: bool,
    /// Mean time between small events (s)
    pub mean_event_gap: f64,
    flyover_gap: f64,
    next_event: f64,
    next_flyover: f64,
    quiet_until: f64,
    rng: SeededRng,
}

impl EventDirector {
    /// Shortest time between any two happenings (s)
    pub const MINIMUM_GAP: f64 = 25.0;

    pub fn new(seed: u64) -> Self {
        Self {
            events_enabled: true,
            mean_event_gap: 210.0,
            flyover_gap: 0.0,
            next_event: -1.0,
            next_flyover: -1.0,
            quiet_until: 0.0,
            rng: SeededRng::new(seed),
        }
    }

    /// Mean time between Santa flyovers (s); 0 switches them off
    pub fn flyover_gap(&self) -> f64 {
        self.flyover_gap
    }

    pub fn set_flyover_gap(&mut self, gap: f64) {
        if gap != self.flyover_gap {
            self.next_flyover = -1.0;
        }
        self.flyover_gap = gap;
    }

    /// Keep everything else away for `seconds` (a flyover is in progress)
    pub fn hold(&mut self, seconds: f64, time: f64) {
        self.quiet_until = self.quiet_until.max(time + seconds);
    }

    pub fn step(&mut self, time: f64) -> Option<Happening> {
        // Schedule lazily, with a wide random spread so nothing recurs like clockwork
        if self.next_event < 0.0 {
            self.next_event = time + self.mean_event_gap * self.rng.range(0.5, 1.5);
        }
        if self.next_flyover < 0.0 && self.flyover_gap > 0.0 {
            self.next_flyover = time + self.flyover_gap * self.rng.range(0.6, 1.4);
        }
        if time < self.quiet_until {
            return None;
        }
        if self.flyover_gap > 0.0 && time >= self.next_flyover {
            self.next_flyover = -1.0;
            self.quiet_until = time + Self::MINIMUM_GAP;
            return Some(Happening::Flyover);
        }
        if self.events_enabled && time >= self.next_event {
            self.next_event = -1.0;
            self.quiet_until = time + Self::MINIMUM_GAP;
            let k = self.rng.below(AtmosEvent::ALL.len() as u64) as usize;
            return Some(Happening::Event(AtmosEvent::ALL[k]));
        }
        if !self.events_enabled {
            self.next_event = -1.0;
        }
        None
    }
}

/// Christmas light strings: pure layout and twinkle, shared by every display.
pub mod lights {
    use super::noise;

    /// Number of bulbs along an edge
    pub fn count(length: f64, spacing: f64) -> usize {
        let n = (length / spacing) as i64;
        n.max(0) as usize
    }

    /// How far a bulb hangs below the edge: the wire is pinned every `span` px and sags in between
    pub fn sag_with(offset: f64, span: f64, depth: f64) -> f64 {
        let f = (offset / span) % 1.0;
        depth * 4.0 * f * (1.0 - f)
    }

    pub fn sag(offset: f64) -> f64 {
        sag_with(offset, 110.0, 6.0)
    }

    /// Brightness of bulb `index` at `time`, 0.55...1. Each bulb follows its own slow rhythm, so the
    /// string shimmers without ever blinking in unison or flashing.
    pub fn brightness(index: usize, time: f64) -> f64 {
        let n = noise::value3(time * 0.55, index as f64 * 7.31, 0.5, 0x11687);
        0.775 + 0.225 * n
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WandererMode {
    Walk,
    Pause,
    Slide,
}

/// A small character that wanders along a stretch of snow: it waddles, stops to look around, and now
/// and then flops on its belly and slides. Pure motion; the artwork is drawn elsewhere.
#[derive(Clone, Debug)]
pub struct Wanderer {
    pub x: f64,
    /// +1 heading right, -1 heading left
    pub dir: f64,
    pub mode: WandererMode,
    /// Waddle cycle, radians
    pub phase: f64,
    pub speed: f64,
    timer: f64,
    rng: SeededRng,
}

impl Wanderer {
    pub const WALK_SPEED: f64 = 16.0;
    pub const SLIDE_SPEED: f64 = 70.0;

    pub fn new(x: f64, seed: u64) -> Self {
        Self { x, dir: 1.0, mode: WandererMode::Pause, phase: 0.0, speed: 0.0, timer: 1.0, rng: SeededRng::new(seed) }
    }

    /// Advance, staying within `min_x...max_x`
    pub fn step(&mut self, dt: f64, min_x: f64, max_x: f64) {
        self.timer -= dt;
        match self.mode {
            WandererMode::Walk => {
                self.speed = Self::WALK_SPEED;
                self.phase += 9.0 * dt;
            }
            WandererMode::Slide => {
                self.speed = (self.speed - 22.0 * dt).max(0.0);
                if self.speed < 6.0 {
                    self.timer = 0.0;
                }
            }
            WandererMode::Pause => self.speed = 0.0,
        }
        self.x += self.dir * self.speed * dt;
        if self.x < min_x {
            self.x = min_x;
            self.dir = 1.0;
        }
        if self.x > max_x {
            self.x = max_x;
            self.dir = -1.0;
        }
        if self.timer > 0.0 {
            return;
        }
        // Choose what to do next
        let r = self.rng.unit();
        if self.mode != WandererMode::Pause {
            self.mode = WandererMode::Pause;
            self.timer = self.rng.range(1.5, 5.0);
        } else if r < 0.18 {
            self.mode = WandererMode::Slide;
            self.speed = Self::SLIDE_SPEED;
            self.timer = 6.0;
        } else {
            self.mode = WandererMode::Walk;
            if r > 0.6 {
                self.dir = -self.dir;
            }
            self.timer = self.rng.range(3.0, 9.0);
        }
    }
}
