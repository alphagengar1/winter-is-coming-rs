//! The string that hangs under the menu bar: one kind for every season, all built on one base.
//!
//! [`Garland`] is the base. What a string *does* is written once, in [`hang`], and is the same for
//! every season:
//!
//! - it runs along the top of the display, sags between its pins and stirs in the wind;
//! - every ornament has its own colour from the string's list and its own slow shimmer;
//! - it listens to Claude Code: a waiting permission breathes amber, a question blue, a finished
//!   session turns green and gold, an error red ([`StatusGlow`]), and a card that just popped up
//!   makes the whole string flicker between two colours and swing;
//! - with the string switched off, a short piece of it still appears while Claude has news.
//!
//! What a string *looks like* is the trait's hooks, and each has a default: the Christmas lights.
//! [`ChristmasLights`] overrides nothing but its name and colours, so it is the base as it stands.
//! Every other season overrides the hooks it needs (its ornament, its cord, how much it glows at
//! rest) and inherits the rest. A new season's string is one small `impl Garland` and one line in
//! [`garland_for`].

use crate::art;
use crate::draw::{put, rgba, twinkle, FestiveArt, StatusGlow, WARM_GLOW};
use crate::raster::Canvas;
use crate::xform::Affine;
use winter_core::{lights, AppSettings, LightMode, Season};
use winter_render::{layer, Sprite, SpriteSink};

/// One ornament of a string for this frame, after the base has worked out where it hangs, which
/// colour it shows and how Claude's status changes it. The hooks only draw it.
#[derive(Clone, Copy, Debug)]
pub struct Ornament {
    /// Position along the string, from the left
    pub index: usize,
    /// The same for this ornament on every frame: for a tilt or a size of its own
    pub seed: usize,
    /// Where it hangs from the cord (global points)
    pub at: (f64, f64),
    /// How far the wind pushes it sideways right now (pt)
    pub sway: f64,
    /// Extra swing (radians) while Claude wants attention; 0 otherwise
    pub kick: f64,
    /// Its colour now: its own, or the status colour
    pub color: [f64; 3],
    /// Its brightness now, 0...1
    pub level: f64,
    /// `Some` while a Claude status lights it: how strong the halo is, 0...1
    pub halo: Option<f64>,
    pub time: f64,
}

impl Ornament {
    /// The sprite colour for a white ornament: 15 % white and 85 % the colour, brighter when lit
    pub fn tint(&self) -> [u8; 4] {
        let t = |c: f64| 0.15 + 0.85 * c;
        rgba(t(self.color[0]), t(self.color[1]), t(self.color[2]), (0.55 + 0.45 * self.level).min(1.0))
    }

    /// A number from 0 to 1 that belongs to this ornament and never changes; `salt` picks which one
    pub fn unit(&self, salt: u64) -> f64 {
        let mut z = (self.seed as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15).wrapping_add(salt.wrapping_mul(0xD1B5_4A32_D192_ED03));
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        (z >> 11) as f64 / (1u64 << 53) as f64
    }

    /// The swing of something hanging here: `wind` radians for each point of sway, plus the kick
    pub fn swing(&self, wind: f64) -> f64 {
        self.sway * wind + self.kick
    }
}

/// The cord between two ornaments
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Link {
    pub color: [f64; 4],
    /// Thickness (pt)
    pub width: f64,
}

/// The base of every season's string. See the module notes for what is shared.
pub trait Garland: Sync {
    /// What the menu calls it
    fn name(&self) -> &'static str;

    /// The colours the ornaments repeat, left to right. `mode` matters only to the Christmas
    /// lights, which have two choices.
    fn palette(&self, mode: LightMode) -> &'static [[f64; 3]];

    /// Distance between ornaments, from the user's spacing setting
    fn spacing(&self, user: f64) -> f64 {
        user
    }

