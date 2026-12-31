//! Spring: cherry blossom petals that drift down slowly, turning over as they fall, and lie in a
//! thin scatter on window tops, the Dock and the ground.
//!
//! Source. The petal motion (fall speed, sway, turning and flipping rates, how fast a petal gives in
//! to the wind), the notched petal outline and the pinks are ported from the Windhawk mod "Desktop
//! Weather" (mods/desktop-snowfall.wh.cpp in github.com/ramensoftware/windhawk-mods), MIT licence
//! by that repository's rule for mods with no licence line: Copyright (c) mikybuilds (Windhawk
//! Desktop Weather mod). The idea of a petal with a notch cut in its tip, and the base colour
//! (235, 178, 180) with its deeper shadow pink (222, 131, 151), come from sakura-canvas
//! (github.com/599316527/sakura-canvas), The MIT License (MIT), Copyright (c) 2014 Kyle He.
//! No picture files were copied; every shape is redrawn here in code from those outlines.
//!
//! Three pieces: a notched petal (the common one), a rounder petal, and now and then a whole small
//! five-petal blossom. All are drawn pale grey so the look's colours tint them.
//!
//! Atlas: six pictures, three of 18 x 18 and three of 14 x 14, 1,560 pixels in all.

use std::sync::OnceLock;

use crate::art::{colours, nth, register, Picture};
use crate::SeasonSpec;
use winter_core::{FallSpec, Landing, LightMode, PieceSpec, Season, WeatherParams};
use winter_festive::raster::{Canvas, Path, Rgba};
use winter_render::looks::{PieceLook, PileLook, SeasonLook};
use winter_render::SpriteSink;

// MARK: Numbers
//
// The source gives each petal: fall speed 38 to 68 px/s, a sideways speed of 25 to 55 px/s that
// swings at 0.6 to 1.4 radians a second, a steady turn of up to 2.5 radians a second either way, and
// a flip (turning over) of 3 to 7 radians a second. Its sideways speed eases toward the wind at 2 per
// second. Those are already this engine's units (pixels and radians per second).

/// The three pieces. A piece's place in this list is its kind, and `look` gives the pictures in the
/// same order.
pub(crate) const PETALS: [PieceSpec; 3] = [
    // The notched petal: the most common, the lightest
    PieceSpec {
        // Share of the mix: half of everything that falls
        weight: 0.5,
        // Half its length on screen, far to near: 9 to 13 pixels long (the source draws 7 to 12;
        // a little larger here so the notch shows)
        radius: [4.5, 6.5],
        // Far petals are a little see-through, so near ones stand out
        alpha: [0.75, 0.97],
        // Sinking speed before `lift`; with lift 0.3 it falls at 0.85 of this: 38 to 68 px/s,
        // the source's range, slower than leaves and much slower than snow
        terminal: [45.0, 80.0],
        // How fast it gives in to the air: the source's 2 per second, a touch more for a petal
        // this light, so a gust carries it off at once
        response: 2.4,
        // Sideways speed of the weave, the source's 25 to 55 px/s: swings 40 to 180 pixels wide
        sway: [25.0, 55.0],
        // One weave there and back takes 4.5 to 10 seconds: a slow drift, not a flutter
        sway_freq: [0.6, 1.4],
        // A little hang at the fast part of each swing; petals drift more than they glide
        lift: 0.3,
        // Steady turning, the source's up to 2.5 radians a second
        spin: [0.2, 2.5],
        // It also tips about 35 degrees each way in time with the weave
        rock: 0.6,
        variants: 1,
        tints: 5,
    },
    // The rounder petal: a little bigger and a little slower
    PieceSpec {
        weight: 0.38,
        // 10 to 14 pixels across
        radius: [5.0, 7.0],
        alpha: [0.75, 0.97],
        // Broader, so it sinks a little slower: about 36 to 61 px/s
        terminal: [42.0, 72.0],
        response: 2.2,
        sway: [25.0, 50.0],
        sway_freq: [0.6, 1.3],
        lift: 0.3,
        spin: [0.2, 2.0],
        rock: 0.6,
        variants: 1,
        tints: 5,
    },
    // The whole blossom: rare, heavier, it comes down straighter and turns slowly
    PieceSpec {
        // About one piece in eight
        weight: 0.12,
        // 11 to 15 pixels across
        radius: [5.5, 7.5],
        alpha: [0.80, 0.98],
        // A flower holds together and drops faster than a loose petal: about 50 to 78 px/s
        terminal: [54.0, 84.0],
        response: 1.8,
        // Narrower, slower swings: 30 to 120 pixels wide
        sway: [15.0, 35.0],
        sway_freq: [0.6, 1.0],
        lift: 0.15,
        spin: [0.2, 1.2],
        rock: 0.3,
        variants: 1,
        tints: 4,
    },
];

