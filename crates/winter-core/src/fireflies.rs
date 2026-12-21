//! Fireflies: the summer-night effect. Nothing falls in summer; after dark a few small lights drift
//! slowly over the desktop and blink.
//!
//! Each fly wanders on a path that always curves: its course drifts toward a turning speed that is
//! picked anew every second or two, and it flies along that course weaving gently from side to
//! side, which reads as bobbing. Before an edge of the area it keeps to, it turns back. Each fly also has a home
//! spot and leans back toward it when it has strayed far, and homes are picked apart from each
//! other, so the flies stay spread over the screen instead of bunching up by chance. A fly is dark
//! most of the time and gives a soft pulse of light every few seconds, on a rhythm of its own.
//! Flies do not know about windows.
//!
//! Coordinates are the ones the flakes use: global points, origin bottom-left, y up.
//!
//! Storage has a fixed capacity, so stepping never allocates. A step costs a few dozen
//! multiplications for each fly and no sine or cosine: courses are turned by a small rotation.
//! Random numbers are drawn only when a fly picks a new turn or starts a new pulse, so the same seed
//! and the same calls give the same night.

use crate::geometry::Rect;
use crate::random::SeededRng;

/// What is drawn of one fly.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Firefly {
    pub x: f64,
    pub y: f64,
    /// Radius of its bright middle in px. The glow around it is several times as wide.
    pub size: f64,
    /// How bright it is this instant, 0 to 1. At 0 it is dark and must not be drawn.
    pub glow: f64,
    /// In front: bigger, brighter and a little faster than the rest
    pub near: bool,
    /// A number of its own, never used twice, so one fly can be followed from frame to frame
    /// (its place in the list changes when another fly leaves)
    pub id: u32,
}

/// What is not drawn: how one fly moves and when it lights up.
#[derive(Clone, Copy, Debug)]
struct Motion {
    /// The course it is on, kept one unit long. It flies along this swung a little to one side
    /// and the other by the weave.
    hx: f64,
    hy: f64,
    /// px/s now, and the speed it is easing toward
    speed: f64,
    speed_goal: f64,
    /// Turning in radians per second now, and the turning it is easing toward
    turn: f64,
    turn_goal: f64,
    /// Seconds until it picks a new turning and a new speed
    wander_in: f64,
    /// The spot it wanders around
    home_x: f64,
    home_y: f64,
    /// The weave: a point going round a circle (kept one unit long), how fast it goes round in
    /// radians per second, and how far it swings the fly off its course to each side, in radians
    wc: f64,
    ws: f64,
    weave_freq: f64,
    swing: f64,
    /// Seconds since this pulse began; below zero while a new fly waits for its first one
    clock: f64,
    /// Seconds from the start of this pulse to the start of the next
    period: f64,
    /// Seconds this pulse stays at its brightest
    hold: f64,
    /// Above 0: a second pulse starts this many seconds after the first
    second: f64,
    /// Seconds from the start of this pulse until the fly is dark again
    lit: f64,
    /// Brightest this pulse gets, 0 to 1
    peak: f64,
    /// The fly's own numbers, which each pulse varies a little: seconds between pulses, how bright,
    /// and how often it pulses twice (0 to 1)
    rhythm: f64,
    brightness: f64,
    doubles: f64,
    /// Asked to go: it finishes the pulse it is in and is removed once it is dark
    leaving: bool,
}

/// The part of a display the flies keep to, and how far from each of its edges they start turning back
#[derive(Clone, Copy, Debug)]
struct Roam {
    left: f64,
    right: f64,
    bottom: f64,
    top: f64,
    /// Width of the turning-back strip along the sides, and along the bottom and top
    side_strip: f64,
    level_strip: f64,
    /// One over each of those (0 when the area is too small to have a strip)
    inv_side: f64,
    inv_level: f64,
}

impl Roam {
    fn of(b: &Rect) -> Self {
        let (w, h) = (b.width.max(0.0), b.height.max(0.0));
        let inset = FireflySystem::SIDE_INSET.min(w * 0.5);
        let left = b.min_x + inset;
        let right = b.min_x + w - inset;
        let bottom = b.min_y + (FireflySystem::BOTTOM_INSET + FireflySystem::BOTTOM_SHARE * h).min(h * 0.5);
        let top = (b.min_y + FireflySystem::TOP_SHARE * h).max(bottom);
        let side_strip = FireflySystem::STRIP.min((right - left) * 0.3);
        let level_strip = FireflySystem::STRIP.min((top - bottom) * 0.3);
        Roam {
            left,
            right,
            bottom,
            top,
            side_strip,
            level_strip,
            inv_side: if side_strip > 0.0 { 1.0 / side_strip } else { 0.0 },
            inv_level: if level_strip > 0.0 { 1.0 / level_strip } else { 0.0 },
        }
    }