    /// How much an ornament glows while Claude has nothing to say: 1 for lamps, 0 for things that
    /// give no light of their own. A status lights every kind of ornament fully.
    fn resting_glow(&self) -> f64 {
        1.0
    }

    /// The colour every halo leans towards
    fn glow_tint(&self) -> [f64; 3] {
        WARM_GLOW
    }

    /// How far below the cord the middle of the ornament is: the halo sits there
    fn reach(&self, _o: &Ornament) -> f64 {
        4.0
    }

    fn link(&self) -> Link {
        Link { color: WIRE, width: 0.8 }
    }

    /// The halo behind one ornament, and a soft haze shared along the string
    fn draw_glow(&self, sink: &mut dyn SpriteSink, art: &FestiveArt, o: &Ornament) {
        let rest = if o.halo.is_some() { 1.0 } else { self.resting_glow() };
        if rest <= 0.0 {
            return;
        }
        let (size, alpha) = match o.halo {
            // An event: a halo up to twice the usual size and nearly opaque at its core
            Some(h) => (40.0 + 14.0 * h, (0.45 + 0.25 * h).min(0.75)),
            None => (50.0, (0.95 * o.level).min(1.0) * rest),
        };
        // Every halo leans towards the string's own light
        let w = if o.halo.is_some() { 0.15 } else { 0.4 };
        let tint = self.glow_tint();
        let gc = [0, 1, 2].map(|k| o.color[k] * (1.0 - w) + tint[k] * w);
        let reach = self.reach(o);
        // Glows blend normally, not additively: the overlay is transparent, and light added
        // with zero alpha is dropped when the window is composited, so additive halos
        // never reached the screen
        let g = Sprite::new(o.at.0 as f32, (o.at.1 - reach) as f32, size as f32, size as f32, 0, 0);
        put(sink, g, art.light_glow, layer::FRONT, rgba(gc[0], gc[1], gc[2], alpha));
        let haze = Sprite::new(o.at.0 as f32, (o.at.1 - (reach + 2.0)) as f32, 70.0, 56.0, 0, 0);
        put(sink, haze, art.light_glow, layer::FRONT, rgba(tint[0], tint[1], tint[2], 0.3 * o.level.min(1.0) * rest));
    }

    /// The cord from the ornament before (`from`) to this one (`to`)
    fn draw_link(&self, sink: &mut dyn SpriteSink, art: &FestiveArt, from: (f64, f64), to: (f64, f64), _o: &Ornament) {
        let l = self.link();
        cord(sink, art, from, to, l.width, l.color);
    }

    /// The ornament itself
    fn draw_ornament(&self, sink: &mut dyn SpriteSink, art: &FestiveArt, o: &Ornament) {
        let node = Affine::node(o.at.0, o.at.1, o.sway * 0.05, 1.0, 1.0);
        put(sink, node.sprite(5.0, 7.5, (0.5, 0.95)), art.bulb, layer::FRONT, o.tint());
    }
}

/// A straight piece of cord
fn cord(sink: &mut dyn SpriteSink, art: &FestiveArt, from: (f64, f64), to: (f64, f64), width: f64, color: [f64; 4]) {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let node = Affine::node((to.0 + from.0) / 2.0, (to.1 + from.1) / 2.0, dy.atan2(dx), 1.0, 1.0);
    put(sink, node.sprite(dx.hypot(dy), width, (0.5, 0.5)), art.solid, layer::FRONT, rgba(color[0], color[1], color[2], color[3]));
}

