//! Falling snowflakes.
//!
//! Each flake has its own terminal fall speed and its own responsiveness to the air, and is pulled
//! toward the local wind velocity. Small flakes follow the air closely; big ones lag and sway. Storage
//! is struct-of-arrays with a fixed capacity, so stepping never allocates and the particle count is
//! bounded by construction.
//!
//! The same storage carries what falls in the other seasons (leaves, petals, rain, confetti). Those
//! are described by a `FallSpec` and go through their own spawn code and a few extra lines in the
//! step. With no `FallSpec` set, everything here is the snow it has always been: the same random
//! numbers in the same order and the same arithmetic.

use crate::fall::{FallSpec, Landing};
use crate::random::SeededRng;
use crate::surfaces::{Contact, SurfaceManager};
use crate::weather::WeatherParams;
use crate::wind::WindField;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum FlakeKind {
    /// Tiny powder-like grain; the bulk of any snowfall
    Speck = 0,
    /// Small irregular clump of crystals
    Tuft = 1,
    /// Big fluffy aggregate; uncommon
    Large = 2,
    /// Recognisable six-armed crystal close to the viewer; rare
    Crystal = 3,
}

/// What the flakes need to know about the world each step.
#[derive(Clone, Copy, Debug)]
pub struct FlakeEnvironment {
    /// The display this flake system covers, in global coordinates
    pub min_x: f64,
    pub min_y: f64,
    pub width: f64,
    pub height: f64,
    /// Index of that display in `SurfaceManager::displays()`
    pub display: usize,
    /// Multiplies the weather's density (adaptive quality)
    pub density_scale: f64,
    /// How strongly the moving cursor disturbs nearby flakes: 0 off, 1 normal
    pub cursor_strength: f64,
    pub cursor_x: f64,
    pub cursor_y: f64,
    pub cursor_vx: f64,
    pub cursor_vy: f64,
    /// False disables the cursor's air wake (Reduce Motion, or no cursor)
    pub cursor_active: bool,
    /// Share of small flakes that fall in front of windows instead of behind them (0...1)
    pub foreground_fraction: f64,
}

impl FlakeEnvironment {
    pub fn new(width: f64, height: f64) -> Self {
        Self {
            min_x: 0.0,
            min_y: 0.0,
            width,
            height,
            display: 0,
            density_scale: 1.0,
            cursor_strength: 1.0,
            cursor_x: 0.0,
            cursor_y: 0.0,
            cursor_vx: 0.0,
            cursor_vy: 0.0,
            cursor_active: false,
            foreground_fraction: 0.25,
        }
    }
}

/// One flake's state. Kept together (array-of-structs) because the step loop reads and writes nearly
/// every field of a flake at once; one flake is two cache lines.
#[derive(Clone, Copy, Debug, Default)]
pub struct Flake {
    pub x: f64,
    pub y: f64,
    pub vx: f64,
    pub vy: f64,
    /// Visual radius in px
    pub size: f64,
    pub alpha: f64,
    /// 1 normally; drops to 0 as a flake passes behind a window, so it fades instead of popping
    pub fade: f64,
    pub rot: f64,
    pub rot_speed: f64,
    pub terminal: f64,
    pub response: f64,
    pub wind_factor: f64,
    pub phase: f64,
    pub flutter_freq: f64,
    pub flutter_amp: f64,
    pub kind: u8,
    pub variant: u8,
    /// Depth band: 0 far, 1 middle, 2 near (drawn in front of the piles)
    pub band: u8,
    pub front: bool,
    /// Which of its season's colours this piece has (0 for snow)
    pub tint: u8,
}

#[derive(Clone, Debug)]
pub struct FlakeSystem {
    capacity: usize,
    flakes: Vec<Flake>,
    spawn_debt: f64,
    rng: SeededRng,
    spawned: u64,
    landed: u64,
    skipped_spawns: u64,
    /// What falls instead of snow; `None` is the snow path
    fall: Option<&'static FallSpec>,
    /// `FallSpec::mean_inverse_speed` of `fall`, worked out once when it is set
    fall_inverse_speed: f64,
    /// Where pieces landed during the last step (only with `Landing::Splash`)
    landings: Vec<(f64, f64)>,
}