    /// A place for a fly to start and to have its home: anywhere in the area but its turning-back
    /// strips, so a fly near its home is left to wander
    fn spot(&self, rng: &mut SeededRng) -> (f64, f64) {
        let x = rng.range(self.left + self.side_strip, self.right - self.side_strip);
        let y = rng.range(self.bottom + self.level_strip, self.top - self.level_strip);
        (x, y)
    }
}

/// 0 when a fly is a strip's width or more inside an edge, rising to 1 at the edge and staying 1
/// beyond it. `d` is how far inside the edge the fly is and `inv` is one over the strip's width.
#[inline(always)]
fn closeness(d: f64, inv: f64) -> f64 {
    (1.0 - d * inv).clamp(0.0, 1.0)
}

/// Eases from 0 to 1 with no sudden start or stop
#[inline(always)]
fn smooth(t: f64) -> f64 {
    t * t * (3.0 - 2.0 * t)
}

/// One soft pulse, `u` seconds after it began: rise, stay, fade. 0 before it and after it.
#[inline(always)]
fn pulse(u: f64, hold: f64) -> f64 {
    if u <= 0.0 {
        0.0
    } else if u < FireflySystem::RISE {
        smooth(u * (1.0 / FireflySystem::RISE))
    } else if u < FireflySystem::RISE + hold {
        1.0
    } else if u < FireflySystem::RISE + hold + FireflySystem::FADE {
        1.0 - smooth((u - FireflySystem::RISE - hold) * (1.0 / FireflySystem::FADE))
    } else {
        0.0
    }
}

/// Pick the numbers of a fly's next pulse
fn next_pulse(m: &mut Motion, rng: &mut SeededRng) {
    m.period = (m.rhythm * rng.range(0.88, 1.12)).clamp(FireflySystem::MIN_PERIOD, FireflySystem::MAX_PERIOD);
    m.hold = rng.range(0.15, 0.6);
    m.second = if rng.unit() < m.doubles { FireflySystem::RISE + m.hold + FireflySystem::SECOND_AFTER } else { 0.0 };
    m.lit = FireflySystem::RISE + m.hold + FireflySystem::FADE + m.second;
    m.peak = m.brightness * rng.range(0.85, 1.0);
}

/// The square of the distance from (x, y) to the nearest fly's home; endless when there are no flies
fn nearest_home(motion: &[Motion], x: f64, y: f64) -> f64 {
    motion.iter().map(|m| (m.home_x - x).powi(2) + (m.home_y - y).powi(2)).fold(f64::INFINITY, f64::min)
}

/// Pick a fly's next turning and speed, and how long it keeps them
fn next_wander(m: &mut Motion, near: bool, rng: &mut SeededRng) {
    m.turn_goal = rng.range(-FireflySystem::WANDER, FireflySystem::WANDER);
    let (slow, fast) = if near { FireflySystem::NEAR_SPEED } else { FireflySystem::FAR_SPEED };
    m.speed_goal = rng.range(slow, fast);
    m.wander_in = rng.range(1.0, 3.0);
}

#[derive(Clone, Debug)]
pub struct FireflySystem {
    capacity: usize,
    /// What is drawn, and for each the rest of its state at the same place in `motion`
    flies: Vec<Firefly>,
    motion: Vec<Motion>,
    rng: SeededRng,
    /// How many flies should be out
    target: usize,
    /// How many are out and not leaving
    staying: usize,
    /// Seconds between one arrival (or one leaving) and the next, and seconds until the next one
    every: f64,
    change_in: f64,
    next_id: u32,
}

impl FireflySystem {
    /// Flies out at the middle amount on a screen of `REFERENCE_AREA`
    pub const MIDDLE_COUNT: f64 = 14.0;
    /// 1440 x 900 points
    pub const REFERENCE_AREA: f64 = 1440.0 * 900.0;
    /// Slowest and fastest a fly ever moves, px/s
    pub const MIN_SPEED: f64 = 12.0;
    pub const MAX_SPEED: f64 = 30.0;
    /// Shortest and longest time from the start of one pulse to the start of the next, seconds
    pub const MIN_PERIOD: f64 = 2.0;
    pub const MAX_PERIOD: f64 = 6.0;
    /// A pulse takes this long to reach its brightest, and this long to fade out, seconds
    pub const RISE: f64 = 0.15;
    pub const FADE: f64 = 0.5;
    /// A change of target is spread over about this many seconds
    pub const RAMP: f64 = 10.0;

