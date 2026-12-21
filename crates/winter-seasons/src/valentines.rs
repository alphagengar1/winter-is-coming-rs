//! Valentine's Day: spring's petals in reds and pinks, with hearts falling among them, settling in
//! a thin scatter.
//!
//! Source. Built on the finished spring season (`spring.rs`): its two loose petals, their pictures,
//! motion numbers and thin piles are reused; only the colours change. Spring's motion is ported from
//! the Windhawk mod "Desktop Weather" (github.com/ramensoftware/windhawk-mods), MIT licence by that
//! repository's rule: Copyright (c) mikybuilds (Windhawk Desktop Weather mod). The heart outline is
//! redrawn in code from the tsparticles heart shape (shapes/heart/src/Utils.ts in
//! github.com/tsparticles/tsparticles), MIT License, Copyright (c) 2020 Matteo Bruni. The hearts
//! move by the petal model, made heavier and steadier.
//!
//! Atlas: spring's six petal pictures (shared) and two hearts, 18 x 18 and 14 x 14, 520 pixels.

use std::sync::OnceLock;

use crate::art::{colours, nth, register, Picture};
use crate::{spring, SeasonSpec};
use winter_core::{FallSpec, Landing, LightMode, PieceSpec, Season, WeatherParams};
use winter_festive::raster::{Canvas, Path, Rgba};
use winter_render::looks::{PieceLook, PileLook, SeasonLook};
use winter_render::SpriteSink;

// MARK: Numbers

/// Spring's two loose petals and a heart
static PIECES: [PieceSpec; 3] = [
    PieceSpec { weight: 0.34, ..spring::PETALS[0] },
    PieceSpec { weight: 0.24, ..spring::PETALS[1] },
    // The heart: the most common single piece
    PieceSpec {
        weight: 0.42,
        // 11 to 15 pixels across
        radius: [5.5, 7.5],
        alpha: [0.82, 0.98],
        // A touch quicker than a petal: about 45 to 70 px/s
        terminal: [50.0, 78.0],
        response: 2.0,
        // A gentle sway, 40 to 140 pixels wide, and slow
        sway: [20.0, 40.0],
        sway_freq: [0.6, 1.1],
        lift: 0.2,
        // Almost no turning: it keeps the angle it starts with
        spin: [0.0, 0.08],
        // A soft rocking, about 10 degrees each way
        rock: 0.2,
        variants: 1,
        tints: 5,
    },
];

static FALL: FallSpec = FallSpec { pieces: &PIECES, landing: Landing::Pile, area: 2.5, front: 0.5 };

pub static SPEC: SeasonSpec = SeasonSpec {
    season: Season::Valentines,
    fall: Some(&FALL),
    // Spring's soft weather
    weather: Some(WeatherParams::new(170.0, 1.0, 18.0, 18.0, 36.0, 1.0)),
    // Spring's thin scatter: 5 points on a window, 10 on the ground
    pile_height: 0.3,
    lights: LightMode::Hearts,
    fireflies: false,
};

// MARK: The look

// Petals over a dark desktop: rose, pink, blush and a soft red
const PETAL_DARK: [[u8; 3]; 8] = colours([[255, 170, 196], [246, 120, 160], [255, 206, 222], [232, 84, 120], [250, 146, 176]]);
// Hearts: bright reds and pinks
const HEART_DARK: [[u8; 3]; 8] = colours([[236, 48, 72], [255, 92, 130], [210, 30, 60], [255, 140, 170], [244, 70, 110]]);
// Over a light desktop: deeper
const PETAL_LIGHT: [[u8; 3]; 8] = colours([[232, 120, 156], [218, 80, 126], [240, 160, 186], [200, 50, 88], [226, 104, 142]]);
const HEART_LIGHT: [[u8; 3]; 8] = colours([[206, 24, 50], [228, 60, 100], [176, 16, 44], [232, 100, 136], [214, 40, 82]]);
// A pile holds both
const PILE_DARK: [[u8; 3]; 8] =
    colours([[255, 170, 196], [246, 120, 160], [255, 206, 222], [236, 48, 72], [255, 92, 130], [210, 30, 60]]);
const PILE_LIGHT: [[u8; 3]; 8] =
    colours([[232, 120, 156], [218, 80, 126], [240, 160, 186], [206, 24, 50], [228, 60, 100], [176, 16, 44]]);

fn falling(first: u16, flip: f32, dark: [[u8; 3]; 8], light: [[u8; 3]; 8]) -> PieceLook {
    PieceLook { first, variants: 1, scale: 1.0, aspect: 1.0, flip, align: false, stretch: 0.0, additive: false, tints: 5, dark, light }
}