impl FlakeSystem {
    /// Texture variants available per kind, indexed by `FlakeKind as usize`
    pub const VARIANT_COUNTS: [u64; 4] = [3, 4, 3, 3];
    const MARGIN: f64 = 40.0;
    /// Mean of 1 / terminal speed over the depth range, used to turn a target count into a spawn rate
    const MEAN_INVERSE_SPEED: f64 = 0.02044;
    pub const DOCK_GAIN: f64 = 2.5;
    /// The most landings remembered from one step
    pub const MAX_LANDINGS: usize = 64;

    pub fn new(capacity: usize, seed: u64) -> Self {
        Self {
            capacity,
            flakes: Vec::with_capacity(capacity),
            spawn_debt: 0.0,
            rng: SeededRng::new(seed),
            spawned: 0,
            landed: 0,
            skipped_spawns: 0,
            fall: None,
            fall_inverse_speed: Self::MEAN_INVERSE_SPEED,
            landings: Vec::new(),
        }
    }

    pub fn capacity(&self) -> usize {
        self.capacity
    }
    pub fn count(&self) -> usize {
        self.flakes.len()
    }
    /// The live flakes
    pub fn flakes(&self) -> &[Flake] {
        &self.flakes
    }
    pub fn spawned(&self) -> u64 {
        self.spawned
    }
    pub fn landed(&self) -> u64 {
        self.landed
    }
    pub fn skipped_spawns(&self) -> u64 {
        self.skipped_spawns
    }