/// One string from `min_x` to `max_x` hanging from `y`: the part every season shares. Pass 0 pushes
/// the glows, 1 the cord, 2 the ornaments, so glows lie behind cords and cords behind ornaments.
#[allow(clippy::too_many_arguments)]
pub fn hang(
    g: &dyn Garland,
    art: &FestiveArt,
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
    let spacing = g.spacing(s.light_spacing.max(4.0)).max(4.0);
    let n = lights::count(max_x - min_x, spacing);
    let colours = g.palette(s.lights);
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
        // A status recolours the ornament and gives it a bigger, stronger halo
        let (col, level, halo) = match glow.bulb(i, n, base, own, time) {
            Some(b) => (b.color, b.level * s.light_brightness.max(1.0), Some(b.glow)),
            None => (base, own * s.light_brightness, None),
        };
        // A card just popped up: every ornament flickers hard between the event's two colours
        let (col, level, halo) = match alert {
            Some(_) => {
                // Neighbours take the two colours, and they swap a few times a second
                let pal = glow.alert_colors();
                let pick = ((time * 4.0) as usize + i) % 2;
                (pal[pick], 1.0, Some(1.0))
            }
            None => (col, level, halo),
        };
        // It also swings: hard while the card is new, gently while a status waits
        let kick = match (alert, halo) {
            (Some(a), _) => (time * 14.0 + i as f64 * 1.7).sin() * 0.4 * a,
            (None, Some(h)) => (time * 1.6 + i as f64 * 0.9).sin() * 0.1 * h,
            (None, None) => 0.0,
        };
        let o = Ornament { index: i, seed: i + seed_index, at: p, sway, kick, color: col, level, halo, time };
        match pass {
            0 => g.draw_glow(sink, art, &o),
            1 => {
                if let Some(q) = prev {
                    g.draw_link(sink, art, q, p, &o);
                }
            }
            _ => g.draw_ornament(sink, art, &o),
        }
        prev = Some(p);
    }
}

/// The string that goes with a season. Winter has the Christmas lights; with no season the same
/// lights show Claude's status.
pub fn garland_for(season: Season) -> &'static dyn Garland {
    match season {
        Season::None | Season::Winter => &ChristmasLights,
        Season::Autumn => &LeafGarland,
        Season::Spring => &BlossomVine,
        Season::Summer => &PaperLanterns,
        Season::Rain => &Raindrops,
        Season::Confetti => &Bunting,
        Season::Halloween => &JackOLanterns,
        Season::Valentines => &HeartString,
        Season::NewYear => &GoldStars,
    }
}

// MARK: The Christmas lights: the base as it stands

const MULTI: [[f64; 3]; 5] = [[1.0, 0.25, 0.22], [0.25, 0.85, 0.35], [1.0, 0.78, 0.25], [0.3, 0.55, 1.0], [1.0, 0.45, 0.75]];
const WARM: [f64; 3] = [1.0, 0.84, 0.55];
const WIRE: [f64; 4] = [0.10, 0.22, 0.13, 0.9];

// The colours that go with the other seasons. A string repeats its list ornament by ornament, so a
// colour written twice shows twice as often.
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
/// New Year: gold and warm white in turn, and one in seven champagne
const GALA: [[f64; 3]; 7] = [GOLD, WARM_WHITE, GOLD, WARM_WHITE, GOLD, CHAMPAGNE, WARM_WHITE];

const BLOSSOM_PINK: [f64; 3] = [1.0, 0.66, 0.80];
const PETAL_WHITE: [f64; 3] = [1.0, 0.96, 0.95];
const PALE_GREEN: [f64; 3] = [0.70, 0.93, 0.62];
const LILAC: [f64; 3] = [0.82, 0.68, 1.0];
/// Spring: soft pink, white and pale green, and one in seven lilac
const BLOSSOM: [[f64; 3]; 7] = [BLOSSOM_PINK, PETAL_WHITE, PALE_GREEN, BLOSSOM_PINK, PETAL_WHITE, LILAC, PALE_GREEN];

/// The colours a string of bulbs in `mode` repeats, bulb by bulb. Winter's two choices are what
/// they always were: warm white is one colour, and everything else that is not a season's own list
/// (multicoloured, and "off" while a Claude status lights the strand) uses the five colours.
fn bulb_palette(mode: LightMode) -> &'static [[f64; 3]] {
    match mode {
        LightMode::Warm => std::slice::from_ref(&WARM),
        LightMode::Off | LightMode::Multi => &MULTI,
        LightMode::Harvest => &HARVEST,
        LightMode::Hearts => &HEARTS,
        LightMode::Gala => &GALA,
        LightMode::Blossom => &BLOSSOM,
    }
}

