//! Loose snow in the air: what comes off a pile when its window moves, closes or resizes.
//!
//! Almost all of it is fine powder: tiny specks with strong air drag that drift, spread and fade within
//! a couple of seconds, settling on whatever surface they reach first. Now and then a compact fragment
//! breaks off; it falls fast and lands with a small puff. Cursor-trail particles ride in the same
//! system: weightless, short-lived, and they never settle. So do the droplets of a rain splash: they
//! jump up, fall back and are gone in under half a second.
//!
//! Storage has a fixed capacity, so stepping never allocates.

use crate::random::SeededRng;
use crate::surfaces::{Contact, SurfaceManager};
use crate::wind::WindField;

#[derive(Clone, Copy, Debug, Default)]
pub struct Grain {
    pub x: f64,
    pub y: f64,
    pub vx: f64,
    pub vy: f64,
    pub size: f64,
    pub alpha: f64,
    pub age: f64,
    pub life: f64,
    /// Snow area (px²) this particle carries
    pub mass: f64,
    pub rot: f64,
    pub rot_speed: f64,
    pub kind: u8,
    pub variant: u8,
    source: i64,
    ignore_until: f64,
}

impl Grain {
    /// Opacity to draw this particle with: powder fades out over the second half of its life
    #[inline(always)]
    pub fn opacity(&self) -> f64 {
        let t = self.age / self.life;
        // Trail particles fade over their whole life; a sparkle is brightest the moment it appears
        let start = if self.kind == PowderSystem::FRAGMENT_KIND {
            0.9
        } else if self.kind == PowderSystem::SPLASH_KIND {
            // A splash droplet fades over the second half of its short life
            0.5
        } else if self.kind >= PowderSystem::SPARKLE_KIND {
            0.05
        } else {
            0.4
        };
        if t < start { self.alpha } else { self.alpha * (1.0 - (t - start) / (1.0 - start)).max(0.0) }
    }
}

#[derive(Clone, Debug)]
pub struct PowderSystem {
    capacity: usize,
    grains: Vec<Grain>,
    grain: f64,
    carry: f64,
    rng: SeededRng,
    // Mass accounting (px²): emitted == airborne + settled + dispersed
    emitted_mass: f64,
    settled_mass: f64,
    dispersed_mass: f64,
}

impl PowderSystem {
    pub const POWDER_KIND: u8 = 0;
    pub const FRAGMENT_KIND: u8 = 1;
    pub const FRAGMENT_VARIANTS: u64 = 2;
    pub const SPARKLE_KIND: u8 = 2;
    pub const TRAIL_FLAKE_KIND: u8 = 3;
    pub const GLOW_KIND: u8 = 4;
    /// A droplet thrown up where a raindrop lands. It is not a trail particle: see `emit_splash`.
    pub const SPLASH_KIND: u8 = 5;
    /// How hard a splash droplet is pulled back down (px/s²)
    const SPLASH_GRAVITY: f64 = 600.0;
    /// Snow area (px²) carried by one powder particle unless a batch is too big for the budget
    pub const BASE_GRAIN: f64 = 2.5;

    pub fn new(capacity: usize, seed: u64) -> Self {
        Self {
            capacity,
            grains: Vec::with_capacity(capacity),
            grain: Self::BASE_GRAIN,
            carry: 0.0,
            rng: SeededRng::new(seed),
            emitted_mass: 0.0,
            settled_mass: 0.0,
            dispersed_mass: 0.0,
        }
    }

    pub fn capacity(&self) -> usize {
        self.capacity
    }
    pub fn count(&self) -> usize {
        self.grains.len()
    }
    pub fn grains(&self) -> &[Grain] {
        &self.grains
    }
    pub fn opacity(&self, i: usize) -> f64 {
        self.grains[i].opacity()
    }
    pub fn emitted_mass(&self) -> f64 {
        self.emitted_mass
    }
    pub fn settled_mass(&self) -> f64 {
        self.settled_mass
    }
    pub fn dispersed_mass(&self) -> f64 {
        self.dispersed_mass
    }
    pub fn airborne_mass(&self) -> f64 {
        self.carry + self.grains.iter().map(|g| g.mass).sum::<f64>()
    }

    // Emission

    /// Start releasing `total_area` px² of snow. If that would need more particles than there is room
    /// for, each particle carries more snow instead, so nothing is lost and the count stays bounded.
    pub fn begin_batch(&mut self, total_area: f64) {
        let budget = (self.capacity.saturating_sub(self.grains.len())).clamp(1, 700) as f64;
        self.grain = Self::BASE_GRAIN.max(total_area / budget);
    }

