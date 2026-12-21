//! Halloween: autumn's leaves in a darker palette, and now and then a small bat.
//!
//! Source. Built on the finished autumn season (`autumn.rs`): its three leaves, their pictures, their
//! motion numbers and its heaps are reused as they are; only the colours change. Autumn's motion is
//! ported from the Windhawk mod "Desktop Weather" (github.com/ramensoftware/windhawk-mods), MIT
//! licence by that repository's rule: Copyright (c) mikybuilds (Windhawk Desktop Weather mod). No
//! open source with bat flight was found, so the bat uses the leaf model too. The bat is drawn here.
//!
//! Atlas: autumn's six leaf pictures (shared, nothing extra when autumn has shown) and one bat of
//! 20 x 20, 400 pixels.

use std::sync::OnceLock;

use crate::art::{colours, nth, register, Picture};
use crate::{autumn, SeasonSpec};
use winter_core::{FallSpec, Landing, LightMode, PieceSpec, Season, WeatherParams};
use winter_festive::raster::{Canvas, Path, Rgba};
use winter_render::looks::{PieceLook, PileLook, SeasonLook};
use winter_render::SpriteSink;

// MARK: Numbers

/// Autumn's three leaves, a little rarer each to make room for the bat, which is the fourth kind
static PIECES: [PieceSpec; 4] = [
    PieceSpec { weight: 0.33, ..autumn::LEAVES[0] },
    PieceSpec { weight: 0.31, ..autumn::LEAVES[1] },
    PieceSpec { weight: 0.28, ..autumn::LEAVES[2] },
    // The bat: about one piece in twelve
    PieceSpec {
        weight: 0.08,
        // 13 to 19 pixels from wing tip to wing tip, a little bigger than a leaf so the shape reads
        radius: [6.5, 9.5],
        // Nearly solid, so the dark body still shows over a dark desktop
        alpha: [0.88, 0.98],
        // A little quicker than a leaf: it drops between flaps
        terminal: [65.0, 95.0],
        response: 3.0,
        // A leaf's weave: 60 to 200 pixels from side to side
        sway: [60.0, 120.0],
        sway_freq: [1.5, 2.4],
        // It hangs at the side of each swing, as if gliding
        lift: 0.5,
        // Hardly turns, so it mostly stays the way it started
        spin: [0.0, 0.1],
        // Banks about 15 degrees each way in time with the weave
        rock: 0.25,
        variants: 1,
        tints: 3,
    },
];

static FALL: FallSpec = FallSpec { pieces: &PIECES, landing: Landing::Pile, area: 4.0, front: 0.5 };

pub static SPEC: SeasonSpec = SeasonSpec {
    season: Season::Halloween,
    fall: Some(&FALL),
    // Autumn's weather: about 100 pieces in the air, a 24 px/s breeze, swirls and gusts
    weather: Some(WeatherParams::new(120.0, 1.0, 24.0, 24.0, 46.0, 1.0)),
    // Autumn's heaps: 14 points on a window, 30 on the ground
    pile_height: 0.9,
    lights: LightMode::Harvest,
    fireflies: false,
};

// MARK: The look

// Leaves over a dark desktop: deep pumpkin orange, rust, burnt amber, near-black brown, and a dull
// purple now and then. Each leaf has its own lean.
const OVAL_DARK: [[u8; 3]; 8] = colours([[232, 112, 24], [214, 88, 22], [178, 66, 26], [96, 54, 34], [132, 72, 150]]);
const MAPLE_DARK: [[u8; 3]; 8] = colours([[226, 96, 20], [186, 58, 24], [150, 44, 26], [84, 46, 30], [236, 130, 30]]);
const OAK_DARK: [[u8; 3]; 8] = colours([[162, 76, 34], [120, 64, 36], [78, 46, 32], [204, 98, 26], [118, 62, 132]]);
// The same over a light desktop: deeper
const OVAL_LIGHT: [[u8; 3]; 8] = colours([[206, 88, 10], [188, 66, 10], [150, 48, 16], [72, 38, 22], [104, 50, 124]]);
const MAPLE_LIGHT: [[u8; 3]; 8] = colours([[200, 74, 8], [160, 42, 14], [124, 32, 18], [62, 32, 20], [210, 104, 14]]);
const OAK_LIGHT: [[u8; 3]; 8] = colours([[136, 58, 22], [96, 48, 26], [58, 34, 22], [178, 76, 14], [92, 44, 108]]);
// The bat: purples that the picture's near-black body darkens to black-purple, and that light its
// pale edge to a soft violet, so it shows over a dark desktop
const BAT_DARK: [[u8; 3]; 8] = colours([[150, 118, 186], [128, 104, 160], [170, 136, 196]]);
const BAT_LIGHT: [[u8; 3]; 8] = colours([[104, 74, 128], [88, 64, 110], [116, 84, 136]]);
// A heap holds every leaf: oranges, rust, browns and one purple
const HEAP_DARK: [[u8; 3]; 8] =
    colours([[232, 112, 24], [214, 88, 22], [186, 58, 24], [150, 44, 26], [162, 76, 34], [96, 54, 34], [204, 98, 26], [122, 66, 136]]);