static FALL: FallSpec = FallSpec {
    pieces: &PETALS,
    // A petal that reaches a surface stays there, in a thin scatter
    landing: Landing::Pile,
    // How much pile one petal adds: less than a leaf (autumn: 4), a petal is small
    area: 2.5,
    // Half of the far petals pass in front of windows instead of landing on them, as in autumn
    front: 0.5,
};

pub static SPEC: SeasonSpec = SeasonSpec {
    season: Season::Spring,
    fall: Some(&FALL),
    // In order: the amount (see the test for the count it gives); the fall speeds as written; a
    // light breeze of 18 px/s; swirls of 18 px/s; gusts of up to 36 px/s now and then; and how
    // much each landing adds to a pile. A spring day: softer air than autumn.
    weather: Some(WeatherParams::new(170.0, 1.0, 18.0, 18.0, 36.0, 1.0)),
    // A light scatter, about a third of a snowdrift: 5 points on a window, 10 on the ground
    pile_height: 0.3,
    lights: LightMode::Blossom,
    fireflies: false,
};

// MARK: The look

// Over a dark desktop: the source's four pinks (#FFD1DE, #FAB8CC, #FFE8F0, #F5A3BF), sakura-canvas's
// base pink, and a near white
const NOTCHED_DARK: [[u8; 3]; 8] = colours([[255, 209, 222], [250, 184, 204], [255, 232, 240], [245, 163, 191], [245, 190, 194]]);
const ROUND_DARK: [[u8; 3]; 8] = colours([[255, 240, 245], [250, 184, 204], [255, 209, 222], [240, 178, 184], [245, 163, 191]]);
const BLOSSOM_DARK: [[u8; 3]; 8] = colours([[255, 222, 232], [250, 196, 212], [255, 240, 245], [242, 170, 196]]);
// Over a light desktop: deeper pinks, down to sakura-canvas's shadow pink (#DE8397) and below, so
// they still show on white
const NOTCHED_LIGHT: [[u8; 3]; 8] = colours([[238, 150, 176], [226, 124, 158], [244, 172, 194], [214, 100, 140], [222, 131, 151]]);
const ROUND_LIGHT: [[u8; 3]; 8] = colours([[244, 180, 200], [226, 124, 158], [238, 150, 176], [222, 131, 151], [214, 100, 140]]);
const BLOSSOM_LIGHT: [[u8; 3]; 8] = colours([[236, 146, 174], [228, 128, 160], [242, 168, 190], [212, 104, 142]]);
// A pile holds every piece, so its colours are a pick from all of them
const PILE_DARK: [[u8; 3]; 8] =
    colours([[255, 209, 222], [250, 184, 204], [255, 232, 240], [245, 163, 191], [245, 190, 194], [255, 240, 245]]);
const PILE_LIGHT: [[u8; 3]; 8] =
    colours([[238, 150, 176], [226, 124, 158], [244, 172, 194], [214, 100, 140], [222, 131, 151], [244, 180, 200]]);

/// One piece in the air. `flip` is how fast it turns over compared with its weave. The source flips
/// a petal at 3 to 7 radians a second against a weave of about 1, so about 4 to 5 times the weave.
fn falling(first: u16, flip: f32, tints: u8, dark: [[u8; 3]; 8], light: [[u8; 3]; 8]) -> PieceLook {
    PieceLook { first, variants: 1, scale: 1.0, aspect: 1.0, flip, align: false, stretch: 0.0, additive: false, tints, dark, light }
}