    /// Release `area` px² of snow from a column `height` tall whose base is at (x, y).
    /// `source` is the surface it came from; powder cannot land back on it for a moment.
    #[allow(clippy::too_many_arguments)]
    pub fn add(&mut self, px: f64, py: f64, height: f64, area: f64, bvx: f64, bvy: f64, spread: f64, source: i64, time: f64) {
        if !(area > 0.0) {
            return;
        }
        self.emitted_mass += area;
        let mut a = area;
        // Rare compact fragment, only from a reasonably deep column
        if a >= 12.0 && self.grains.len() < self.capacity && self.rng.unit() < 0.05 {
            let m = (a * 0.6).min(16.0);
            a -= m;
            let rng = &mut self.rng;
            let vx = bvx + rng.range(-0.5, 0.5) * spread;
            let vy = bvy + rng.range(0.0, 0.4) * spread;
            let size = (m / std::f64::consts::PI).sqrt() * rng.range(0.85, 1.1);
            let alpha = rng.range(0.85, 0.97);
            let rot = rng.range(0.0, 6.28);
            let rot_speed = rng.range(-5.0, 5.0);
            let variant = rng.below(Self::FRAGMENT_VARIANTS) as u8;
            self.grains.push(Grain {
                x: px,
                y: py + height * 0.5,
                vx,
                vy,
                size,
                alpha,
                age: 0.0,
                life: 8.0,
                mass: m,
                rot,
                rot_speed,
                kind: Self::FRAGMENT_KIND,
                variant,
                source,
                ignore_until: time + 0.35,
            });
        }
        self.carry += a;
        while self.carry >= self.grain {
            self.carry -= self.grain;
            if self.grains.len() >= self.capacity {
                self.dispersed_mass += self.grain;
                continue;
            }
            let rng = &mut self.rng;
            let x = px + rng.range(-1.5, 1.5);
            let y = py + rng.unit() * height;
            let vx = bvx + (rng.unit() + rng.unit() - 1.0) * spread;
            let vy = bvy + rng.range(-0.15, 0.55) * spread;
            let m = self.grain;
            self.emit_powder(x, y, vx, vy, m, source, time);
        }
    }

    pub fn end_batch(&mut self) {
        self.dispersed_mass += self.carry;
        self.carry = 0.0;
        self.grain = Self::BASE_GRAIN;
    }

    /// Convenience for a single small release
    #[allow(clippy::too_many_arguments)]
    pub fn burst(&mut self, x: f64, y: f64, height: f64, area: f64, vx: f64, vy: f64, spread: f64, source: i64, time: f64) {
        self.begin_batch(area);
        self.add(x, y, height, area, vx, vy, spread, source, time);
        self.end_batch();
    }

    #[allow(clippy::too_many_arguments)]
    fn emit_powder(&mut self, x: f64, y: f64, vx: f64, vy: f64, mass: f64, source: i64, time: f64) {
        let rng = &mut self.rng;
        let size = rng.range(0.5, 1.4);
        let alpha = rng.range(0.35, 0.8);
        let life = rng.range(0.9, 2.4);
        let rot = rng.range(0.0, 6.28);
        let variant = rng.below(3) as u8;
        self.grains.push(Grain {
            x,
            y,
            vx,
            vy,
            size,
            alpha,
            age: 0.0,
            life,
            mass,
            rot,
            rot_speed: 0.0,
            kind: Self::POWDER_KIND,
            variant,
            source,
            ignore_until: time + 0.35,
        });
    }

    /// One cursor-trail particle. It carries no snow, drifts on the wind and fades within about a second.
    pub fn emit_trail(&mut self, kind: u8, x: f64, y: f64, vx: f64, vy: f64) {
        if self.grains.len() >= self.capacity {
            return;
        }
        let rng = &mut self.rng;
        let rot = rng.range(0.0, 6.28);
        let rot_speed = rng.range(-2.5, 2.5);
        let variant = rng.below(3) as u8;
        let (size, alpha, life) = match kind {
            Self::SPARKLE_KIND => (rng.range(1.2, 2.6), rng.range(0.7, 1.0), rng.range(0.45, 0.9)),
            Self::GLOW_KIND => (rng.range(3.5, 5.5), rng.range(0.3, 0.5), rng.range(0.7, 1.1)),
            _ => (rng.range(1.3, 2.6), rng.range(0.55, 0.9), rng.range(0.7, 1.3)),
        };
        self.grains.push(Grain {
            x,
            y,
            vx,
            vy,
            size,
            alpha,
            age: 0.0,
            life,
            mass: 0.0,
            rot,
            rot_speed,
            kind,
            variant,
            source: i64::MIN,
            ignore_until: 0.0,
        });
    }

