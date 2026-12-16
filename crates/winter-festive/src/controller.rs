//! Festive behaviour: the cursor companion and its trail, cursor bells, Santa flyovers, shooting stars
//! and the other rare events, and the wandering penguins. Ported from the festive parts of
//! `SnowModel.swift` (`updateFestive`, `updateAtmosphere`, `trigger`, `updateWalkers`, `startFlyover`).
//!
//! Pure logic. It acts on the simulation through winter-core (powder, weather, surfaces) and
//! allocates nothing per step once the walker list has room for every display.

use winter_core::{
    AppSettings, AtmosEvent, BellEvent, BellSequencer, CursorCompanion, CursorPreset, DisplayInfo, EventDirector, Happening,
    PowderSystem, SeededRng, SurfaceManager, TrailStyle, Wanderer, Weather, WindField,
};

/// Number of synthesized bell variants (`BellAudio.variants` in Swift)
pub const BELL_VARIANTS: usize = 8;

/// Base scale of the companion artwork at the "Medium" size setting
pub const BASE_SCALE: f64 = 0.6;

/// The flyover sleigh is drawn this much larger than a medium cursor sleigh
pub const FLYOVER_SIZE: f64 = 1.6;

/// What the platform layer knows about the pointer, in global coordinates (y up)
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CursorState {
    pub x: f64,
    pub y: f64,
    pub vx: f64,
    pub vy: f64,
    /// A key was pressed within the last 1.2 s
    pub typing: bool,
}

impl CursorState {
    pub fn speed(&self) -> f64 {
        self.vx.hypot(self.vy)
    }
}

/// The parts of the simulation that festive behaviour acts on, borrowed for one step
pub struct World<'a> {
    pub weather: &'a mut Weather,
    pub wind: &'a WindField,
    pub surfaces: &'a mut SurfaceManager,
    pub powder: &'a mut PowderSystem,
    pub displays: &'a [DisplayInfo],
}

/// What one step asks the audio part to play
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FestiveAudio {
    /// A single bell to ring now, if any
    pub bell: Option<BellEvent>,
    /// Level of the quiet shimmer loop, 0 when bells are off
    pub shimmer_gain: f64,
}

