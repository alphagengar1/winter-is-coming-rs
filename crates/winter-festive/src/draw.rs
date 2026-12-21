//! Turns festive state into sprites for one display. Ported from `CompanionRenderer.swift` and the
//! renderers in `Decorations.swift` (`LightsRenderer`, `FrostRenderer`, `CharacterRenderer`).
//!
//! SpriteKit z order mapped to renderer layers:
//! - frost (z 4) and the penguin (z 7): `layer::FESTIVE_BEHIND`
//! - lights (z 8 to 9) and the companion and flyover sleigh (z 20): `layer::FRONT`, pushed in that order
//!
//! Trail sparkles, glows and the shooting star are powder grains; the renderer draws those.

use crate::art;
use crate::controller::{Festive, BASE_SCALE, FLYOVER_SIZE};
use crate::raster::Canvas;
use crate::xform::Affine;
use winter_core::{lights, AppSettings, CursorCompanion, CursorPreset, LightMode, Rect, SeededRng, SurfaceManager, WandererMode, WindField};
use winter_render::{layer, Sprite, SpriteSink, NO_SLOT};

/// What one display's frame needs to know
pub struct DisplayView<'a> {
    pub display_id: i64,
    /// The display in global coordinates
    pub display: Rect,
    /// Menu bar height on this display (screen frame top minus visible frame top), at least 2
    pub top_inset: f64,
    /// Simulation time (s)
    pub time: f64,
    pub settings: &'a AppSettings,
    pub surfaces: &'a SurfaceManager,
    pub wind: &'a WindField,
    /// Claude Code session status shown on the light strand
    pub status: StatusGlow,
    /// Seconds since a Claude card last popped up (`f64::INFINITY` if none): the strand flickers
    /// in the status colours for [`ALERT_SECS`] after
    pub alert_age: f64,
}

/// Claude Code session status on the light strand under the menu bar. Each event has its own
/// colour and glow. Done, waiting and error show even when the Christmas lights are off: a short
/// strand appears in the middle while there is something to show.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum StatusGlow {
    #[default]
    None,
    /// A session runs. The strand shows nothing for it (kept for later themes)
    Working,
    /// A permission request waits: the bulbs breathe amber, slowly
    Waiting,
    /// A session asks a question and waits for an answer: the bulbs breathe blue, slowly
    Input,
    /// A session finished at `since` (same clock as [`DisplayView::time`]): the bulbs turn green
    /// and gold for a moment, then fade back
    Done { since: f64 },
    /// A finished session's card is still up, unread: the bulbs breathe green and gold, gently,
    /// until it is dismissed or the session goes back to work
    Unread,
    /// A session stopped on an error at `since`: the bulbs turn red for a moment, then fade back
    Error { since: f64 },
}

/// How bright bulb `index` is at `time`
fn twinkle(index: usize, time: f64) -> f64 {
    // Steady: only a slow, gentle drift. The lights flicker only when a Claude card needs you.
    let n = ((lights::brightness(index, time) - 0.775) / 0.225).clamp(0.0, 1.0);
    0.85 + 0.15 * n
}

/// Seconds the strand flickers when a Claude card pops up
pub const ALERT_SECS: f64 = 5.0;
/// Warm incandescent light, mixed into every halo for the Christmas glow
const WARM_GLOW: [f64; 3] = [1.0, 0.72, 0.38];

/// Seconds the strand shows a finished session (or an error) before it fades back
pub const DONE_BLINK: f64 = 6.0;
/// Width of the strand shown for status while the lights are off (pt)
pub const STATUS_STRAND: f64 = 320.0;
const AMBER: [f64; 3] = [1.0, 0.62, 0.1];
const SKY: [f64; 3] = [0.25, 0.6, 1.0];
const RED: [f64; 3] = [1.0, 0.16, 0.12];
/// Happy colours for a finished session: green and gold
const HAPPY: [[f64; 3]; 2] = [[0.3, 0.9, 0.42], [1.0, 0.8, 0.3]];

