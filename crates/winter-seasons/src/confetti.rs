//! Confetti: small bright paper pieces that drift down all the time, for New Year and birthdays.
//!
//! Source: the motion numbers, the piece proportions and the colours are ported from
//! canvas-confetti (https://github.com/catdad/canvas-confetti, src/confetti.js), ISC License,
//! Copyright (c) 2020, Kiril Vatev. Its numbers are per frame at 60 frames a second; here they are
//! per second. What was taken:
//! - the wobble: each piece circles a point 10 pixels away at 0.05 to 0.11 radians a frame
//!   (3 to 6.6 a second), which becomes the weave from side to side (`sway_freq`, `sway`);
//! - the tilt: 0.1 radians a frame (6 a second), which makes a piece flash between face-on and
//!   edge-on; here that is `flip` (6 divided by the middle weave speed, 4.8, is 1.25);
//! - the turning of its round pieces: a tenth of a half turn for each radian of wobble, so 0.9 to
//!   2.1 radians a second (`spin`);
//! - its shapes: a small four-sided piece, a square, and a round dot drawn at 0.6 of the piece's
//!   size; its seven colours (#26ccff #a25afd #ff5e7e #88ff5a #fcff42 #ffa62d #ff36ff).
//! Not taken: its launch speeds and its gravity (3 pixels a frame, 180 a second), which are for a
//! burst from a cannon. Here the pieces just fall, slower, like paper. The curled streamer is not in
//! canvas-confetti; it is drawn here.
//!
//! Four pieces, each drawn here in code, pale grey so the look's colours tint them: a rectangle,
//! a square, a round dot, and a rarer thin curled streamer. They settle as a thin litter.
//! Atlas cost: eight pictures, 4 at 16 x 16 for the air and 4 at 16 x 16 for the heap, 2,048 pixels.

use std::sync::OnceLock;

use crate::art::{colours, nth, register, Picture};
use crate::SeasonSpec;
use winter_core::{FallSpec, Landing, LightMode, PieceSpec, Season, WeatherParams};
use winter_festive::raster::{Canvas, Ellipse, Path, Rgba, RoundRect};
use winter_render::looks::{PieceLook, PileLook, SeasonLook};
use winter_render::SpriteSink;

// MARK: Numbers

/// The weave speed range from canvas-confetti's wobble (0.05 to 0.11 radians a frame, times 60)
const WOBBLE: [f64; 2] = [3.0, 6.6];

/// The four pieces. A piece's place in this list is its kind, and `look` gives the pictures in the
/// same order.
pub(crate) const PIECES: [PieceSpec; 4] = [
    // The rectangle: the classic piece, the most common
    PieceSpec {
        // Share of the mix: a little over two fifths
        weight: 0.42,
        // Half its length on screen, far to near: 12 to 17 pixels long (the paper fills most of it)
        radius: [6.0, 8.5],
        // Far pieces are a little see-through, so near ones stand out from them
        alpha: [0.82, 0.98],
        // Sinking speed, far to near: quicker than a leaf (about 53), far slower than rain
        terminal: [72.0, 110.0],
        // Quick to follow the air, so the fast wobble is not smoothed away
        response: 4.5,
        // Speed of the wobble. canvas-confetti circles a point 10 pixels away; at these speeds,
        // after the air's smoothing, a piece swings about 10 pixels each side of its path.
        sway: [40.0, 90.0],
        // How fast it wobbles: canvas-confetti's 3 to 6.6 radians a second, one wobble each second or two
        sway_freq: WOBBLE,
        // Paper hardly glides: the fall barely slows at the side of each wobble
        lift: 0.15,
        // Steady turning, from canvas-confetti's turning of its round pieces
        spin: [0.9, 2.1],
        // A little tipping back and forth in time with the wobble
        rock: 0.3,
        variants: 1,
        tints: 7,
    },
    // The square: a little smaller
    PieceSpec {
        weight: 0.26,
        // 10 to 14 pixels across
        radius: [5.0, 7.0],
        alpha: [0.82, 0.98],
        terminal: [72.0, 108.0],
        response: 4.5,
        sway: [40.0, 90.0],
        sway_freq: WOBBLE,
        lift: 0.15,
        spin: [0.9, 2.1],
        rock: 0.3,
        variants: 1,
        tints: 7,
    },
    // The round dot, like paper from a hole punch
    PieceSpec {
        weight: 0.22,
        // 9 to 13 pixels across
        radius: [4.5, 6.5],
        alpha: [0.82, 0.98],
        // A dot is a little heavier for its size, so a little quicker
        terminal: [76.0, 115.0],
        response: 4.5,
        sway: [36.0, 80.0],
        sway_freq: WOBBLE,
        lift: 0.1,
        spin: [0.9, 2.1],
        rock: 0.3,
        variants: 1,
        tints: 7,
    },
    // The curled streamer: rarer and longer, and it catches the air, so it falls slower and
    // swings wider
    PieceSpec {
        weight: 0.10,
        // 14 to 18 pixels long
        radius: [7.0, 9.0],
        alpha: [0.85, 0.98],
        terminal: [55.0, 85.0],
        response: 3.5,
        // Wider swings, about 15 pixels each side
        sway: [50.0, 100.0],
        // A little slower than the small pieces: the bottom of canvas-confetti's range
        sway_freq: [2.6, 4.4],
        lift: 0.3,
        spin: [0.6, 1.6],
        rock: 0.5,
        variants: 1,
        tints: 7,
    },
];