/// Winter: bulbs on a green wire. Every hook is the base's own.
pub struct ChristmasLights;

impl Garland for ChristmasLights {
    fn name(&self) -> &'static str {
        "Christmas Lights"
    }
    fn palette(&self, mode: LightMode) -> &'static [[f64; 3]] {
        bulb_palette(mode)
    }
}

// MARK: The other seasons

/// A thread hanging straight down from `top` for `len` points
fn thread(sink: &mut dyn SpriteSink, art: &FestiveArt, top: (f64, f64), len: f64, color: [f64; 4]) {
    if len > 0.2 {
        cord(sink, art, top, (top.0, top.1 - len), 0.9, color);
    }
}

/// Autumn: leaves hung by their stems from a length of twine. They give no light of their own, so
/// they only glow when Claude has news.
pub struct LeafGarland;

const LEAVES: [[f64; 3]; 6] =
    [[0.96, 0.50, 0.12], [0.84, 0.22, 0.10], [0.99, 0.76, 0.20], [0.74, 0.36, 0.12], [0.90, 0.34, 0.10], [0.62, 0.64, 0.22]];

impl Garland for LeafGarland {
    fn name(&self) -> &'static str {
        "Leaf Garland"
    }
    fn palette(&self, _: LightMode) -> &'static [[f64; 3]] {
        &LEAVES
    }
    fn spacing(&self, user: f64) -> f64 {
        user * 0.72
    }
    fn resting_glow(&self) -> f64 {
        0.0
    }
    fn reach(&self, _: &Ornament) -> f64 {
        8.0
    }
    fn link(&self) -> Link {
        Link { color: [0.46, 0.31, 0.17, 0.95], width: 1.0 }
    }
    fn draw_ornament(&self, sink: &mut dyn SpriteSink, art: &FestiveArt, o: &Ornament) {
        // Each leaf has its own size and hangs at its own angle
        let size = 0.85 + 0.35 * o.unit(1);
        let tilt = (o.unit(2) - 0.5) * 0.9;
        let node = Affine::node(o.at.0, o.at.1, tilt + o.swing(0.14), size, size);
        put(sink, node.sprite(art::LEAF.0, art::LEAF.1, (0.5, 0.97)), art.garland.leaf, layer::FRONT, o.tint());
    }
}

/// Halloween: small carved pumpkins on a dark cord, lit from inside
pub struct JackOLanterns;

const LANTERN_FIRE: [[f64; 3]; 5] = [PUMPKIN, PUMPKIN, [0.66, 0.34, 0.98], PUMPKIN, [0.48, 0.90, 0.26]];

impl Garland for JackOLanterns {
    fn name(&self) -> &'static str {
        "Jack-o'-Lanterns"
    }
    fn palette(&self, _: LightMode) -> &'static [[f64; 3]] {
        &LANTERN_FIRE
    }
    fn spacing(&self, user: f64) -> f64 {
        user * 1.45
    }
    fn resting_glow(&self) -> f64 {
        0.7
    }
    fn reach(&self, _: &Ornament) -> f64 {
        10.0
    }
    fn link(&self) -> Link {
        Link { color: [0.34, 0.25, 0.42, 0.95], width: 1.1 }
    }
    fn draw_ornament(&self, sink: &mut dyn SpriteSink, art: &FestiveArt, o: &Ornament) {
        thread(sink, art, o.at, 3.0, self.link().color);
        let node = Affine::node(o.at.0, o.at.1 - 2.5, o.swing(0.06), 1.0, 1.0);
        put(sink, node.sprite(art::PUMPKIN.0, art::PUMPKIN.1, (0.5, 0.97)), art.garland.pumpkin, layer::FRONT, o.tint());
    }
}