/// One bulb as the status shows it
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StatusBulb {
    pub color: [f64; 3],
    /// Bulb brightness, 0...1
    pub level: f64,
    /// How strong the halo around the bulb is, 0...1
    pub glow: f64,
}

impl StatusGlow {
    /// The two colours the strand flickers between when a card pops up
    pub fn alert_colors(self) -> [[f64; 3]; 2] {
        match self {
            StatusGlow::Waiting => [AMBER, WARM_GLOW],
            StatusGlow::Input => [SKY, [0.85, 0.93, 1.0]],
            StatusGlow::Error { .. } => [RED, WARM_GLOW],
            _ => HAPPY,
        }
    }

    /// Whether the status has something to show at `time` when the Christmas lights are off
    pub fn shows(self, time: f64) -> bool {
        match self {
            StatusGlow::None | StatusGlow::Working => false,
            StatusGlow::Waiting | StatusGlow::Input | StatusGlow::Unread => true,
            StatusGlow::Done { since } | StatusGlow::Error { since } => (0.0..DONE_BLINK).contains(&(time - since)),
        }
    }

    /// Bulb `index` of `count` at `time`. `base` is the bulb's own colour and `level` its own
    /// twinkle, used where the status only tints the strand. `None`: the bulb is not affected.
    pub fn bulb(self, index: usize, _count: usize, _base: [f64; 3], level: f64, time: f64) -> Option<StatusBulb> {
        // A slow, gentle breath (about 4 s a cycle); each bulb keeps a little of its own twinkle
        let breath = 0.5 + 0.5 * (time * 1.6).sin();
        match self {
            StatusGlow::None | StatusGlow::Working => None,
            StatusGlow::Waiting => Some(StatusBulb { color: AMBER, level: 0.75 + 0.25 * breath, glow: 0.6 + 0.4 * breath }),
            StatusGlow::Input => Some(StatusBulb { color: SKY, level: 0.75 + 0.25 * breath, glow: 0.6 + 0.4 * breath }),
            // Green and yellow, held still, until the card is read
            StatusGlow::Unread => Some(StatusBulb { color: HAPPY[index % HAPPY.len()], level: 0.95, glow: 0.6 }),
            StatusGlow::Done { since } => {
                let t = time - since;
                if !(0.0..DONE_BLINK).contains(&t) {
                    return None;
                }
                // Happy green and gold, then a soft fade back
                let fade = fade_out(t);
                // Green and yellow, bulb by bulb, held still (the swapping is only for the pop-up)
                let color = HAPPY[index % HAPPY.len()];
                let _ = level;
                Some(StatusBulb { color, level: fade, glow: fade })
            }
            StatusGlow::Error { since } => {
                let t = time - since;
                if !(0.0..DONE_BLINK).contains(&t) {
                    return None;
                }
                let fade = fade_out(t);
                Some(StatusBulb { color: RED, level: 0.9 * fade, glow: 0.9 * fade })
            }
        }
    }
}

/// 1 for the first part of the status time, falling to 0 over its last 2 s
fn fade_out(t: f64) -> f64 {
    ((DONE_BLINK - t) / 2.0).clamp(0.0, 1.0)
}

/// Atlas slots of the festive artwork. Make once with [`FestiveArt::register`] and share across
/// displays; the pixel buffers are dropped as soon as the atlas has them.
#[derive(Clone, Copy, Debug)]
pub struct FestiveArt {
    pub penguin: u16,
    pub reindeer: u16,
    pub lead_reindeer: u16,
    pub leg: u16,
    pub sleigh: u16,
    pub hat: u16,
    pub bulb: u16,
    pub light_glow: u16,
    pub solid: u16,
    pub frost: [u16; 3],
}

const MULTI: [[f64; 3]; 5] = [[1.0, 0.25, 0.22], [0.25, 0.85, 0.35], [1.0, 0.78, 0.25], [0.3, 0.55, 1.0], [1.0, 0.45, 0.75]];
const WARM: [f64; 3] = [1.0, 0.84, 0.55];