    /// A raindrop hit a surface at (x, y): two or three droplets jump up and out, fall back under
    /// gravity and are gone in a tenth to a third of a second. They carry nothing, ignore the wind
    /// and never land or add to a pile. Their picture number (`variant`) is always 0.
    ///
    /// A droplet lives exactly as long as its flight: up and back down to the height it started
    /// at, so it ends on the surface it came from instead of sinking below it. (The same rule as
    /// auranym/js-rain, MIT, Copyright (c) 2024 auranym, whose droplets live 250 to 400 ms.)
    pub fn emit_splash(&mut self, x: f64, y: f64) {
        let n = 2 + self.rng.below(2);
        for _ in 0..n {
            if self.grains.len() >= self.capacity {
                return;
            }
            let rng = &mut self.rng;
            let side = if rng.unit() < 0.5 { -1.0 } else { 1.0 };
            let vx = side * rng.range(20.0, 70.0);
            let vy = rng.range(40.0, 110.0);
            let size = rng.range(0.6, 1.1);
            let alpha = rng.range(0.5, 0.8);
            // Time to rise and come back to the start under gravity: twice the time to stop rising
            let life = 2.0 * vy / Self::SPLASH_GRAVITY;
            self.grains.push(Grain {
                x,
                y,
                vx,
                vy,
                size,
                alpha,
                age: 0.0,
                life,
                mass: 0.0,
                rot: 0.0,
                rot_speed: 0.0,
                kind: Self::SPLASH_KIND,
                variant: 0,
                source: i64::MIN,
                ignore_until: 0.0,
            });
        }
    }

    pub fn remove_all(&mut self) {
        self.dispersed_mass += self.grains.iter().map(|g| g.mass).sum::<f64>();
        self.grains.clear();
    }

    // Simulation

    pub fn step(&mut self, dt: f64, time: f64, wind: &WindField, surfaces: &mut SurfaceManager) {
        let bounds = surfaces.bounds();
        let powder_k = 1.0 - (-4.5 * dt).exp();
        let fragment_k = 1.0 - (-0.5 * dt).exp();
        let jitter = 420.0 * dt.sqrt();
        let mut i = self.grains.len();
        while i > 0 {
            i -= 1;
            let g = &mut self.grains[i];
            g.age += dt;
            if g.age >= g.life {
                self.dispersed_mass += g.mass;
                self.grains.swap_remove(i);
                continue;
            }
            if g.kind == Self::SPLASH_KIND {
                // Splash droplet: thrown up, pulled back down, no wind, and it never lands
                g.vy -= Self::SPLASH_GRAVITY * dt;
                g.x += g.vx * dt;
                g.y += g.vy * dt;
                continue;
            }
            let frag = g.kind == Self::FRAGMENT_KIND;
            let (au, av) = wind.sample(g.x, g.y);
            if g.kind >= Self::SPARKLE_KIND {
                // Trail: nearly weightless, carried by the same wind as the snow
                let k = 1.0 - (-3.0 * dt).exp();
                g.vy -= (if g.kind == Self::GLOW_KIND { 15.0 } else { 55.0 }) * dt;
                g.vx += (au - g.vx) * k;
                g.vy += (av - g.vy) * k;
                g.x += g.vx * dt;
                g.y += g.vy * dt;
                g.rot += g.rot_speed * dt;
                continue;
            }
            let k = if frag { fragment_k } else { powder_k };
            // Powder is light: drag dominates and it settles at 80-130 px/s. Fragments just fall.
            g.vy -= (if frag { 900.0 } else { 230.0 + 270.0 * g.size }) * dt;
            g.vx += (au - g.vx) * k;
            g.vy += (av - g.vy) * k;
            if !frag {
                // Small-scale turbulence the wind grid is too coarse to carry
                g.vx += (self.rng.unit() - 0.5) * jitter;
                g.vy += (self.rng.unit() - 0.5) * jitter;
            }
            let prev_y = g.y;
            g.x += g.vx * dt;
            g.y += g.vy * dt;
            g.rot += g.rot_speed * dt;

            if g.y < prev_y {
                let ignore = if time < g.ignore_until { g.source } else { i64::MIN };
                let (x, y, mass, radius) = (g.x, g.y, g.mass, g.size);
                if let Contact::Landed(stuck) = surfaces.contact(x, prev_y, y, mass, true, false, ignore, 1.0, None) {
                    self.settled_mass += stuck;
                    self.dispersed_mass += mass - stuck;
                    self.grains.swap_remove(i);
                    if frag {
                        self.puff(x, y + 1.0, radius, time);
                    }
                    continue;
                }
            }
            let g = &self.grains[i];
            if g.y < bounds.min_y - 20.0 || g.x < bounds.min_x - 80.0 || g.x > bounds.max_x() + 80.0 {
                self.dispersed_mass += g.mass;
                self.grains.swap_remove(i);
            }
        }
    }

    /// A few weightless specks kicked up where a fragment lands
    fn puff(&mut self, px: f64, py: f64, strength: f64, time: f64) {
        let n = 6.min(self.capacity.saturating_sub(self.grains.len()));
        for _ in 0..n {
            let x = px + self.rng.range(-strength, strength);
            let vx = self.rng.range(-60.0, 60.0);
            let vy = self.rng.range(30.0, 110.0);
            self.emit_powder(x, py, vx, vy, 0.0, i64::MIN, time);
        }
    }
}