/// The pictures and how they are drawn. The pictures are drawn once for the whole run of the app and
/// kept; asking again only looks six names up in the atlas.
pub fn look(sink: &mut dyn SpriteSink) -> Option<SeasonLook> {
    let art = ART.get_or_init(Art::draw);
    let air = register(sink, &art.air);
    let heap = register(sink, &art.heap);
    let notched = falling(nth(air, 0), 5.0, 5, NOTCHED_DARK, NOTCHED_LIGHT);
    let round = falling(nth(air, 1), 4.0, 5, ROUND_DARK, ROUND_LIGHT);
    // A whole flower turns over slowly
    let blossom = falling(nth(air, 2), 1.5, 4, BLOSSOM_DARK, BLOSSOM_LIGHT);
    // Petals blown off a pile: a loose petal of either kind, in the pile's colours. Loose bits are
    // small numbers in the engine (0.5 to 2.5), so `scale` makes them petal sized (smaller than a leaf).
    let shed = PieceLook { first: air, variants: 2, scale: 3.0, tints: 6, dark: PILE_DARK, light: PILE_LIGHT, ..notched };
    Some(SeasonLook {
        // There is no fourth piece; the place is filled so a stray kind still draws a petal
        pieces: [notched, round, blossom, notched],
        shed,
        // Nothing splashes in spring
        splash: shed,
        pile: Some(PileLook {
            slots: [nth(heap, 0), nth(heap, 1), nth(heap, 2), nth(heap, 0)],
            variants: 3,
            // A lying petal is 11 points long, smaller than a leaf (15)
            piece: 11.0,
            // and a little over half as high: it lies flat, one or two deep at most
            squash: 0.55,
            // Only about two places in three hold a petal: a scatter, with the surface showing
            cover: 0.68,
            tints: 6,
            dark: PILE_DARK,
            light: PILE_LIGHT,
            // A faint pink between the petals, mostly see-through, so the gaps read as gaps in a
            // scatter and not as a solid strip
            bed_dark: [214, 150, 166, 70],
            bed_light: [204, 120, 146, 70],
        }),
    })
}

// MARK: The pictures

/// Petals in the air are drawn this many pixels across, about their size on screen
const AIR_PX: u32 = 18;
/// Petals in a pile are smaller on screen and squashed
const HEAP_PX: u32 = 14;
/// Every piece is designed in a square this many units across, tip up, base down, inside the circle
/// that touches the square's sides (a pile turns pieces every way)
const UNIT: f64 = 24.0;
const MID: f64 = UNIT / 2.0;

pub(crate) struct Art {
    /// Notched, round, blossom: the order of `PETALS`
    pub(crate) air: [Picture; 3],
    pub(crate) heap: [Picture; 3],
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
                Picture::from_canvas("spring.notched", &single(AIR_PX, NOTCHED, 1.0)),
                Picture::from_canvas("spring.round", &single(AIR_PX, ROUND, 1.0)),
                Picture::from_canvas("spring.blossom", &blossom(AIR_PX)),
            ],
            heap: [
                // Wider for a pile, so the gaps beside a petal on end do not show as stripes
                Picture::from_canvas("spring.heap.notched", &single(HEAP_PX, NOTCHED, 1.3)),
                Picture::from_canvas("spring.heap.round", &single(HEAP_PX, ROUND, 1.2)),
                Picture::from_canvas("spring.heap.blossom", &blossom(HEAP_PX)),
            ],
        }
    }
}

/// A petal outline in the source's own units: x runs along the petal from the base (-1) to the tip
/// (1), y is across it. `width` scales y, `notch` is how far in the cut in the tip reaches (the
/// source: 0.78) and `corner` how far out from the middle its two corners sit (the source: 0.3).
#[derive(Clone, Copy)]
struct Shape {
    width: f64,
    notch: f64,
    corner: f64,
}

/// The source's notched petal, as written
const NOTCHED: Shape = Shape { width: 1.0, notch: 0.78, corner: 0.3 };
/// A rounder petal: broader, with a shallower notch nearer the middle
const ROUND: Shape = Shape { width: 1.35, notch: 0.9, corner: 0.22 };

/// Add a curve from the pen's place `p0` with two control points to `p3`, in short straight steps
/// (the rasterizer has only straight lines and one-control-point curves)
fn cubic(path: &mut Path, at: &dyn Fn(f64, f64) -> (f64, f64), p0: (f64, f64), c1: (f64, f64), c2: (f64, f64), p3: (f64, f64)) {
    const STEPS: usize = 12;
    for i in 1..=STEPS {
        let t = i as f64 / STEPS as f64;
        let u = 1.0 - t;
        let x = u * u * u * p0.0 + 3.0 * u * u * t * c1.0 + 3.0 * u * t * t * c2.0 + t * t * t * p3.0;
        let y = u * u * u * p0.1 + 3.0 * u * u * t * c1.1 + 3.0 * u * t * t * c2.1 + t * t * t * p3.1;
        let (px, py) = at(x, y);
        path.line_to(px, py);
    }
}