static FALL: FallSpec = FallSpec {
    pieces: &PIECES,
    // A piece that reaches a surface joins the litter there
    landing: Landing::Pile,
    // How much litter one landing piece adds. The litter is thin (`pile_height` below), so it fills
    // in a few minutes on a window.
    area: 3.0,
    // Two in five far pieces pass in front of windows instead of landing on them, so the air below
    // a window's top is not empty
    front: 0.4,
};

pub static SPEC: SeasonSpec = SeasonSpec {
    season: Season::Confetti,
    fall: Some(&FALL),
    // In order: about 190 pieces in the air over a bare 1440 x 900 screen (half of gentle snow);
    // the fall speeds above as written; a light breeze of 12 px/s; swirls of 16 px/s that push
    // neighbouring pieces different ways; gentle gusts of up to 24 px/s; and how much each landing
    // adds to the litter.
    weather: Some(WeatherParams::new(220.0, 1.0, 12.0, 16.0, 24.0, 1.0)),
    // A thin litter: about 5 points on a window, 10 on the ground, 5 on the Dock
    pile_height: 0.3,
    lights: LightMode::Gala,
    fireflies: false,
};

// MARK: The look

/// canvas-confetti's seven colours, over a dark desktop: sky blue, violet, pink-red, lime, lemon,
/// orange and magenta
const PARTY_DARK: [[u8; 3]; 8] =
    colours([[38, 204, 255], [162, 90, 253], [255, 94, 126], [136, 255, 90], [252, 255, 66], [255, 166, 45], [255, 54, 255]]);
/// The same over a light desktop: a little deeper, so the lime and lemon do not vanish on white
const PARTY_LIGHT: [[u8; 3]; 8] =
    colours([[14, 160, 222], [132, 58, 228], [228, 58, 96], [80, 200, 40], [216, 196, 20], [236, 132, 14], [218, 28, 214]]);
/// How many colours each piece picks from
const TINTS: u8 = 7;

/// One piece in the air. `flip` is how fast it turns over compared with its wobble.
fn falling(first: u16, flip: f32) -> PieceLook {
    PieceLook {
        first,
        variants: 1,
        scale: 1.0,
        aspect: 1.0,
        flip,
        align: false,
        stretch: 0.0,
        additive: false,
        tints: TINTS,
        dark: PARTY_DARK,
        light: PARTY_LIGHT,
    }
}

/// The pictures and how they are drawn. The pictures are drawn once and kept; asking again only
/// looks eight names up in the atlas.
pub fn look(sink: &mut dyn SpriteSink) -> Option<SeasonLook> {
    let art = ART.get_or_init(Art::draw);
    let air = register(sink, &art.air);
    let heap = register(sink, &art.heap);
    // canvas-confetti's tilt of 6 radians a second over a middle wobble of 4.8: 1.25. The streamer's
    // wobble is slower, so it gets more to turn over at about the same pace.
    let rect = falling(nth(air, 0), 1.25);
    let square = falling(nth(air, 1), 1.25);
    // A dot turned on edge is a thin oval, as canvas-confetti draws it
    let dot = falling(nth(air, 2), 1.25);
    let streamer = falling(nth(air, 3), 1.6);
    // Bits knocked off the litter: rectangles, squares or dots, tumbling. Loose bits are small
    // numbers in the engine (0.5 to 2.5), so `scale` makes them piece sized.
    let shed = PieceLook { first: air, variants: 3, scale: 3.0, ..rect };
    Some(SeasonLook {
        pieces: [rect, square, dot, streamer],
        shed,
        // Nothing splashes
        splash: shed,
        pile: Some(PileLook {
            slots: [nth(heap, 0), nth(heap, 1), nth(heap, 2), nth(heap, 3)],
            variants: 4,
            // A lying piece is 9 points long, the size the pile notes give for confetti
            piece: 9.0,
            // and lies flat: 5.4 points high, so a thin litter is one or two pieces deep
            squash: 0.6,
            // Most places hold a piece; the gaps show the surface through the thin bed
            cover: 0.85,
            tints: TINTS,
            dark: PARTY_DARK,
            light: PARTY_LIGHT,
            // A see-through violet shade between the pieces: a shadow, not a solid layer, so the
            // litter reads as loose bits of colour
            bed_dark: [70, 44, 96, 120],
            bed_light: [120, 92, 150, 110],
        }),
    })
}