/// Spring: a green vine with a small leaf on every stretch and a blossom at every joint
pub struct BlossomVine;

const PETALS: [[f64; 3]; 6] = [BLOSSOM_PINK, PETAL_WHITE, [1.0, 0.52, 0.72], LILAC, PETAL_WHITE, [1.0, 0.78, 0.62]];
const VINE: [f64; 4] = [0.34, 0.58, 0.26, 0.95];

impl Garland for BlossomVine {
    fn name(&self) -> &'static str {
        "Blossom Vine"
    }
    fn palette(&self, _: LightMode) -> &'static [[f64; 3]] {
        &PETALS
    }
    fn resting_glow(&self) -> f64 {
        0.1
    }
    fn reach(&self, _: &Ornament) -> f64 {
        3.0
    }
    fn link(&self) -> Link {
        Link { color: VINE, width: 1.3 }
    }
    fn draw_link(&self, sink: &mut dyn SpriteSink, art: &FestiveArt, from: (f64, f64), to: (f64, f64), o: &Ornament) {
        cord(sink, art, from, to, 1.3, VINE);
        // A leaf halfway along, on one side and then the other
        let side = if o.index % 2 == 0 { 1.0 } else { -1.0 };
        let mid = ((from.0 + to.0) / 2.0, (from.1 + to.1) / 2.0);
        let node = Affine::node(mid.0, mid.1, side * (0.7 + 0.3 * o.unit(3)) + o.swing(0.08), 0.5, 0.5);
        put(sink, node.sprite(art::LEAF.0, art::LEAF.1, (0.5, 0.97)), art.garland.leaf, layer::FRONT, rgba(0.42, 0.70, 0.30, 1.0));
    }
    fn draw_ornament(&self, sink: &mut dyn SpriteSink, art: &FestiveArt, o: &Ornament) {
        let size = 0.9 + 0.25 * o.unit(1);
        let node = Affine::node(o.at.0, o.at.1 - 3.0, o.unit(2) * 1.25 + o.swing(0.1), size, size);
        put(sink, node.sprite(art::BLOSSOM.0, art::BLOSSOM.1, (0.5, 0.5)), art.garland.blossom, layer::FRONT, o.tint());
        // The yellow middle keeps its colour whatever the petals show
        let heart = Sprite::new(o.at.0 as f32, (o.at.1 - 3.0) as f32, (3.2 * size) as f32, (3.2 * size) as f32, 0, 0);
        put(sink, heart, art.garland.dot, layer::FRONT, rgba(1.0, 0.84, 0.30, 1.0));
    }
}

/// Summer: round paper lanterns on a cord, for the evening
pub struct PaperLanterns;

const PAPER: [[f64; 3]; 5] = [[1.0, 0.82, 0.36], [1.0, 0.46, 0.32], [0.28, 0.82, 0.76], [1.0, 0.62, 0.20], [1.0, 0.52, 0.72]];

impl Garland for PaperLanterns {
    fn name(&self) -> &'static str {
        "Paper Lanterns"
    }
    fn palette(&self, _: LightMode) -> &'static [[f64; 3]] {
        &PAPER
    }
    fn spacing(&self, user: f64) -> f64 {
        user * 1.5
    }
    fn resting_glow(&self) -> f64 {
        0.85
    }
    fn reach(&self, _: &Ornament) -> f64 {
        10.0
    }
    fn link(&self) -> Link {
        Link { color: [0.30, 0.26, 0.22, 0.95], width: 1.0 }
    }
    fn draw_ornament(&self, sink: &mut dyn SpriteSink, art: &FestiveArt, o: &Ornament) {
        thread(sink, art, o.at, 2.0, self.link().color);
        let node = Affine::node(o.at.0, o.at.1 - 1.5, o.swing(0.05), 1.0, 1.0);
        put(sink, node.sprite(art::LANTERN.0, art::LANTERN.1, (0.5, 0.98)), art.garland.lantern, layer::FRONT, o.tint());
    }
}