/// The petal outline, placed by `at` (which turns the source's units into points on the canvas).
/// The source's path: from the base (-1, 0) a curve through (-0.5, -0.75) and (0.7, -0.85) to a
/// corner at (1, -0.3), a line in to the notch at (0.78, 0), out to (1, 0.3), and the mirror curve
/// back to the base.
fn petal_path(shape: Shape, at: &dyn Fn(f64, f64) -> (f64, f64)) -> Path {
    let w = shape.width;
    let c = shape.corner;
    let mut path = Path::new();
    let start = at(-1.0, 0.0);
    path.move_to(start.0, start.1);
    cubic(&mut path, at, (-1.0, 0.0), (-0.5, -0.75 * w), (0.7, -0.85 * w), (1.0, -c * w));
    let notch = at(shape.notch, 0.0);
    path.line_to(notch.0, notch.1);
    let corner = at(1.0, c * w);
    path.line_to(corner.0, corner.1);
    cubic(&mut path, at, (1.0, c * w), (0.7, 0.85 * w), (-0.5, 0.75 * w), (-1.0, 0.0));
    path
}

/// One loose petal: tip up, filling the picture. Pale, with a deeper flush at the base (a real
/// cherry petal is pinker where it joined the flower) and a faint middle line.
fn single(px: u32, shape: Shape, wider: f64) -> Canvas {
    // Half the petal's length in units: the notch corners reach 1.04 of it from the middle, so it
    // stays inside the circle
    const HALF: f64 = 10.6;
    let shape = Shape { width: shape.width * wider, ..shape };
    // The source's x runs up the picture, its y across
    let at = |x: f64, y: f64| (MID + y * HALF, MID + x * HALF);
    let blade = petal_path(shape, &at);
    let mut cv = Canvas::new(UNIT, UNIT, px as f64 / UNIT);
    cv.fill(&blade, Rgba::gray(0.98, 1.0));
    cv.clip(&blade);
    // The flush at the base: darkest where the petal joined the flower, gone by the middle
    let base = at(-1.0, 0.0);
    cv.radial_gradient(base.0, base.1, HALF * 1.1, &[(0.0, Rgba::gray(0.0, 0.34)), (1.0, Rgba::gray(0.0, 0.0))]);
    // One side a shade darker, as if the petal were cupped, so it reads as a petal and not a blot
    let mut half = Path::new();
    half.move_to(MID, 0.0);
    half.line_to(UNIT, 0.0);
    half.line_to(UNIT, UNIT);
    half.line_to(MID, UNIT);
    cv.fill(&half, Rgba::gray(0.0, 0.08));
    // A faint line up the middle, from the base most of the way to the notch
    cv.line(&[at(-0.9, 0.0), at(0.55, 0.0)], Rgba::gray(0.0, 0.16), 0.8);
    cv.reset_clip();
    cv
}

/// A whole small blossom: five notched petals round a darker middle with a few stamens
fn blossom(px: u32) -> Canvas {
    let mut cv = Canvas::new(UNIT, UNIT, px as f64 / UNIT);
    // Each petal runs from near the middle out to the edge of the circle
    const INNER: f64 = 1.2;
    const OUTER: f64 = 11.2;
    let half = (OUTER - INNER) / 2.0;
    let shape = Shape { width: 1.5, notch: 0.8, corner: 0.3 };
    let petals: Vec<Path> = (0..5)
        .map(|k| {
            // The first petal points straight up
            let angle = std::f64::consts::FRAC_PI_2 + k as f64 * std::f64::consts::TAU / 5.0;
            let (s, c) = angle.sin_cos();
            let at = move |x: f64, y: f64| {
                let along = INNER + (x + 1.0) * half;
                let across = y * half;
                (MID + along * c - across * s, MID + along * s + across * c)
            };
            petal_path(shape, &at)
        })
        .collect();
    for p in &petals {
        cv.fill(p, Rgba::gray(0.98, 1.0));
    }
    // A thin darker edge round each petal, so the five show where they overlap
    for p in &petals {
        cv.stroke_path(p, Rgba::gray(0.0, 0.18), 0.7);
    }
    // The flush in the middle, then the centre and its stamens
    cv.radial_gradient(MID, MID, 6.5, &[(0.0, Rgba::gray(0.0, 0.30)), (1.0, Rgba::gray(0.0, 0.0))]);
    cv.ellipse(MID, MID, 2.0, 2.0, Rgba::gray(0.62, 1.0));
    for k in 0..5 {
        let angle = std::f64::consts::FRAC_PI_2 + (k as f64 + 0.5) * std::f64::consts::TAU / 5.0;
        let (s, c) = angle.sin_cos();
        cv.ellipse(MID + 3.6 * c, MID + 3.6 * s, 0.9, 0.9, Rgba::gray(0.55, 1.0));
    }
    cv
}