    /// In a double pulse the second one starts this long into the fade of the first, seconds
    const SECOND_AFTER: f64 = 0.22;
    /// Speeds picked for flies at the back and in front, px/s (inside MIN_SPEED...MAX_SPEED)
    const FAR_SPEED: (f64, f64) = (15.0, 24.0);
    const NEAR_SPEED: (f64, f64) = (19.0, 29.0);
    /// Share of flies that are in front
    const NEAR_SHARE: f64 = 0.3;
    /// Most a fly's own wandering turns it, radians per second
    const WANDER: f64 = 0.7;
    /// How hard a fly turns back at the very edge of its area, radians per second
    const STEER: f64 = 1.7;
    /// A fly wanders freely within this many points of its home; further out it turns back toward
    /// home, by up to this many radians per second
    const RANGE: f64 = 120.0;
    const HOMING: f64 = 0.9;
    /// Spots tried for a new fly's home; the one furthest from every other home is taken
    const HOME_TRIES: usize = 6;
    /// How quickly turning and speed follow what was picked, per second
    const TURN_EASE: f64 = 2.5;
    const SPEED_EASE: f64 = 1.0;
    /// The area flies keep to: this far inside the display's sides, above this much of its bottom
    /// (points plus a share of its height), and below this share of its height
    const SIDE_INSET: f64 = 10.0;
    const BOTTOM_INSET: f64 = 10.0;
    const BOTTOM_SHARE: f64 = 0.03;
    const TOP_SHARE: f64 = 0.74;
    /// A fly starts turning back this far inside an edge of that area, points
    const STRIP: f64 = 140.0;
    /// Shortest and longest wait between two arrivals or two leavings, seconds
    const MIN_EVERY: f64 = 0.1;
    const MAX_EVERY: f64 = 2.0;
    /// A longer step than this is cut short (the app was held up), seconds
    const MAX_STEP: f64 = 0.1;

    /// Room for `capacity` flies; 48 is plenty. Nothing is allocated after this.
    pub fn new(capacity: usize, seed: u64) -> Self {
        Self {
            capacity,
            flies: Vec::with_capacity(capacity),
            motion: Vec::with_capacity(capacity),
            rng: SeededRng::new(seed),
            target: 0,
            staying: 0,
            every: Self::MAX_EVERY,
            change_in: 0.0,
            next_id: 0,
        }
    }

    /// How many flies should be out for an amount setting (0 to 1, the middle is 0.5) on a screen
    /// of this size in points: about 14 at the middle on 1440 x 900, more on a larger screen, none
    /// at 0. `set_target` cuts the answer down to the capacity.
    pub fn target_for(amount: f64, width: f64, height: f64) -> usize {
        let screens = (width * height / Self::REFERENCE_AREA).max(0.0);
        (amount.clamp(0.0, 1.0) * 2.0 * Self::MIDDLE_COUNT * screens).round() as usize
    }

    /// A plain rule for "after dark" by the hour of the local clock (0 to 23): from eight in the
    /// evening until five in the morning. The app is free to use a rule of its own.
    pub fn dark_hour(hour: u32) -> bool {
        !(5..20).contains(&(hour % 24))
    }

    pub fn capacity(&self) -> usize {
        self.capacity
    }
    /// Flies out now, counting those that are on their way out
    pub fn count(&self) -> usize {
        self.flies.len()
    }
    /// How many should be out (what `set_target` was given, cut down to the capacity)
    pub fn target(&self) -> usize {
        self.target
    }
    /// The flies to draw. One with `glow` 0 is dark and is not drawn.
    pub fn flies(&self) -> &[Firefly] {
        &self.flies
    }
    /// Room the storage holds. It is what `new` made it and never grows.
    pub fn allocated(&self) -> usize {
        self.flies.capacity().min(self.motion.capacity())
    }

    /// Say how many flies should be out. 0 means they leave. Nothing happens at once: flies arrive
    /// one by one, dark, and leave one by one after finishing the pulse they are in, spread over
    /// about ten seconds. Calling this every frame with the same number costs nothing.
    pub fn set_target(&mut self, n: usize) {
        let n = n.min(self.capacity);
        if n == self.target {
            return;
        }
        self.target = n;
        let apart = n.abs_diff(self.staying).max(1) as f64;
        self.every = (Self::RAMP / apart).clamp(Self::MIN_EVERY, Self::MAX_EVERY);
        self.change_in = self.change_in.min(self.every);
    }