/// Rain: glass drops on threads of different lengths under a silver line, bobbing slowly
pub struct Raindrops;

const WATER: [[f64; 3]; 4] = [[0.55, 0.78, 1.0], [0.86, 0.94, 1.0], [0.36, 0.62, 0.98], [0.52, 0.90, 0.96]];
const SILVER: [f64; 4] = [0.74, 0.80, 0.88, 0.8];

impl Raindrops {
    /// How long this drop's thread is right now
    fn thread_len(o: &Ornament) -> f64 {
        3.0 + 10.0 * o.unit(1) + (o.time * 1.1 + o.seed as f64 * 2.3).sin() * 0.8
    }
}

impl Garland for Raindrops {
    fn name(&self) -> &'static str {
        "Raindrops"
    }
    fn palette(&self, _: LightMode) -> &'static [[f64; 3]] {
        &WATER
    }
    fn spacing(&self, user: f64) -> f64 {
        user * 0.7
    }
    fn resting_glow(&self) -> f64 {
        0.25
    }
    fn glow_tint(&self) -> [f64; 3] {
        [0.76, 0.88, 1.0]
    }
    fn reach(&self, o: &Ornament) -> f64 {
        Self::thread_len(o) + 6.0
    }
    fn link(&self) -> Link {
        Link { color: SILVER, width: 1.0 }
    }
    fn draw_ornament(&self, sink: &mut dyn SpriteSink, art: &FestiveArt, o: &Ornament) {
        let len = Self::thread_len(o);
        thread(sink, art, o.at, len, SILVER);
        let node = Affine::node(o.at.0, o.at.1 - len + 0.5, o.swing(0.04), 1.0, 1.0);
        put(sink, node.sprite(art::DROP.0, art::DROP.1, (0.5, 0.98)), art.garland.drop, layer::FRONT, o.tint());
    }
}

/// Confetti: a row of paper flags on a cord
pub struct Bunting;

const PARTY: [[f64; 3]; 6] = [[1.0, 0.32, 0.32], [1.0, 0.82, 0.22], [0.30, 0.62, 1.0], [0.36, 0.86, 0.46], [1.0, 0.46, 0.76], [0.66, 0.46, 1.0]];

impl Garland for Bunting {
    fn name(&self) -> &'static str {
        "Bunting"
    }
    fn palette(&self, _: LightMode) -> &'static [[f64; 3]] {
        &PARTY
    }
    fn spacing(&self, user: f64) -> f64 {
        (user * 0.6).max(art::FLAG.0 + 1.0)
    }
    fn resting_glow(&self) -> f64 {
        0.0
    }
    fn reach(&self, _: &Ornament) -> f64 {
        7.0
    }
    fn link(&self) -> Link {
        Link { color: [0.92, 0.89, 0.82, 0.9], width: 1.0 }
    }
    fn draw_ornament(&self, sink: &mut dyn SpriteSink, art: &FestiveArt, o: &Ornament) {
        // Paper flutters a little by itself
        let flutter = (o.time * 2.2 + o.seed as f64 * 1.9).sin() * 0.05;
        let node = Affine::node(o.at.0, o.at.1 + 0.6, flutter + o.swing(0.1), 1.0, 1.0);
        put(sink, node.sprite(art::FLAG.0, art::FLAG.1, (0.5, 0.96)), art.garland.flag, layer::FRONT, o.tint());
    }
}

/// Valentine's Day: hearts on a red ribbon, each beating slowly
pub struct HeartString;