// The colours that go with the other seasons. A string repeats its list bulb by bulb, so a colour
// written twice shows twice as often.
const PUMPKIN: [f64; 3] = [1.0, 0.44, 0.08];
const PURPLE: [f64; 3] = [0.58, 0.26, 0.92];
const MOSS: [f64; 3] = [0.50, 0.68, 0.22];
const HARVEST_AMBER: [f64; 3] = [1.0, 0.72, 0.16];
/// Autumn and Halloween: pumpkin orange and deep purple, with a moss green and an amber between
const HARVEST: [[f64; 3]; 6] = [PUMPKIN, PURPLE, HARVEST_AMBER, PUMPKIN, PURPLE, MOSS];

const HEART_PINK: [f64; 3] = [1.0, 0.48, 0.70];
const HEART_RED: [f64; 3] = [1.0, 0.14, 0.20];
const SOFT_WHITE: [f64; 3] = [1.0, 0.90, 0.88];
/// Valentine's Day: pink, red and a soft white
const HEARTS: [[f64; 3]; 3] = [HEART_PINK, HEART_RED, SOFT_WHITE];

const GOLD: [f64; 3] = [1.0, 0.74, 0.20];
const WARM_WHITE: [f64; 3] = [1.0, 0.93, 0.80];
const CHAMPAGNE: [f64; 3] = [0.97, 0.83, 0.60];
/// New Year: gold and warm white in turn, and one bulb in seven champagne
const GALA: [[f64; 3]; 7] = [GOLD, WARM_WHITE, GOLD, WARM_WHITE, GOLD, CHAMPAGNE, WARM_WHITE];

const BLOSSOM_PINK: [f64; 3] = [1.0, 0.66, 0.80];
const PETAL_WHITE: [f64; 3] = [1.0, 0.96, 0.95];
const PALE_GREEN: [f64; 3] = [0.70, 0.93, 0.62];
const LILAC: [f64; 3] = [0.82, 0.68, 1.0];
/// Spring: soft pink, white and pale green, and one bulb in seven lilac
const BLOSSOM: [[f64; 3]; 7] = [BLOSSOM_PINK, PETAL_WHITE, PALE_GREEN, BLOSSOM_PINK, PETAL_WHITE, LILAC, PALE_GREEN];

/// The colours a string in `mode` repeats, bulb by bulb. Winter's two choices are what they
/// always were: warm white is one colour, and everything else that is not a season's own list
/// (multicoloured, and "off" while a Claude status lights the strand) uses the five colours.
fn palette(mode: LightMode) -> &'static [[f64; 3]] {
    match mode {
        LightMode::Warm => std::slice::from_ref(&WARM),
        LightMode::Off | LightMode::Multi => &MULTI,
        LightMode::Harvest => &HARVEST,
        LightMode::Hearts => &HEARTS,
        LightMode::Gala => &GALA,
        LightMode::Blossom => &BLOSSOM,
    }
}
const WIRE: [f64; 4] = [0.10, 0.22, 0.13, 0.9];
const REIN: [f64; 3] = [0.36, 0.22, 0.12];
/// Reins run from Santa's mitten along both harnesses
const REIN_PTS: [(f64, f64); 3] = [(-16.5, -2.6), (23.2, 1.2), (47.2, 1.2)];
/// Leg hinge x positions on a deer: two at the back, two at the front
const LEG_X: [f64; 4] = [-5.6, -3.4, 4.2, 6.2];
/// Side of the frost pattern at full growth (pt)
const FROST_SIZE: f64 = 100.0;

fn rgba(r: f64, g: f64, b: f64, a: f64) -> [u8; 4] {
    let q = |v: f64| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
    [q(r), q(g), q(b), q(a)]
}