pub fn look(sink: &mut dyn SpriteSink) -> Option<SeasonLook> {
    let petals = spring::art();
    let air = register(sink, &petals.air);
    let heap = register(sink, &petals.heap);
    let hearts = HEARTS.get_or_init(|| {
        [Picture::from_canvas("valentines.heart", &heart(AIR_PX)), Picture::from_canvas("valentines.heap.heart", &heart(HEAP_PX))]
    });
    let heart_air = register(sink, &hearts[..1]);
    let heart_heap = register(sink, &hearts[1..]);
    // Spring's turning-over speeds for the petals
    let notched = falling(nth(air, 0), 5.0, PETAL_DARK, PETAL_LIGHT);
    let round = falling(nth(air, 1), 4.0, PETAL_DARK, PETAL_LIGHT);
    // A heart never turns over: turning would show it edge-on as a thin sliver
    let heart = falling(heart_air, 0.0, HEART_DARK, HEART_LIGHT);
    let shed = PieceLook { first: air, variants: 2, scale: 3.0, tints: 6, dark: PILE_DARK, light: PILE_LIGHT, ..notched };
    Some(SeasonLook {
        pieces: [notched, round, heart, heart],
        shed,
        splash: shed,
        // Spring's scatter: two petals and the heart
        pile: Some(PileLook {
            slots: [nth(heap, 0), nth(heap, 1), heart_heap, heart_heap],
            variants: 4,
            piece: 11.0,
            squash: 0.55,
            cover: 0.68,
            tints: 6,
            dark: PILE_DARK,
            light: PILE_LIGHT,
            // A faint rose between the pieces, mostly see-through
            bed_dark: [210, 110, 136, 70],
            bed_light: [196, 84, 116, 70],
        }),
    })
}

// MARK: The heart

const AIR_PX: u32 = 18;
const HEAP_PX: u32 = 14;
const UNIT: f64 = 24.0;
const MID: f64 = UNIT / 2.0;

static HEARTS: OnceLock<[Picture; 2]> = OnceLock::new();

/// The tsparticles heart. Its path, in a box from -r to r with y pointing down, with h = r/2,
/// d = 2r and the corner (x, y) = (-r, -r): from (x, y+h) curves through the two top lobes to
/// (x+d, y+h), a curve down to (x+1.5r, y+1.5r), a line to the point (x+r, y+d), a line to
/// (x+h, y+1.5r), and a curve back. Here y points up, so it is turned over.
fn heart(px: u32) -> Canvas {
    // Small enough that the lobes stay inside the picture's circle
    const R: f64 = 9.4;
    let (r, h, d) = (R, R / 2.0, 2.0 * R);
    let (x, y) = (-r, -r);
    let at = |px: f64, py: f64| (MID + px, MID - py);
    let mut path = Path::new();
    let p = at(x, y + h);
    path.move_to(p.0, p.1);
    let mut quad = |c: (f64, f64), e: (f64, f64)| {
        let (c, e) = (at(c.0, c.1), at(e.0, e.1));
        path.quad_to(c.0, c.1, e.0, e.1);
    };
    quad((x, y), (x + h, y));
    quad((x + r, y), (x + r, y + h));
    quad((x + r, y), (x + 1.5 * r, y));
    quad((x + d, y), (x + d, y + h));
    quad((x + d, y + r), (x + 1.5 * r, y + 1.5 * r));
    let tip = at(x + r, y + d);
    path.line_to(tip.0, tip.1);
    let p = at(x + h, y + 1.5 * r);
    path.line_to(p.0, p.1);
    let (c, e) = (at(x, y + r), at(x, y + h));
    path.quad_to(c.0, c.1, e.0, e.1);

    let mut cv = Canvas::new(UNIT, UNIT, px as f64 / UNIT);
    cv.fill(&path, Rgba::gray(0.98, 1.0));
    cv.clip(&path);
    // The right half a shade darker, light from the upper left, so it reads as a shape and not a blot
    let mut half = Path::new();
    half.move_to(MID, 0.0);
    half.line_to(UNIT, 0.0);
    half.line_to(UNIT, UNIT);
    half.line_to(MID, UNIT);
    cv.fill(&half, Rgba::gray(0.0, 0.12));
    // A little deeper toward the point
    cv.radial_gradient(MID, MID - r, r * 1.1, &[(0.0, Rgba::gray(0.0, 0.22)), (1.0, Rgba::gray(0.0, 0.0))]);
    cv.reset_clip();
    cv
}