// MARK: The pictures

/// Pieces in the air are drawn this many pixels across: about their size on screen
const AIR_PX: u32 = 16;
/// Pieces in the litter are drawn small too; the pile reads the picture at its full size
const HEAP_PX: u32 = 16;

/// Every piece is designed in a square this many units across, inside the circle that touches the
/// square's sides (a heap turns pieces every way and would cut the corners)
const UNIT: f64 = 24.0;
const MID: f64 = UNIT / 2.0;

pub(crate) struct Art {
    /// Rectangle, square, dot, streamer: the order of `PIECES`
    pub(crate) air: [Picture; 4],
    pub(crate) heap: [Picture; 4],
}

static ART: OnceLock<Art> = OnceLock::new();

/// The pictures, drawn on first use and kept; the holiday looks built on this season share them
pub(crate) fn art() -> &'static Art {
    ART.get_or_init(Art::draw)
}

impl Art {
    fn draw() -> Art {
        Art {
            air: [
                Picture::from_canvas("confetti.rect", &rect(AIR_PX, false)),
                Picture::from_canvas("confetti.square", &square(AIR_PX)),
                Picture::from_canvas("confetti.dot", &dot(AIR_PX)),
                Picture::from_canvas("confetti.streamer", &streamer(AIR_PX, false)),
            ],
            heap: [
                Picture::from_canvas("confetti.heap.rect", &rect(HEAP_PX, true)),
                Picture::from_canvas("confetti.heap.square", &square(HEAP_PX)),
                Picture::from_canvas("confetti.heap.dot", &dot(HEAP_PX)),
                Picture::from_canvas("confetti.heap.streamer", &streamer(HEAP_PX, true)),
            ],
        }
    }
}

/// Paper is flat: the whole piece near white, with its lower right half a shade darker, as if the
/// light catches one side of a slight bend. That shade is what tells paper from a blob of colour.
fn paper(cv: &mut Canvas, shape: &dyn winter_festive::raster::Shape) {
    cv.fill(shape, Rgba::gray(0.98, 1.0));
    cv.clip(shape);
    let mut half = Path::new();
    half.move_to(UNIT, 0.0);
    half.line_to(UNIT, UNIT);
    half.line_to(0.0, UNIT);
    cv.fill(&half, Rgba::gray(0.0, 0.16));
    cv.reset_clip();
}

fn canvas(px: u32) -> Canvas {
    Canvas::new(UNIT, UNIT, px as f64 / UNIT)
}

/// A rectangle 0.6 as high as it is long, canvas-confetti's proportion. For the litter it is drawn
/// a little fuller, so a piece standing on end does not leave a gap.
fn rect(px: u32, heap: bool) -> Canvas {
    let (w, h) = if heap { (19.0, 13.0) } else { (20.0, 12.0) };
    let mut cv = canvas(px);
    paper(&mut cv, &RoundRect { x: MID - w / 2.0, y: MID - h / 2.0, w, h, r: 0.6 });
    cv
}

/// A square, as big as fits in the circle
fn square(px: u32) -> Canvas {
    let s = 15.6;
    let mut cv = canvas(px);
    paper(&mut cv, &RoundRect { x: MID - s / 2.0, y: MID - s / 2.0, w: s, h: s, r: 0.6 });
    cv
}

/// A round dot
fn dot(px: u32) -> Canvas {
    let mut cv = canvas(px);
    paper(&mut cv, &Ellipse { cx: MID, cy: MID, rx: 8.4, ry: 8.4, rot: 0.0 });
    cv
}

/// A thin strip of paper curled into a loose S: a wave along its length. The litter's copy is
/// thicker, so it still shows once squashed.
fn streamer(px: u32, heap: bool) -> Canvas {
    let width = if heap { 4.6 } else { 3.4 };
    // Points along the strip, end to end, kept inside the circle
    const STEPS: usize = 24;
    let pts: Vec<(f64, f64)> = (0..=STEPS)
        .map(|i| {
            let t = i as f64 / STEPS as f64;
            let x = 3.6 + 16.8 * t;
            let y = MID + 4.6 * (std::f64::consts::TAU * 1.25 * t).sin();
            (x, y)
        })
        .collect();
    let mut cv = canvas(px);
    cv.line(&pts, Rgba::gray(0.98, 1.0), width);
    // The far side of each curl is in shade: darken where the strip runs downward
    for pair in pts.windows(2) {
        if pair[1].1 < pair[0].1 {
            cv.line(pair, Rgba::gray(0.80, 1.0), width);
        }
    }
    cv
}