/// How far behind and above the cursor each companion rides at a size setting, and the spring rate
pub fn companion_offset(preset: CursorPreset, size: f64) -> (f64, f64, f64) {
    let s = BASE_SCALE * size;
    match preset {
        // The lead reindeer's nose stays clear of the pointer
        CursorPreset::Sleigh => (62.0 * s + 16.0, 16.0 * s + 8.0, 7.0),
        // Perched just above the arrow's tip
        CursorPreset::Hat => (-3.0, 9.0, 20.0),
        CursorPreset::None => (0.0, 0.0, 7.0),
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct FlyPath {
    x0: f64,
    x1: f64,
    y: f64,
    dir: f64,
    t: f64,
    bell: f64,
}

#[derive(Clone, Copy, Debug)]
struct Star {
    x: f64,
    y: f64,
    vx: f64,
    vy: f64,
    left: f64,
}

/// All festive state shared by every display
pub struct Festive {
    companion: CursorCompanion,
    companion_alpha: f64,
    preset: CursorPreset,
    trail_debt: f64,
    trail_rng: SeededRng,
    bells: BellSequencer,
    bells_on: bool,
    /// Decides when flyovers and rare events happen
    pub director: EventDirector,
    walkers: Vec<(i64, Wanderer)>,
    flyer: CursorCompanion,
    flyover_active: bool,
    fly_path: FlyPath,
    star: Option<Star>,
    event_rng: SeededRng,
    step_bell: Option<BellEvent>,
    seed: u64,
}

impl Festive {
    /// `seed` is the model seed; the penguins derive theirs from it, like the Swift app
    pub fn new(seed: u64) -> Self {
        Self {
            companion: CursorCompanion::new(),
            companion_alpha: 0.0,
            preset: CursorPreset::None,
            trail_debt: 0.0,
            trail_rng: SeededRng::new(0x7A11),
            bells: BellSequencer::new(BELL_VARIANTS, 0xBE11),
            bells_on: false,
            director: EventDirector::new(0xA7305),
            walkers: Vec::with_capacity(8),
            flyer: CursorCompanion::new(),
            flyover_active: false,
            fly_path: FlyPath::default(),
            star: None,
            event_rng: SeededRng::new(0xE7E7),
            step_bell: None,
            seed,
        }
    }

    pub fn companion(&self) -> &CursorCompanion {
        &self.companion
    }
    /// Fades to 0.2 while the user types, and to 0 with no companion
    pub fn companion_alpha(&self) -> f64 {
        self.companion_alpha
    }
    pub fn flyer(&self) -> &CursorCompanion {
        &self.flyer
    }
    pub fn flyover_active(&self) -> bool {
        self.flyover_active
    }
    pub fn shooting_star_active(&self) -> bool {
        self.star.is_some()
    }
    /// The penguin on display `display_id`, while characters are on
    pub fn walker(&self, display_id: i64) -> Option<&Wanderer> {
        self.walkers.iter().find(|(id, _)| *id == display_id).map(|(_, w)| w)
    }

    /// Copy the user's choices into the event director. Cheap; call when settings change or every step.
    pub fn apply_settings(&mut self, s: &AppSettings) {
        self.director.events_enabled = s.events;
        self.director.set_flyover_gap(s.flyover_gap);
    }

    /// One fixed simulation step. Call it where Swift's `SnowModel.step` called `updateCursor` (after
    /// the window poll, before the weather step): it covers `updateFestive`, `updateAtmosphere` and
    /// `updateWalkers`. `reduce_motion` is the system setting combined with "respect Reduce Motion".
    pub fn step(
        &mut self,
        dt: f64,
        time: f64,
        s: &AppSettings,
        reduce_motion: bool,
        cursor: &CursorState,
        world: World<'_>,
    ) -> FestiveAudio {
        self.apply_settings(s);
        let bells_on = s.bells && !s.muted;
        if self.bells_on && !bells_on {
            self.bells.reset();
        }
        self.bells_on = bells_on;
        self.step_bell = None;

        let mut world = world;
        let bounds = world.surfaces.bounds();
        self.update_cursor_festive(dt, s, reduce_motion, cursor, world.powder, bounds);
        self.update_atmosphere(dt, time, reduce_motion, &mut world);
        self.update_walkers(dt, s, reduce_motion, world.displays);

        FestiveAudio { bell: self.step_bell, shimmer_gain: if bells_on { self.bells.shimmer_gain() } else { 0.0 } }
    }

    fn update_cursor_festive(
        &mut self,
        dt: f64,
        s: &AppSettings,
        reduce_motion: bool,
        cursor: &CursorState,
        powder: &mut PowderSystem,
        bounds: winter_core::Rect,
    ) {
        if s.companion != self.preset {
            // presetChanged()
            self.preset = s.companion;
            self.companion = CursorCompanion::new();
            self.companion_alpha = 0.0;
            self.trail_debt = 0.0;
        }
        let preset = if reduce_motion { CursorPreset::None } else { s.companion };
        let style = if reduce_motion { TrailStyle::None } else { s.trail };
        let (mut ex, mut ey, mut evx, mut evy) = (cursor.x, cursor.y, cursor.vx, cursor.vy);
        if preset == CursorPreset::None {
            self.companion_alpha = 0.0;
        } else {
            let (ox, oy, w) = companion_offset(preset, s.companion_size);
            self.companion.update(dt, cursor.x, cursor.y, ox, oy, w);
            // Step back while the user is typing, so it never sits over the text being written
            let target = if cursor.typing { 0.2 } else { 1.0 };
            self.companion_alpha += (target - self.companion_alpha) * (dt / 0.25).min(1.0);
            if preset == CursorPreset::Sleigh {
                // The trail leaves from the back of the sleigh
                let k = BASE_SCALE * s.companion_size;
                let c = &self.companion;
                ex = c.x - c.facing * 44.0 * k;
                ey = c.y - 4.0 * k;
                evx = c.vx;
                evy = c.vy;
            }
        }
        if style != TrailStyle::None {
            // Emission follows speed and is capped low: a slow cursor leaves almost nothing behind
            let v = evx.hypot(evy);
            self.trail_debt += if v < 50.0 { 0.0 } else { (v / 28.0).min(30.0) * s.trail_intensity * dt };
            while self.trail_debt >= 1.0 {
                self.trail_debt -= 1.0;
                let kind = self.trail_kind(style);
                let r = &mut self.trail_rng;
                let (x, y) = (ex + r.range(-5.0, 5.0), ey + r.range(-5.0, 5.0));
                let (vx, vy) = (evx * 0.12 + r.range(-22.0, 22.0), evy * 0.12 + r.range(-22.0, 22.0));
                powder.emit_trail(kind, x, y, vx, vy);
            }
        }
        // Cursor bells ring only when something festive follows the cursor
        if self.bells_on && (preset != CursorPreset::None || style != TrailStyle::None) {
            let speed = if cursor.typing { 0.0 } else { cursor.speed() };
            self.step_bell = self.bells.step(dt, speed, pan(bounds, cursor.x));
        }
    }

    fn trail_kind(&mut self, style: TrailStyle) -> u8 {
        let r = self.trail_rng.unit();
        match style {
            TrailStyle::Snow => PowderSystem::TRAIL_FLAKE_KIND,
            TrailStyle::Gold => {
                if r < 0.85 {
                    PowderSystem::SPARKLE_KIND
                } else {
                    PowderSystem::GLOW_KIND
                }
            }
            _ => {
                if r < 0.5 {
                    PowderSystem::SPARKLE_KIND
                } else if r < 0.9 {
                    PowderSystem::TRAIL_FLAKE_KIND
                } else {
                    PowderSystem::GLOW_KIND
                }
            }
        }
    }

    fn update_walkers(&mut self, dt: f64, s: &AppSettings, reduce_motion: bool, displays: &[DisplayInfo]) {
        if !s.characters || reduce_motion {
            self.walkers.clear();
            return;
        }
        for d in displays {
            let k = match self.walkers.iter().position(|(id, _)| *id == d.id) {
                Some(k) => k,
                None => {
                    let w = Wanderer::new(d.rect.min_x + d.rect.width * 0.3, self.seed ^ d.id as u64);
                    self.walkers.push((d.id, w));
                    self.walkers.len() - 1
                }
            };
            let (minx, maxx) = (d.rect.min_x + 24.0, d.rect.max_x() - 24.0);
            self.walkers[k].1.step(dt * s.animation.max(0.3), minx, maxx);
        }
        if self.walkers.len() > displays.len() {
            self.walkers.retain(|(id, _)| displays.iter().any(|d| d.id == *id));
        }
    }

    /// Send Santa across a display now (also the menu's "Fly Santa Now")
    pub fn start_flyover(&mut self, time: f64, displays: &[DisplayInfo]) {
        if self.flyover_active || displays.is_empty() {
            return;
        }
        let d = displays[self.event_rng.below(displays.len() as u64) as usize].rect;
        let dir = if self.event_rng.unit() < 0.5 { 1.0 } else { -1.0 };
        // High in the sky, so it passes above most of what you are working on
        let (x0, x1) = if dir > 0.0 { (d.min_x - 140.0, d.max_x() + 140.0) } else { (d.max_x() + 140.0, d.min_x - 140.0) };
        let y = d.min_y + d.height * self.event_rng.range(0.66, 0.86);
        self.fly_path = FlyPath { x0, x1, y, dir, t: 0.0, bell: 0.4 };
        self.flyer = CursorCompanion::new();
        self.flyover_active = true;
        self.director.hold((d.width + 280.0) / 230.0 + 5.0, time);
    }

    fn update_atmosphere(&mut self, dt: f64, time: f64, reduce_motion: bool, world: &mut World<'_>) {
        if !reduce_motion {
            match self.director.step(time) {
                Some(Happening::Flyover) => self.start_flyover(time, world.displays),
                Some(Happening::Event(e)) => self.trigger(e, time, world),
                None => {}
            }
        }
        let bounds = world.surfaces.bounds();

        if self.flyover_active {
            let p = &mut self.fly_path;
            p.t += dt;
            let span = (p.x1 - p.x0).abs();
            let u = p.t * 230.0 / span;
            let x = p.x0 + (p.x1 - p.x0) * u;
            let y = p.y + 46.0 * (u * std::f64::consts::PI).sin(); // a shallow arc
            self.flyer.update(dt, x, y, 0.0, 0.0, 9.0);
            // The same trail as the cursor sleigh, carried by the same wind
            let r = &mut self.event_rng;
            if r.unit() < 16.0 * dt {
                let k = r.unit();
                let kind = if k < 0.55 {
                    PowderSystem::SPARKLE_KIND
                } else if k < 0.9 {
                    PowderSystem::TRAIL_FLAKE_KIND
                } else {
                    PowderSystem::GLOW_KIND
                };
                let tx = self.flyer.x - p.dir * 44.0 * FLYOVER_SIZE * BASE_SCALE + r.range(-4.0, 4.0);
                let ty = self.flyer.y - 3.0 + r.range(-4.0, 4.0);
                let tvx = self.flyer.vx * 0.1 + r.range(-18.0, 18.0);
                let tvy = r.range(-18.0, 18.0);
                world.powder.emit_trail(kind, tx, ty, tvx, tvy);
            }
            // Distant bells: quiet, irregular, panned to where the sleigh is
            p.bell -= dt;
            if self.bells_on && self.step_bell.is_none() && p.bell <= 0.0 {
                p.bell = r.range(0.45, 0.95);
                let variant = r.below(BELL_VARIANTS as u64) as usize;
                let gain = r.range(0.18, 0.3);
                self.step_bell = Some(BellEvent { variant, gain, pan: pan(bounds, self.flyer.x).clamp(-1.0, 1.0) });
            }
            if u >= 1.0 {
                self.flyover_active = false;
            }
        }

        if let Some(mut st) = self.star {
            // A shooting star is just a fast point shedding glow: the streak is its fading trail
            let r = &mut self.event_rng;
            for _ in 0..3 {
                let kind = if r.unit() < 0.6 { PowderSystem::GLOW_KIND } else { PowderSystem::SPARKLE_KIND };
                let (x, y) = (st.x + r.range(-1.0, 1.0), st.y + r.range(-1.0, 1.0));
                world.powder.emit_trail(kind, x, y, st.vx * 0.02, st.vy * 0.02);
                st.x += st.vx * dt / 3.0;
                st.y += st.vy * dt / 3.0;
            }
            st.left -= dt;
            self.star = (st.left > 0.0).then_some(st);
        }
    }

    /// Start one atmospheric event now (also the menu's event triggers). Each acts through the
    /// weather, the wind or the particle system.
    pub fn trigger(&mut self, e: AtmosEvent, time: f64, world: &mut World<'_>) {
        if world.displays.is_empty() {
            return;
        }
        let r = &mut self.event_rng;
        let d = world.displays[r.below(world.displays.len() as u64) as usize].rect;
        match e {
            AtmosEvent::ShootingStar => {
                let dir = if r.unit() < 0.5 { 1.0 } else { -1.0 };
                let x = d.min_x + d.width * r.range(0.25, 0.75);
                let y = d.min_y + d.height * r.range(0.78, 0.93);
                let vx = dir * r.range(900.0, 1300.0);
                let vy = -r.range(280.0, 480.0);
                let left = r.range(0.35, 0.55);
                self.star = Some(Star { x, y, vx, vy, left });
            }
            AtmosEvent::Gust => world.weather.trigger_gust(),
            AtmosEvent::Intensity => {
                let amount = if r.unit() < 0.6 { 0.45 } else { -0.35 };
                world.weather.shift_intensity(amount);
            }
            AtmosEvent::BlownPowder => {
                let u = world.wind.sample(d.min_x + d.width / 2.0, d.min_y + d.height / 2.0).0;
                let pick = r.below(1000) as i64;
                if !world.surfaces.blow_powder(u, pick, world.powder, time) {
                    world.weather.trigger_gust();
                }
            }
            AtmosEvent::Formation => {
                // A small six-armed figure of flakes and sparkles that hangs for a moment and drifts apart
                let cx = d.min_x + d.width * r.range(0.15, 0.85);
                let cy = d.min_y + d.height * r.range(0.55, 0.9);
                world.powder.emit_trail(PowderSystem::GLOW_KIND, cx, cy, 0.0, 0.0);
                for arm in 0..6 {
                    let (sa, ca) = (arm as f64 * std::f64::consts::PI / 3.0).sin_cos();
                    for k in 1..=4 {
                        let rad = k as f64 * 7.0;
                        let kind = if k == 4 { PowderSystem::SPARKLE_KIND } else { PowderSystem::TRAIL_FLAKE_KIND };
                        world.powder.emit_trail(kind, cx + ca * rad, cy + sa * rad, ca * 5.0, sa * 5.0);
                    }
                }
            }
        }
    }
}

fn pan(b: winter_core::Rect, x: f64) -> f64 {
    if b.width > 0.0 {
        (x - b.min_x) / b.width * 2.0 - 1.0
    } else {
        0.0
    }
}