    /// Remove every fly at once and set the target to 0. For when summer ends or the effect is
    /// switched off; for the gentle way out use `set_target(0)` and keep stepping.
    pub fn clear(&mut self) {
        self.flies.clear();
        self.motion.clear();
        self.target = 0;
        self.staying = 0;
        self.change_in = 0.0;
    }

    /// Move and blink every fly by `dt` seconds. `bounds` is the display's rectangle in global
    /// points (y up); flies keep inside it, mostly in its lower two thirds and off its very bottom.
    pub fn step(&mut self, dt: f64, bounds: Rect) {
        if !(dt > 0.0) {
            return;
        }
        let dt = dt.min(Self::MAX_STEP);
        let roam = Roam::of(&bounds);
        let (max_x, max_y) = (bounds.max_x(), bounds.max_y());

        // One arrival or one leaving at a time, until the number out is the number wanted
        if self.staying != self.target {
            self.change_in -= dt;
            if self.change_in <= 0.0 {
                if self.staying < self.target {
                    self.arrive(&roam);
                } else {
                    self.send_one_away();
                }
                self.change_in = self.every * self.rng.range(0.6, 1.4);
            }
        }

        let turn_ease = (Self::TURN_EASE * dt).min(1.0);
        let speed_ease = (Self::SPEED_EASE * dt).min(1.0);
        let mut i = self.flies.len();
        while i > 0 {
            i -= 1;
            let m = &mut self.motion[i];
            let f = &mut self.flies[i];

            // Light
            m.clock += dt;
            if m.leaving && (m.clock < 0.0 || m.clock >= m.lit) {
                // Dark, and asked to go
                self.flies.swap_remove(i);
                self.motion.swap_remove(i);
                continue;
            }
            if m.clock >= m.period {
                let over = m.clock - m.period;
                next_pulse(m, &mut self.rng);
                m.clock = over.min(m.period);
            }
            let mut g = pulse(m.clock, m.hold);
            if m.second > 0.0 {
                g = g.max(pulse(m.clock - m.second, m.hold));
            }
            f.glow = m.peak * g;
            if g == 0.0 && !(f.x >= bounds.min_x && f.x <= max_x && f.y >= bounds.min_y && f.y <= max_y) {
                // The display moved or shrank and left this fly outside it. While it is dark
                // nobody sees it, so it is put back inside, with a new home there.
                (f.x, f.y) = roam.spot(&mut self.rng);
                (m.home_x, m.home_y) = (f.x, f.y);
            }

            // Path: now and then a new turning and speed
            m.wander_in -= dt;
            if m.wander_in <= 0.0 {
                next_wander(m, f.near, &mut self.rng);
                // The same moment keeps its home inside the area, should the display have changed
                m.home_x = m.home_x.max(roam.left).min(roam.right);
                m.home_y = m.home_y.max(roam.bottom).min(roam.top);
            }
            // Outside its range around home, a fly's own wandering gives way to turning back toward
            // home: the further out, the more, and fully when it is heading away
            let mut goal = m.turn_goal;
            let (rx, ry) = (m.home_x - f.x, m.home_y - f.y);
            let out = (rx * rx + ry * ry) * (1.0 / (Self::RANGE * Self::RANGE)) - 1.0;
            if out > 0.0 {
                let across = (m.hx * ry - m.hy * rx) * (1.0 / Self::RANGE);
                let way = if m.hx * rx + m.hy * ry >= 0.0 {
                    across.max(-1.0).min(1.0)
                } else if across >= 0.0 {
                    1.0
                } else {
                    -1.0
                };
                let pull = out.min(1.0);
                goal = goal * (1.0 - pull) + Self::HOMING * pull * way;
            }
            // Near an edge of its area the fly's own wandering gives way to turning back inward.
            // (ax, ay) points away from the edges it is close to; its longer side is how close.
            let ax = closeness(f.x - roam.left, roam.inv_side) - closeness(roam.right - f.x, roam.inv_side);
            let ay = closeness(f.y - roam.bottom, roam.inv_level) - closeness(roam.top - f.y, roam.inv_level);
            let near_edge = ax.abs().max(ay.abs());
            if near_edge > 0.0 {
                let across = m.hx * ay - m.hy * ax;
                let along = m.hx * ax + m.hy * ay;
                // Heading inward already: turn less the better it points inward. Heading outward:
                // turn fully, the shorter way round.
                let way = if along >= 0.0 {
                    (across / near_edge).clamp(-1.0, 1.0)
                } else if across >= 0.0 {
                    1.0
                } else {
                    -1.0
                };
                goal = goal * (1.0 - near_edge) + Self::STEER * near_edge * way;
            }
            m.turn += (goal - m.turn) * turn_ease;
            m.speed += (m.speed_goal - m.speed) * speed_ease;

            // The weave goes round its circle by a small rotation, then is pulled back to unit length
            let b = m.weave_freq * dt;
            let (wc, ws) = (m.wc - m.ws * b, m.ws + m.wc * b);
            let fix = 1.5 - 0.5 * (wc * wc + ws * ws);
            m.wc = wc * fix;
            m.ws = ws * fix;

            // The course turns the same way
            let a = m.turn * dt;
            let (hx, hy) = (m.hx - m.hy * a, m.hy + m.hx * a);
            let fix = 1.5 - 0.5 * (hx * hx + hy * hy);
            m.hx = hx * fix;
            m.hy = hy * fix;

            // The fly heads along its course swung aside by the weave. The swing is a small
            // angle, so its cosine and sine are a few multiplications.
            let t = m.swing * m.ws;
            let (cos, sin) = (1.0 - 0.5 * t * t, t * (1.0 - t * t * (1.0 / 6.0)));
            let far = m.speed * dt;
            let dx = (m.hx * cos - m.hy * sin) * far;
            let dy = (m.hy * cos + m.hx * sin) * far;
            // Move. A step that would leave the area is not taken on that axis. Turning back keeps
            // flies well inside, so this is only a last line of defence.
            let (nx, ny) = (f.x + dx, f.y + dy);
            if !((nx < roam.left && dx < 0.0) || (nx > roam.right && dx > 0.0)) {
                f.x = nx;
            }
            if !((ny < roam.bottom && dy < 0.0) || (ny > roam.top && dy > 0.0)) {
                f.y = ny;
            }
        }
    }