    /// What falls instead of snow, if anything
    pub fn fall(&self) -> Option<&'static FallSpec> {
        self.fall
    }

    /// Switch between snow (`None`) and a season's pieces. Everything in the air is removed, because
    /// a flake's numbers mean something different on the other path.
    pub fn set_fall(&mut self, spec: Option<&'static FallSpec>) {
        self.fall = spec;
        self.fall_inverse_speed = spec.map_or(Self::MEAN_INVERSE_SPEED, |s| s.mean_inverse_speed());
        self.flakes.clear();
        self.spawn_debt = 0.0;
        self.landings.clear();
        if spec.is_some_and(|s| s.landing == Landing::Splash) {
            // Room for a full step's landings now, so stepping never allocates
            self.landings.reserve(Self::MAX_LANDINGS);
        }
    }

    /// Where pieces landed during the last step, as (x, height of the surface they hit). Only filled
    /// when the season's landing is `Landing::Splash`, and never more than `MAX_LANDINGS` a step.
    pub fn drain_landings(&mut self) -> impl Iterator<Item = (f64, f64)> + '_ {
        self.landings.drain(..)
    }

    /// How many flakes the weather wants in the air over this screen
    pub fn target_count(&self, env: &FlakeEnvironment, w: &WeatherParams) -> f64 {
        (self.capacity as f64).min(w.density * env.density_scale * env.width * env.height / WeatherParams::REFERENCE_AREA)
    }

    // Spawning

    /// Fill the sky at start-up so the screen does not begin empty
    pub fn populate(&mut self, env: &FlakeEnvironment, weather: &WeatherParams, surfaces: &SurfaceManager) {
        let n = self.target_count(env, weather) as usize;
        for _ in 0..n {
            let y = env.min_y + self.rng.range(0.0, env.height);
            self.spawn(env, weather, surfaces, Some(y));
        }
    }

    /// Create one flake above the screen (or at `start_y`). Returns false if there was no room, or if
    /// the flake would only have landed out of sight at the top of the screen.
    pub fn spawn(&mut self, env: &FlakeEnvironment, w: &WeatherParams, surfaces: &SurfaceManager, start_y: Option<f64>) -> bool {
        if let Some(spec) = self.fall {
            return self.spawn_piece(spec, env, w, surfaces, start_y);
        }
        if self.flakes.len() >= self.capacity {
            return false;
        }
        let rng = &mut self.rng;
        let px = env.min_x + rng.range(-Self::MARGIN, env.width + Self::MARGIN);

        let pick = rng.unit() * (w.speck + w.tuft + w.large + w.crystal);
        let k = if pick < w.speck {
            FlakeKind::Speck
        } else if pick < w.speck + w.tuft {
            FlakeKind::Tuft
        } else if pick < w.speck + w.tuft + w.large {
            FlakeKind::Large
        } else {
            FlakeKind::Crystal
        };

        // Depth: 0 = far away (small, faint, slow), 1 = close
        let mut z = rng.unit();
        let mut radius;
        let mut a;
        match k {
            FlakeKind::Speck => {
                radius = 0.7 + 0.8 * z + rng.range(0.0, 0.25);
                a = 0.30 + 0.50 * z;
            }
            FlakeKind::Tuft => {
                radius = 1.5 + 1.6 * z + rng.range(0.0, 0.5);
                a = 0.36 + 0.50 * z;
            }
            FlakeKind::Large => {
                z = 0.55 + 0.45 * z;
                radius = 3.1 + rng.range(0.0, 1.6);
                a = 0.62 + 0.25 * z;
            }
            FlakeKind::Crystal => {
                z = 0.7 + 0.3 * z;
                radius = 4.2 + rng.range(0.0, 2.4);
                a = 0.78 + 0.15 * z;
            }
        }
        a = (a + rng.range(-0.07, 0.07)).min(0.95);
        radius *= w.size_scale;

        let is_front = z < 0.6 && (k as u8) <= FlakeKind::Tuft as u8 && rng.unit() < env.foreground_fraction;
        if start_y.is_none() && !is_front && surfaces.is_sky_blocked(px, env.display) {
            self.skipped_spawns += 1;
            return false;
        }

        self.spawned += 1;
        let y = start_y.unwrap_or_else(|| env.min_y + env.height + rng.range(2.0, 30.0));
        // Big aggregates are fluffy and fall a little slower than their size suggests
        let terminal = (22.0 + 70.0 * z) * rng.range(0.85, 1.15) * w.fall_speed * if k == FlakeKind::Large { 0.85 } else { 1.0 };
        let phase = rng.range(0.0, 6.283);
        let flutter_freq = rng.range(0.7, 2.3) / (1.0 + radius * 0.12);
        let flutter_amp = radius * rng.range(3.5, 9.0);
        let rot = rng.range(0.0, 6.283);
        let rot_speed = if k == FlakeKind::Speck { 0.0 } else { rng.range(-1.1, 1.1) };
        let variant = rng.below(Self::VARIANT_COUNTS[k as usize]) as u8;
        self.flakes.push(Flake {
            x: px,
            y,
            vx: 0.0,
            vy: -terminal,
            size: radius,
            alpha: a,
            fade: 1.0,
            rot,
            rot_speed,
            terminal,
            response: 7.0 / (1.0 + radius * 0.8),
            wind_factor: 0.45 + 0.65 * z, // parallax: distant air appears to move less
            phase,
            flutter_freq,
            flutter_amp,
            kind: k as u8,
            variant,
            band: if z >= 0.72 { 2 } else if z >= 0.4 { 1 } else { 0 },
            front: is_front,
            tint: 0,
        });
        true
    }

    /// `spawn` for a season's pieces: the same steps as for snow, with every number read from `spec`.
    fn spawn_piece(&mut self, spec: &'static FallSpec, env: &FlakeEnvironment, w: &WeatherParams, surfaces: &SurfaceManager,
                   start_y: Option<f64>) -> bool {
        if self.flakes.len() >= self.capacity {
            return false;
        }
        let pieces = spec.used_pieces();
        let total: f64 = pieces.iter().map(|p| p.weight.max(0.0)).sum();
        if !(total > 0.0) {
            return false;
        }
        let lerp = |v: [f64; 2], t: f64| v[0] + (v[1] - v[0]) * t;
        let rng = &mut self.rng;
        let px = env.min_x + rng.range(-Self::MARGIN, env.width + Self::MARGIN);

        // Which piece, by its share of the mix
        let pick = rng.unit() * total;
        let mut kind = pieces.len() - 1;
        let mut sum = 0.0;
        for (i, p) in pieces.iter().enumerate() {
            sum += p.weight.max(0.0);
            if pick < sum {
                kind = i;
                break;
            }
        }
        let p = &pieces[kind];

        // Depth: 0 = far away (small, faint, slow), 1 = close
        let z = rng.unit();
        let radius = lerp(p.radius, z) * rng.range(0.85, 1.15) * w.size_scale;
        let a = (lerp(p.alpha, z) + rng.range(-0.05, 0.05)).min(0.98).max(0.0);

        let is_front = z < 0.6 && rng.unit() < env.foreground_fraction;
        if start_y.is_none() && !is_front && surfaces.is_sky_blocked(px, env.display) {
            self.skipped_spawns += 1;
            return false;
        }

        self.spawned += 1;
        let y = start_y.unwrap_or_else(|| env.min_y + env.height + rng.range(2.0, 30.0));
        let terminal = lerp(p.terminal, z) * rng.range(0.9, 1.1) * w.fall_speed;
        let phase = rng.range(0.0, 6.283);
        let flutter_freq = rng.range(p.sway_freq[0], p.sway_freq[1]);
        let flutter_amp = rng.range(p.sway[0], p.sway[1]);
        let rot = rng.range(0.0, 6.283);
        let rot_speed = rng.range(p.spin[0], p.spin[1]) * if rng.unit() < 0.5 { -1.0 } else { 1.0 };
        let variant = rng.below(p.variants.max(1) as u64) as u8;
        let tint = rng.below(p.tints.max(1) as u64) as u8;
        self.flakes.push(Flake {
            x: px,
            y,
            vx: 0.0,
            vy: -terminal,
            size: radius,
            alpha: a,
            fade: 1.0,
            rot,
            rot_speed,
            terminal,
            response: p.response,
            wind_factor: 0.45 + 0.65 * z, // parallax: distant air appears to move less
            phase,
            flutter_freq,
            flutter_amp,
            kind: kind as u8,
            variant,
            band: if z >= 0.72 { 2 } else if z >= 0.4 { 1 } else { 0 },
            front: is_front,
            tint,
        });
        true
    }

    pub fn remove_all(&mut self) {
        self.flakes.clear();
    }

    // Simulation

    pub fn step(&mut self, dt: f64, env: &FlakeEnvironment, wind: &WindField, surfaces: &mut SurfaceManager, w: &WeatherParams) {
        // Spawn at the rate that keeps the target number airborne over open sky. Because this is a
        // rate and not "top up to N", a screen covered by a maximized window costs almost nothing.
        let rate = self.target_count(env, w) * w.fall_speed / (env.height * Self::MEAN_INVERSE_SPEED);
        // A season's pieces fall at their own speeds, so the same target count needs a different rate
        let fall = self.fall;
        let rate = if fall.is_some() { self.target_count(env, w) * w.fall_speed / (env.height * self.fall_inverse_speed) } else { rate };
        // What one landing piece adds to a pile, before its size (`None` on the snow path)
        let piece_area = fall.map(|s| if s.landing == Landing::Pile { w.accumulation * s.area } else { 0.0 });
        let splashes = fall.is_some_and(|s| s.landing == Landing::Splash);
        self.landings.clear();
        self.spawn_debt = (self.spawn_debt + rate * dt).min(40.0);
        while self.spawn_debt >= 1.0 {
            self.spawn_debt -= 1.0;
            self.spawn(env, w, surfaces, None);
        }

        let cursor_speed = env.cursor_vx.hypot(env.cursor_vy).min(2500.0);
        let wake = env.cursor_active && env.cursor_strength > 0.0 && cursor_speed > 60.0;
        let wake_radius = 80.0;
        let wake_gain = (dt * 8.0).min(1.0) * env.cursor_strength;
        let left = env.min_x - Self::MARGIN;
        let right = env.min_x + env.width + Self::MARGIN;
        let floor = env.min_y - 20.0;
        let ceiling = env.min_y + env.height + 120.0;
        let wrap = env.width + 2.0 * Self::MARGIN;

        let mut i = self.flakes.len();
        while i > 0 {
            i -= 1;
            let f = &mut self.flakes[i];
            let (au, av) = wind.sample(f.x, f.y);
            f.phase += f.flutter_freq * dt;
            // Two incommensurate harmonics: a flake never repeats the same sway twice
            let flutter = (f.phase.sin() + 0.4 * (f.phase * 2.3 + 1.1).sin()) * f.flutter_amp;
            let k = 1.0 - (-f.response * dt).exp();
            f.vx += (au * f.wind_factor + flutter - f.vx) * k;
            f.vy += (av * f.wind_factor - f.terminal - f.vy) * k;
            if let Some(spec) = fall {
                // Lift: the piece sinks slowest while it glides sideways fastest. The line above pulled
                // it toward `terminal`; this takes off the share that makes the pull toward
                // `terminal * (1 - lift * sin(phase)^2)`. It also rocks in time with the sway.
                let p = &spec.pieces[f.kind as usize];
                let s = f.phase.sin();
                f.vy += f.terminal * p.lift * s * s * k;
                f.rot += p.rock * f.phase.cos() * f.flutter_freq * dt;
            }

            if wake {
                let dx = f.x - env.cursor_x;
                let dy = f.y - env.cursor_y;
                let d2 = dx * dx + dy * dy;
                if d2 < wake_radius * wake_radius {
                    let d = d2.sqrt();
                    let mut g = 1.0 - d / wake_radius;
                    g *= g * wake_gain;
                    // Dragged along a little, and pushed aside a little
                    f.vx += env.cursor_vx * 0.25 * g + (if d > 1.0 { dx / d } else { 0.0 }) * cursor_speed * 0.08 * g;
                    f.vy += env.cursor_vy * 0.25 * g + (if d > 1.0 { dy / d } else { 0.0 }) * cursor_speed * 0.08 * g;
                }
            }

            let prev_y = f.y;
            f.x += f.vx * dt;
            f.y += f.vy * dt;
            f.rot += f.rot_speed * dt;
            if f.x < left {
                f.x += wrap;
            } else if f.x > right {
                f.x -= wrap;
            }

            let is_front = f.front;
            let mut behind = false;
            if f.y < prev_y {
                let (x, y, area) = (f.x, f.y, w.accumulation * 2.0 * f.size);
                let area = match piece_area {
                    Some(a) => a * f.size,
                    None => area,
                };
                match surfaces.contact(x, prev_y, y, area, !is_front, !is_front, i64::MIN, Self::DOCK_GAIN, Some(env.display)) {
                    Contact::Landed(_) => {
                        self.landed += 1;
                        if splashes && self.landings.len() < Self::MAX_LANDINGS {
                            self.landings.push((x, surfaces.last_landing_y()));
                        }
                        self.flakes.swap_remove(i);
                        continue;
                    }
                    Contact::Behind => behind = true,
                    Contact::None => {}
                }
            }
            let f = &mut self.flakes[i];
            if behind {
                f.fade -= dt / 0.15;
                if f.fade <= 0.0 {
                    self.flakes.swap_remove(i);
                    continue;
                }
            } else if f.fade < 1.0 {
                f.fade = (f.fade + dt / 0.3).min(1.0);
            }
            if f.y < floor || f.y > ceiling {
                self.flakes.swap_remove(i);
            }
        }
    }
}