const HEAP_LIGHT: [[u8; 3]; 8] =
    colours([[206, 88, 10], [188, 66, 10], [160, 42, 14], [124, 32, 18], [136, 58, 22], [72, 38, 22], [178, 76, 14], [96, 46, 112]]);

fn falling(first: u16, flip: f32, tints: u8, dark: [[u8; 3]; 8], light: [[u8; 3]; 8]) -> PieceLook {
    PieceLook { first, variants: 1, scale: 1.0, aspect: 1.0, flip, align: false, stretch: 0.0, additive: false, tints, dark, light }
}

pub fn look(sink: &mut dyn SpriteSink) -> Option<SeasonLook> {
    let leaves = autumn::art();
    let air = register(sink, &leaves.air);
    let heap = register(sink, &leaves.heap);
    let bat = register(sink, std::slice::from_ref(BAT.get_or_init(|| Picture::from_canvas("halloween.bat", &bat(AIR_PX)))));
    // Autumn's turning-over speeds
    let oval = falling(nth(air, 0), 1.5, 5, OVAL_DARK, OVAL_LIGHT);
    let maple = falling(nth(air, 1), 0.7, 5, MAPLE_DARK, MAPLE_LIGHT);
    let oak = falling(nth(air, 2), 1.0, 5, OAK_DARK, OAK_LIGHT);
    // The bat's narrowing reads as a wing beat: about one beat a second
    let bat = falling(bat, 3.0, 3, BAT_DARK, BAT_LIGHT);
    let shed = PieceLook { first: air, variants: 3, scale: 4.0, tints: 8, dark: HEAP_DARK, light: HEAP_LIGHT, ..oak };
    Some(SeasonLook {
        pieces: [oval, maple, oak, bat],
        shed,
        splash: shed,
        // Autumn's heap, in the darker colours; bats that land join it as leaves
        pile: Some(PileLook {
            slots: [nth(heap, 0), nth(heap, 1), nth(heap, 2), nth(heap, 0)],
            variants: 3,
            piece: 15.0,
            squash: 0.5,
            cover: 0.95,
            tints: 8,
            dark: HEAP_DARK,
            light: HEAP_LIGHT,
            // Dark brown litter, the colour of a leaf in shade
            bed_dark: [86, 46, 26, 240],
            bed_light: [96, 52, 30, 240],
        }),
    })
}

// MARK: The bat

const AIR_PX: u32 = 20;
const UNIT: f64 = 24.0;
const MID: f64 = UNIT / 2.0;

static BAT: OnceLock<Picture> = OnceLock::new();

/// A bat seen from below, wings spread: a dark body, ears, and wings whose lower edge is cut into
/// three scallops between the finger tips. The outline gets a pale edge so the tint can light it.
fn bat(px: u32) -> Canvas {
    // The right half, from the top of the head round the wing to the bottom of the body (y is up)
    let right = [
        (12.0, 15.4), // the dip between the ears
        (13.3, 18.0), // ear tip
        (13.9, 15.0),
        (15.0, 14.6), // shoulder
        (17.2, 15.8),
        (19.4, 16.8),
        (22.4, 16.0), // wing tip, raised
    ];
    // Deep scallops back toward the body: (control point, finger tip or end)
    let scallops = [((20.0, 13.8), (20.6, 10.0)), ((18.8, 12.8), (17.4, 9.2)), ((15.2, 11.8), (13.4, 8.4))];
    let mut path = Path::new();
    path.move_to(right[0].0, right[0].1);
    for p in &right[1..] {
        path.line_to(p.0, p.1);
    }
    for (c, e) in scallops {
        path.quad_to(c.0, c.1, e.0, e.1);
    }
    path.quad_to(13.0, 6.6, 12.0, 6.4); // the bottom of the body
    // The left half: the same, mirrored, back up to the head
    let mirror = |p: (f64, f64)| (UNIT - p.0, p.1);
    let ends: Vec<(f64, f64)> = [right[6], scallops[0].1, scallops[1].1].to_vec();
    let m = mirror((13.0, 6.6));
    let e = mirror(scallops[2].1);
    path.quad_to(m.0, m.1, e.0, e.1);
    for i in (0..3).rev() {
        let (c, e) = (mirror(scallops[i].0), mirror(ends[i]));
        path.quad_to(c.0, c.1, e.0, e.1);
    }
    for p in right[1..6].iter().rev() {
        let q = mirror(*p);
        path.line_to(q.0, q.1);
    }
    let mut cv = Canvas::new(UNIT, UNIT, px as f64 / UNIT);
    // The pale edge first, then the dark body over it, so about half the edge line shows outside
    cv.stroke_path(&path, Rgba::gray(0.85, 1.0), 1.6);
    cv.fill(&path, Rgba::gray(0.30, 1.0));
    // The body a shade darker than the wings, so the shape reads as a bat and not a blot
    cv.ellipse(MID, 10.8, 1.8, 4.0, Rgba::gray(0.18, 1.0));
    cv
}