fn put(sink: &mut dyn SpriteSink, mut s: Sprite, tex: u16, layer: u8, color: [u8; 4]) {
    if tex == NO_SLOT {
        return;
    }
    s.tex = tex;
    s.layer = layer;
    s.rgba = color;
    sink.push(s);
}

impl FestiveArt {
    /// Draw every texture and register it. About 120 KB of atlas space in all.
    pub fn register(sink: &mut dyn SpriteSink) -> Self {
        fn reg(sink: &mut dyn SpriteSink, key: &str, c: Canvas) -> u16 {
            sink.atlas_slot(key, c.pixel_width(), c.pixel_height(), &c.to_rgba8())
        }
        let mut rng = SeededRng::new(0xF057);
        let frost = [
            reg(sink, "festive.frost0", art::frost(&mut rng)),
            reg(sink, "festive.frost1", art::frost(&mut rng)),
            reg(sink, "festive.frost2", art::frost(&mut rng)),
        ];
        Self {
            penguin: reg(sink, "festive.penguin", art::penguin()),
            reindeer: reg(sink, "festive.reindeer", art::reindeer(false)),
            lead_reindeer: reg(sink, "festive.reindeer.lead", art::reindeer(true)),
            leg: reg(sink, "festive.leg", art::leg()),
            sleigh: reg(sink, "festive.sleigh", art::sleigh()),
            hat: reg(sink, "festive.hat", art::hat()),
            bulb: reg(sink, "festive.bulb", art::bulb()),
            light_glow: reg(sink, "festive.lightglow", art::light_glow()),
            solid: reg(sink, "festive.solid", art::solid()),
            frost,
        }
    }

    /// Push this frame's festive sprites for one display. Allocates nothing.
    pub fn draw(&self, sink: &mut dyn SpriteSink, festive: &Festive, v: &DisplayView<'_>) {
        self.draw_lights(sink, v);
        self.draw_scene(sink, festive, v);
    }

    /// Everything [`draw`](Self::draw) pushes except the lights, for an app that draws the lights
    /// into a sharper layer of their own with [`draw_lights`](Self::draw_lights).
    pub fn draw_scene(&self, sink: &mut dyn SpriteSink, festive: &Festive, v: &DisplayView<'_>) {
        self.draw_frost(sink, v);
        self.draw_penguin(sink, festive, v);
        let s = v.settings;
        let alpha = festive.companion_alpha();
        if alpha > 0.01 {
            self.draw_companion(sink, festive.companion(), s.companion, s.companion_size, alpha, s.animation, v.display);
        }
        if festive.flyover_active() {
            self.draw_companion(sink, festive.flyer(), CursorPreset::Sleigh, FLYOVER_SIZE, 1.0, 1.0, v.display);
        }
    }

    // MARK: Companion