    /// One new fly, dark, at a home spot of its own away from the other flies' homes
    fn arrive(&mut self, roam: &Roam) {
        if self.flies.len() >= self.capacity {
            return;
        }
        let rng = &mut self.rng;
        let (mut x, mut y) = roam.spot(rng);
        let mut room = nearest_home(&self.motion, x, y);
        for _ in 1..Self::HOME_TRIES {
            let (cx, cy) = roam.spot(rng);
            let r = nearest_home(&self.motion, cx, cy);
            if r > room {
                (x, y, room) = (cx, cy, r);
            }
        }
        let near = rng.unit() < Self::NEAR_SHARE;
        let size = if near { rng.range(2.4, 3.2) } else { rng.range(1.3, 2.0) };
        // The only sines and cosines: once for a new fly, never while stepping
        let (hy, hx) = rng.range(0.0, std::f64::consts::TAU).sin_cos();
        let (ws, wc) = rng.range(0.0, std::f64::consts::TAU).sin_cos();
        let weave_freq = rng.range(1.2, 2.0);
        let swing = rng.range(0.3, 0.55);
        let (slow, fast) = if near { Self::NEAR_SPEED } else { Self::FAR_SPEED };
        let mut m = Motion {
            hx,
            hy,
            speed: rng.range(slow, fast),
            speed_goal: 0.0,
            turn: 0.0,
            turn_goal: 0.0,
            wander_in: 0.0,
            home_x: x,
            home_y: y,
            wc,
            ws,
            weave_freq,
            swing,
            clock: 0.0,
            period: 0.0,
            hold: 0.0,
            second: 0.0,
            lit: 0.0,
            peak: 0.0,
            rhythm: rng.range(3.0, 5.6),
            brightness: if near { rng.range(0.85, 1.0) } else { rng.range(0.5, 0.8) },
            // Most flies seldom pulse twice; a few do it about one time in three
            doubles: 0.04 + 0.26 * rng.unit() * rng.unit(),
            leaving: false,
        };
        next_wander(&mut m, near, rng);
        m.turn = m.turn_goal;
        next_pulse(&mut m, rng);
        // It waits a little in the dark before its first pulse
        m.clock = -rng.range(0.2, 2.5);
        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1);
        self.flies.push(Firefly { x, y, size, glow: 0.0, near, id });
        self.motion.push(m);
        self.staying += 1;
    }

    /// Ask one fly, picked at random among those that are staying, to go
    fn send_one_away(&mut self) {
        let n = self.motion.len();
        if n == 0 || self.staying == 0 {
            return;
        }
        let start = self.rng.below(n as u64) as usize;
        for k in 0..n {
            let m = &mut self.motion[(start + k) % n];
            if !m.leaving {
                m.leaving = true;
                self.staying -= 1;
                return;
            }
        }
    }
}