impl Garland for HeartString {
    fn name(&self) -> &'static str {
        "String of Hearts"
    }
    fn palette(&self, _: LightMode) -> &'static [[f64; 3]] {
        &HEARTS
    }
    fn spacing(&self, user: f64) -> f64 {
        user * 1.1
    }
    fn resting_glow(&self) -> f64 {
        0.3
    }
    fn reach(&self, _: &Ornament) -> f64 {
        8.0
    }
    fn link(&self) -> Link {
        Link { color: [0.86, 0.22, 0.32, 0.92], width: 1.2 }
    }
    fn draw_ornament(&self, sink: &mut dyn SpriteSink, art: &FestiveArt, o: &Ornament) {
        thread(sink, art, o.at, 2.5, self.link().color);
        let beat = 1.0 + 0.07 * (o.time * 2.4 + o.seed as f64 * 0.8).sin().max(0.0);
        let node = Affine::node(o.at.0, o.at.1 - 2.0, o.swing(0.08), beat, beat);
        put(sink, node.sprite(art::HEART.0, art::HEART.1, (0.5, 1.0)), art.garland.heart, layer::FRONT, o.tint());
    }
}

/// New Year: gold and white stars on a gold thread, turning slowly
pub struct GoldStars;

impl Garland for GoldStars {
    fn name(&self) -> &'static str {
        "Gold Stars"
    }
    fn palette(&self, _: LightMode) -> &'static [[f64; 3]] {
        &GALA
    }
    fn spacing(&self, user: f64) -> f64 {
        user * 1.15
    }
    fn resting_glow(&self) -> f64 {
        0.75
    }
    fn reach(&self, _: &Ornament) -> f64 {
        8.0
    }
    fn link(&self) -> Link {
        Link { color: [0.92, 0.74, 0.26, 0.95], width: 1.0 }
    }
    fn draw_ornament(&self, sink: &mut dyn SpriteSink, art: &FestiveArt, o: &Ornament) {
        thread(sink, art, o.at, 3.0, self.link().color);
        // Neighbours turn opposite ways, and a brighter star is a little larger
        let way = if o.index % 2 == 0 { 1.0 } else { -1.0 };
        let size = 0.8 + 0.3 * o.level.min(1.0);
        let node = Affine::node(o.at.0, o.at.1 - 8.0, way * o.time * 0.35 + o.unit(1) * 6.0 + o.kick, size, size);
        put(sink, node.sprite(art::STAR.0, art::STAR.1, (0.5, 0.5)), art.garland.star, layer::FRONT, o.tint());
    }
}

// MARK: Artwork

/// Atlas slots of the ornaments that are not bulbs. All are white, so the sprite colour tints them.
#[derive(Clone, Copy, Debug)]
pub struct GarlandArt {
    pub leaf: u16,
    pub pumpkin: u16,
    pub blossom: u16,
    /// A small round dot (the middle of a blossom)
    pub dot: u16,
    pub lantern: u16,
    pub drop: u16,
    pub flag: u16,
    pub heart: u16,
    pub star: u16,
}

impl GarlandArt {
    /// Draw every ornament and register it. About 25 KB of atlas space in all.
    pub fn register(sink: &mut dyn SpriteSink) -> Self {
        fn reg(sink: &mut dyn SpriteSink, key: &str, c: Canvas) -> u16 {
            sink.atlas_slot(key, c.pixel_width(), c.pixel_height(), &c.to_rgba8())
        }
        Self {
            leaf: reg(sink, "festive.garland.leaf", art::garland_leaf()),
            pumpkin: reg(sink, "festive.garland.pumpkin", art::garland_pumpkin()),
            blossom: reg(sink, "festive.garland.blossom", art::garland_blossom()),
            dot: reg(sink, "festive.garland.dot", art::garland_dot()),
            lantern: reg(sink, "festive.garland.lantern", art::garland_lantern()),
            drop: reg(sink, "festive.garland.drop", art::garland_drop()),
            flag: reg(sink, "festive.garland.flag", art::garland_flag()),
            heart: reg(sink, "festive.garland.heart", art::garland_heart()),
            star: reg(sink, "festive.garland.star", art::garland_star()),
        }
    }
}