    /// The sleigh and reindeer, or the hat. `animation` scales how lively it moves: 0 glides without
    /// galloping or tilting, 1 is normal.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_companion(
        &self,
        sink: &mut dyn SpriteSink,
        c: &CursorCompanion,
        preset: CursorPreset,
        size: f64,
        alpha: f64,
        animation: f64,
        display: Rect,
    ) {
        if preset == CursorPreset::None {
            return;
        }
        // Skip displays it is nowhere near
        let m = 120.0 * size;
        if c.x < display.min_x - m || c.x > display.max_x() + m || c.y < display.min_y - m || c.y > display.max_y() + m {
            return;
        }
        let a = (alpha * 255.0 + 0.5).clamp(0.0, 255.0) as u8;
        let white = [255, 255, 255, a];
        let s = BASE_SCALE * size;
        let (x, y) = (c.x, c.y + c.hover * animation);
        let front = layer::FRONT;

        if preset == CursorPreset::Hat {
            // The hat swings back as the cursor moves, like something loosely perched
            let rot = ((-c.vx / 650.0).clamp(-0.55, 0.55) + 0.04 * c.gallop.sin()) * animation;
            let root = Affine::node(x, y, rot, s * 1.25, s * 1.25);
            put(sink, root.sprite(24.0, 22.0, (0.45, 0.15)), self.hat, front, white);
            return;
        }

        // Mirror through zero as it turns, so a change of direction reads as the team wheeling round
        let f = c.facing;
        let fx = if f.abs() < 0.12 { if f < 0.0 { -0.12 } else { 0.12 } } else { f };
        let root = Affine::node(x, y, c.tilt * animation * if f < 0.0 { -1.0 } else { 1.0 }, fx * s, s);
        let stride = c.stride * animation;
        let deer = |i: usize| {
            let p = c.gallop + i as f64 * 1.1;
            let node = Affine::node([20.0, 44.0][i], -2.0 + stride * 1.8 * (2.0 * p).sin(), 0.07 * stride * p.sin(), 1.0, 1.0);
            (root.then(&node), p)
        };
        // Legs first (SpriteKit z -0.1), so the bodies and the sleigh cover their hinges
        for i in 0..2 {
            let (d, p) = deer(i);
            // Front and back pairs swing against each other, the second leg of each pair a beat behind
            let swing = [p + 2.6, p + 2.0, p, p - 0.6];
            for (k, lx) in LEG_X.iter().enumerate() {
                let leg = d.then(&Affine::node(*lx, -4.0, 0.85 * stride * swing[k].sin(), 1.0, 1.0));
                put(sink, leg.sprite(3.0, 9.0, (0.5, 0.95)), self.leg, front, white);
            }
        }
        let sl = Affine::node(-24.0, 0.9 * stride * (c.gallop * 2.0 + 0.8).sin(), 0.03 * stride * (c.gallop + 0.5).sin(), 1.0, 1.0);
        put(sink, root.then(&sl).sprite(46.0, 34.0, (0.5, 0.5)), self.sleigh, front, white);
        for i in 0..2 {
            let (d, _) = deer(i);
            let tex = if i == 1 { self.lead_reindeer } else { self.reindeer };
            put(sink, d.sprite(32.0, 26.0, (0.5, 0.5)), tex, front, white);
        }
        let rein = rgba(REIN[0], REIN[1], REIN[2], alpha);
        for k in 0..2 {
            let (pa, pb) = (REIN_PTS[k], REIN_PTS[k + 1]);
            let len = (pb.0 - pa.0).hypot(pb.1 - pa.1);
            let node = Affine::node((pa.0 + pb.0) / 2.0, (pa.1 + pb.1) / 2.0, (pb.1 - pa.1).atan2(pb.0 - pa.0), 1.0, 1.0);
            put(sink, root.then(&node).sprite(len, 0.7, (0.5, 0.5)), self.solid, front, rein);
        }
    }

    // MARK: Lights

    /// A string of lights along the top of the display, just under the menu bar. (The Swift app also
    /// hung one on the frontmost window; an overlay can only learn where a window is after it moved,
    /// so that string trailed visibly behind a dragged window and was dropped.)
    pub fn draw_lights(&self, sink: &mut dyn SpriteSink, v: &DisplayView<'_>) {
        let s = v.settings;
        let glow = v.status;
        let alert = (v.alert_age < ALERT_SECS).then(|| 1.0 - v.alert_age / ALERT_SECS);
        if s.lights == LightMode::Off && !glow.shows(v.time) && alert.is_none() {
            return;
        }
        let d = v.display;
        let top = v.top_inset.max(2.0);
        let wind = v.wind.sample(d.min_x + d.width / 2.0, d.max_y() - 40.0).0;
        let (min_x, max_x) = if s.lights == LightMode::Off {
            let mid = d.min_x + d.width / 2.0;
            let half = (STATUS_STRAND / 2.0).min(d.width / 2.0 - 10.0);
            (mid - half, mid + half)
        } else {
            (d.min_x + 10.0, d.max_x() - 10.0)
        };
        for pass in 0..3 {
            self.light_string(sink, s, v.time, wind, pass, min_x, max_x, d.max_y() - top, 0, glow, alert, |_| true);
        }
    }

    /// One string from `min_x` to `max_x` hanging from `y`. Pass 0 pushes the glows, 1 the wires, 2
    /// the bulbs, which keeps the SpriteKit z order (glow 8, wire 8.5, bulb 9).
    #[allow(clippy::too_many_arguments)]
    fn light_string(
        &self,
        sink: &mut dyn SpriteSink,
        s: &AppSettings,
        time: f64,
        wind: f64,
        pass: u8,
        min_x: f64,
        max_x: f64,
        y: f64,
        seed_index: usize,
        glow: StatusGlow,
        alert: Option<f64>,
        visible: impl Fn(f64) -> bool,
    ) {
        let spacing = s.light_spacing.max(4.0);
        let n = lights::count(max_x - min_x, spacing);
        let colours = palette(s.lights);
        let mut prev: Option<(f64, f64)> = None;
        for i in 0..=n {
            let offset = i as f64 * spacing;
            let x = min_x + offset;
            if x > max_x || !visible(x) {
                prev = None;
                continue;
            }
            // The string stirs a little in the wind
            let sway = (time * 1.3 + i as f64 * 0.7).sin() * (0.4 + wind.abs() / 60.0).min(1.6);
            let p = (x + sway, y - 1.0 - lights::sag(offset));
            let base = colours[(i + seed_index) % colours.len()];
            let own = twinkle(i + seed_index * 31, time);
            // A status recolours the bulb and gives it a bigger, stronger halo
            let (col, level, halo) = match glow.bulb(i, n, base, own, time) {
                Some(b) => (b.color, b.level * s.light_brightness.max(1.0), Some(b.glow)),
                None => (base, own * s.light_brightness, None),
            };
            // A card just popped up: every bulb flickers hard between the event's two colours
            let (col, level, halo) = match alert {
                Some(_) => {
                    // Neighbouring bulbs take the two colours, and they swap a few times a second
                    let pal = glow.alert_colors();
                    let pick = ((time * 4.0) as usize + i) % 2;
                    (pal[pick], 1.0, Some(1.0))
                }
                None => (col, level, halo),
            };
            match pass {
                0 => {
                    let (size, alpha) = match halo {
                        // An event: a halo up to twice the usual size and nearly opaque at its core
                        Some(h) => (40.0 + 14.0 * h, (0.45 + 0.25 * h).min(0.75)),
                        None => (50.0, (0.95 * level).min(1.0)),
                    };
                    // Every halo leans warm, like old incandescent Christmas bulbs
                    let w = if halo.is_some() { 0.15 } else { 0.4 };
                    let gc = [0, 1, 2].map(|k| col[k] * (1.0 - w) + WARM_GLOW[k] * w);
                    // Glows blend normally, not additively: the overlay is transparent, and light added
                    // with zero alpha is dropped when the window is composited, so additive halos
                    // never reached the screen
                    let g = Sprite::new(p.0 as f32, (p.1 - 4.0) as f32, size as f32, size as f32, 0, 0);
                    put(sink, g, self.light_glow, layer::FRONT, rgba(gc[0], gc[1], gc[2], alpha));
                    // A soft warm haze shared along the strand
                    let haze = Sprite::new(p.0 as f32, (p.1 - 6.0) as f32, 70.0, 56.0, 0, 0);
                    put(sink, haze, self.light_glow, layer::FRONT, rgba(WARM_GLOW[0], WARM_GLOW[1], WARM_GLOW[2], 0.3 * level.min(1.0)));
                }
                1 => {
                    if let Some(q) = prev {
                        let (dx, dy) = (p.0 - q.0, p.1 - q.1);
                        let node = Affine::node((p.0 + q.0) / 2.0, (p.1 + q.1) / 2.0, dy.atan2(dx), 1.0, 1.0);
                        put(sink, node.sprite(dx.hypot(dy), 0.8, (0.5, 0.5)), self.solid, layer::FRONT, rgba(WIRE[0], WIRE[1], WIRE[2], WIRE[3]));
                    }
                }
                _ => {
                    // colorBlendFactor 0.85 on a white bulb: 15 % white, 85 % the bulb colour
                    let t = |c: f64| 0.15 + 0.85 * c;
                    let node = Affine::node(p.0, p.1, sway * 0.05, 1.0, 1.0);
                    let color = rgba(t(col[0]), t(col[1]), t(col[2]), (0.55 + 0.45 * level).min(1.0));
                    put(sink, node.sprite(5.0, 7.5, (0.5, 0.95)), self.bulb, layer::FRONT, color);
                }
            }
            prev = Some(p);
        }
    }

    // MARK: Frost

    /// Branching frost that creeps in from the bottom corners of windows that have been sitting still.
    /// How far it has spread comes from `Surface::frost()`. Fainter on the window in use.
    pub fn draw_frost(&self, sink: &mut dyn SpriteSink, v: &DisplayView<'_>) {
        let intensity = v.settings.frost;
        if intensity <= 0.0 {
            return;
        }
        let surfaces = v.surfaces;
        for i in 0..surfaces.window_count() {
            let w = surfaces.window(i);
            let frost = w.frost();
            if frost <= 0.01 {
                continue;
            }
            let r = w.rect();
            // Grows outward from the corner as the frost level rises; Heavy reaches further than Light
            let side = FROST_SIZE * (0.3 + 0.7 * frost) * (0.6 + 0.4 * intensity);
            let alpha = ((0.35 + 0.65 * frost) * if i == 0 { 0.6 } else { 0.95 }).min(0.95);
            if alpha < 0.02 {
                continue;
            }
            // Start a little inside the corner so the pattern does not poke out past its rounding
            let inset = (w.field.corner_radius * 0.3).max(1.0);
            let id = w.id;
            let tex = [self.frost[(id.unsigned_abs() % 3) as usize], self.frost[((id + 1).unsigned_abs() % 3) as usize]];
            let y = r.min_y + inset;
            for (k, (x, flip)) in [(r.min_x + inset, 1.0), (r.max_x() - inset, -1.0)].into_iter().enumerate() {
                // Not where a window in front covers the corner, and not off this display
                if !v.display.contains(x, y) || (0..i).any(|j| surfaces.window(j).rect().contains(x, y)) {
                    continue;
                }
                let spr = Affine::node(x, y, 0.0, flip, 1.0).sprite(side, side, (0.0, 0.0));
                put(sink, spr, tex[k], layer::FESTIVE_BEHIND, rgba(1.0, 1.0, 1.0, alpha));
            }
        }
    }

    // MARK: Penguin

    /// The penguin on the snow at the bottom of this display: a waddle while walking, flat on its belly
    /// while sliding. Hidden wherever a window covers the snow beneath it.
    pub fn draw_penguin(&self, sink: &mut dyn SpriteSink, festive: &Festive, v: &DisplayView<'_>) {
        let Some(w) = festive.walker(v.display_id) else { return };
        let Some(g) = v.surfaces.surface(SurfaceManager::ground_id(v.display_id)) else { return };
        let Some(c) = g.field.col(w.x) else { return };
        if !g.field.visible()[c] {
            return;
        }
        let a = v.settings.animation;
        let mut y = g.field.surface(c) - 1.0;
        let rot = match w.mode {
            WandererMode::Walk => {
                y += w.phase.sin().abs() * 1.2 * a;
                w.phase.sin() * 0.16 * a
            }
            WandererMode::Slide => {
                y += 4.0;
                -w.dir * std::f64::consts::FRAC_PI_2 * 0.92
            }
            WandererMode::Pause => 0.0,
        };
        let spr = Affine::node(w.x, y, rot, w.dir, 1.0).sprite(18.0, 22.0, (0.5, 0.04));
        put(sink, spr, self.penguin, layer::FESTIVE_BEHIND, [255; 4]);
    }
}
