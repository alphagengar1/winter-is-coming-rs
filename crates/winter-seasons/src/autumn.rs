//! Autumn: leaves that weave down, turn over as they fall, and gather in heaps.
//!
//! Three leaves, each drawn here in code: a small pointed oval (like a beech leaf), a maple leaf and
//! an oak leaf. They are drawn pale grey so the look's colours tint them.
//!
//! This file is the worked example for a season. The numbers come first (`SPEC`), then how the
//! pieces are drawn in the air and in a heap (`look`), then the pictures themselves.

use std::sync::OnceLock;

use crate::art::{colours, nth, register, Picture};
use crate::SeasonSpec;
use winter_core::{FallSpec, Landing, LightMode, PieceSpec, Season, WeatherParams};
use winter_festive::raster::{Canvas, Path, Rgba, RoundRect};
use winter_render::looks::{PieceLook, PileLook, SeasonLook};
use winter_render::SpriteSink;

// MARK: Numbers

/// The three leaves. A leaf's place in this list is its kind, and `look` gives the pictures in the
/// same order.
pub(crate) const LEAVES: [PieceSpec; 3] = [
    // The small pointed leaf: the most common, the lightest, the quickest to flutter
    PieceSpec {
        // Share of the mix: a little over a third of all leaves
        weight: 0.36,
        // Half its length on screen, far to near: 10 to 16 pixels long
        radius: [5.0, 8.0],
        // Far leaves are a little see-through, so near ones stand out from them
        alpha: [0.80, 0.98],
        // Sinking speed with nothing holding it up, far to near. It really falls at about three
        // quarters of this, because of `lift` below: slower than snow of its size.
        terminal: [60.0, 95.0],
        // How fast it gives in to the air: high, so a gust carries it off at once
        response: 3.2,
        // Speed of the weave from side to side. With `sway_freq` this makes each swing about 50 to
        // 160 pixels from one side to the other, before the breeze is counted.
        sway: [60.0, 120.0],
        // How quickly it swings: one weave there and back takes 2.6 to 4.2 seconds, each leaf its own
        sway_freq: [1.5, 2.4],
        // How much the fall is held up while it glides sideways: it sinks, hangs, sinks
        lift: 0.5,
        // Slow steady turning, so no two leaves keep the same angle
        spin: [0.1, 0.6],
        // It also tips about 45 degrees each way in time with the weave
        rock: 0.8,
        variants: 1,
        tints: 5,
    },
    // The maple leaf: the biggest, it glides widest and hangs longest
    PieceSpec {
        weight: 0.34,
        // 12 to 18 pixels across
        radius: [6.0, 9.0],
        alpha: [0.82, 0.98],
        // A broad leaf sinks slowest
        terminal: [55.0, 82.0],
        // Heavier, so it takes a moment longer to follow a gust
        response: 2.6,
        // Wide, slow swings: 85 to 230 pixels from side to side, 3.3 to 5.2 seconds there and back
        sway: [80.0, 140.0],
        sway_freq: [1.2, 1.9],
        // It all but stops sinking at the fastest part of each glide
        lift: 0.6,
        spin: [0.05, 0.35],
        // Tips nearly 60 degrees each way: a maple leaf sails like a tray
        rock: 1.0,
        variants: 1,
        tints: 5,
    },
    // The oak leaf: between the two
    PieceSpec {
        weight: 0.30,
        // 11 to 18 pixels long
        radius: [5.6, 8.8],
        alpha: [0.80, 0.98],
        terminal: [58.0, 88.0],
        response: 2.9,
        sway: [70.0, 130.0],
        sway_freq: [1.3, 2.1],
        lift: 0.55,
        spin: [0.1, 0.5],
        rock: 0.9,
        variants: 1,
        tints: 5,
    },
];

static FALL: FallSpec = FallSpec {
    pieces: &LEAVES,
    // A leaf that reaches a surface joins the heap there
    landing: Landing::Pile,
    // How much heap one leaf adds. At 4 a landed leaf adds a little more than one leaf's worth to
    // the heap that is drawn, so heaps grow at about the pace the leaves arrive. Measured at the
    // middle setting: a first layer on a window in a minute or two and a full heap there in about
    // ten; the ground, which heaps twice as high, takes about half an hour.
    area: 4.0,
    // Half of the far leaves pass in front of windows instead of landing on them. That is twice
    // the share snow has: leaves are few, and without this the air below a window's top is empty.
    front: 0.5,
};

pub static SPEC: SeasonSpec = SeasonSpec {
    season: Season::Autumn,
    fall: Some(&FALL),
    // In order: about 100 leaves in the air over a bare 1440 x 900 screen, a third of gentle snow
    // (measured with one window and the Dock in the way: about 85, because what lands on a window
    // leaves the air early);
    // the fall speeds above as written; a steady breeze of 24 px/s; swirls of 24 px/s that push
    // neighbouring leaves different ways; gusts of up to 46 px/s that sweep across now and then;
    // and how much each landing adds to a heap.
    weather: Some(WeatherParams::new(120.0, 1.0, 24.0, 24.0, 46.0, 1.0)),
    // Leaves heap a little lower than a snowdrift: 14 points on a window, 30 on the ground
    pile_height: 0.9,
    lights: LightMode::Harvest,
    fireflies: false,
};

// MARK: The look

// Colours over a dark desktop, by leaf. Each leaf turns the colours its tree does.
const OVAL_DARK: [[u8; 3]; 8] = colours([[246, 200, 66], [238, 168, 48], [232, 128, 44], [168, 160, 64], [200, 94, 44]]);
const MAPLE_DARK: [[u8; 3]; 8] = colours([[216, 62, 40], [234, 98, 36], [242, 140, 40], [244, 182, 60], [184, 46, 50]]);
const OAK_DARK: [[u8; 3]; 8] = colours([[180, 106, 52], [208, 152, 72], [156, 88, 46], [228, 162, 56], [152, 144, 62]]);
// The same over a light desktop: a little deeper, so they do not wash out
const OVAL_LIGHT: [[u8; 3]; 8] = colours([[222, 166, 26], [212, 136, 22], [206, 100, 24], [132, 128, 38], [172, 72, 28]]);
const MAPLE_LIGHT: [[u8; 3]; 8] = colours([[192, 44, 28], [210, 76, 20], [218, 114, 20], [220, 150, 28], [156, 32, 38]]);
const OAK_LIGHT: [[u8; 3]; 8] = colours([[150, 82, 36], [178, 122, 46], [128, 68, 32], [200, 132, 30], [122, 116, 40]]);
// A heap holds every leaf, so its colours are a pick from all three: reds, oranges, amber,
// yellow, browns and one olive
const HEAP_DARK: [[u8; 3]; 8] =
    colours([[216, 62, 40], [234, 98, 36], [242, 140, 40], [244, 182, 60], [246, 200, 66], [180, 106, 52], [208, 152, 72], [160, 152, 62]]);
const HEAP_LIGHT: [[u8; 3]; 8] =
    colours([[192, 44, 28], [210, 76, 20], [218, 114, 20], [220, 150, 28], [222, 166, 26], [150, 82, 36], [178, 122, 46], [128, 122, 40]]);

/// One leaf in the air. `flip` is how fast it turns over compared with its weave: at 1 it shows
/// its edge at the fastest part of every swing.
fn falling(first: u16, flip: f32, dark: [[u8; 3]; 8], light: [[u8; 3]; 8]) -> PieceLook {
    PieceLook { first, variants: 1, scale: 1.0, aspect: 1.0, flip, align: false, stretch: 0.0, additive: false, tints: 5, dark, light }
}

/// The pictures and how they are drawn. The pictures are drawn once for the whole run of the app
/// (measured: 8 thousandths of a second in a release build, once, when autumn first shows) and
/// kept, 8 KB of them; asking again only looks six names up in the atlas (a ten-millionth of a second).
pub fn look(sink: &mut dyn SpriteSink) -> Option<SeasonLook> {
    let art = ART.get_or_init(Art::draw);
    let air = register(sink, &art.air);
    let heap = register(sink, &art.heap);
    // The small leaf turns over quickest and the maple slowest, so the three are never in step
    let oval = falling(nth(air, 0), 1.5, OVAL_DARK, OVAL_LIGHT);
    let maple = falling(nth(air, 1), 0.7, MAPLE_DARK, MAPLE_LIGHT);
    let oak = falling(nth(air, 2), 1.0, OAK_DARK, OAK_LIGHT);
    // Leaves knocked off a heap: any of the three, in the heap's colours, tumbling. Loose bits are
    // small numbers in the engine (0.5 to 2.5), so `scale` makes them leaf sized.
    let shed = PieceLook { first: air, variants: 3, scale: 4.0, tints: 8, dark: HEAP_DARK, light: HEAP_LIGHT, ..oak };
    Some(SeasonLook {
        // There is no fourth leaf; the place is filled so a stray kind still draws a leaf
        pieces: [oval, maple, oak, oval],
        shed,
        // Nothing splashes in autumn
        splash: shed,
        pile: Some(PileLook {
            slots: [nth(heap, 0), nth(heap, 1), nth(heap, 2), nth(heap, 0)],
            variants: 3,
            // A lying leaf is 15 points long
            piece: 15.0,
            // and half as high as it is long: it lies flat, seen from the side. Flat leaves also
            // stack: a full heap is two leaves deep on a window and four on the ground.
            squash: 0.5,
            // Nearly every place holds a leaf; the few gaps show the litter underneath
            cover: 0.95,
            tints: 8,
            dark: HEAP_DARK,
            light: HEAP_LIGHT,
            // Brown litter between the leaves, nearly solid. It is the brown of a leaf in shade, not
            // darker: the gaps between leaves then read as more leaves, not as holes.
            bed_dark: [124, 76, 36, 240],
            bed_light: [134, 84, 40, 240],
        }),
    })
}

// MARK: The pictures

/// Leaves in the air are drawn this many pixels across: about the size they have on screen, so
/// they are neither blurred nor thinned out
const AIR_PX: u32 = 20;
/// Leaves in a heap are smaller on screen and squashed, so they get smaller pictures. Three
/// pictures of each size add 1,968 pixels to the atlas: less than one 45 x 45 picture.
const HEAP_PX: u32 = 16;

/// Every leaf is designed in a square this many units across, tip up, stem down, inside the
/// circle that touches the square's sides (a heap turns leaves every way and would cut the corners)
const UNIT: f64 = 24.0;

pub(crate) struct Art {
    /// Oval, maple, oak: the order of `LEAVES`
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
                Picture::from_canvas("autumn.oval", &oval(AIR_PX, true)),
                Picture::from_canvas("autumn.maple", &maple(AIR_PX, true)),
                Picture::from_canvas("autumn.oak", &oak(AIR_PX, true)),
            ],
            heap: [
                Picture::from_canvas("autumn.heap.oval", &oval(HEAP_PX, false)),
                Picture::from_canvas("autumn.heap.maple", &maple(HEAP_PX, false)),
                Picture::from_canvas("autumn.heap.oak", &oak(HEAP_PX, false)),
            ],
        }
    }
}

/// The same point on the other side of the leaf's middle line
fn across(p: (f64, f64)) -> (f64, f64) {
    (UNIT - p.0, p.1)
}

/// A closed outline from the points down its right side (tip first, base last); the left side is
/// the mirror image
fn outline(right: &[(f64, f64)]) -> Path {
    let mut path = Path::new();
    path.move_to(right[0].0, right[0].1);
    for p in &right[1..] {
        path.line_to(p.0, p.1);
    }
    for p in right[1..right.len() - 1].iter().rev() {
        let q = across(*p);
        path.line_to(q.0, q.1);
    }
    path
}

/// Paint one leaf: the blade pale grey, its right half a shade darker (as if folded along the
/// middle), the veins darker again, and the stem. `veins` are drawn as lines; the first is the
/// middle one and is thicker. A leaf for a heap (`fine` off) gets a stronger fold, because in a
/// heap that fold is what tells one small leaf from the next.
fn paint(px: u32, fine: bool, blade: &Path, veins: &[&[(f64, f64)]], stem: &[(f64, f64)]) -> Canvas {
    let mut cv = Canvas::new(UNIT, UNIT, px as f64 / UNIT);
    // The stem first, so the blade sits over its top end
    cv.line(stem, Rgba::gray(0.60, 1.0), 1.5);
    cv.fill(blade, Rgba::gray(0.98, 1.0));
    cv.clip(blade);
    let fold = if fine { 0.13 } else { 0.24 };
    cv.fill(&RoundRect { x: UNIT / 2.0, y: 0.0, w: UNIT / 2.0, h: UNIT, r: 0.0 }, Rgba::gray(0.0, fold));
    for (i, vein) in veins.iter().enumerate() {
        let (width, dark) = if i == 0 { (1.3, 0.34) } else { (0.9, 0.22) };
        cv.line(vein, Rgba::gray(0.0, dark), width);
    }
    cv.reset_clip();
    cv
}

/// How much wider than life a long leaf is drawn for a heap. A heap turns its leaves every way and
/// then flattens them, and a slim leaf standing on end leaves a gap beside it that shows as a dark
/// stripe; a fuller leaf closes the gap.
const HEAP_WIDER: f64 = 1.4;

/// A pointed oval leaf with a middle vein and side veins, like a beech's
fn oval(px: u32, fine: bool) -> Canvas {
    let wide = if fine { 1.0 } else { HEAP_WIDER };
    // The right side, tip to base, as three curves: (control point, end point)
    let right = [((14.0, 20.0), (16.8, 16.6)), ((19.6, 13.0), (18.0, 9.2)), ((16.4, 5.0), (12.0, 4.6))];
    let stretch = |p: (f64, f64)| (12.0 + (p.0 - 12.0) * wide, p.1);
    let mut blade = Path::new();
    blade.move_to(12.0, 22.8);
    for (c, e) in right.map(|(c, e)| (stretch(c), stretch(e))) {
        blade.quad_to(c.0, c.1, e.0, e.1);
    }
    // Back up the left side: the same curves mirrored, base to tip
    let ends = [(12.0, 22.8), right[0].1, right[1].1];
    for i in (0..3).rev() {
        let (c, e) = (across(stretch(right[i].0)), across(stretch(ends[i])));
        blade.quad_to(c.0, c.1, e.0, e.1);
    }
    let mid = [(12.0, 5.2), (12.0, 21.6)];
    let mut veins: Vec<Vec<(f64, f64)>> = vec![mid.to_vec()];
    if fine {
        // Side veins leave the middle one in pairs and run up and out
        for (y, reach) in [(8.0, 5.2), (11.2, 5.8), (14.4, 4.8), (17.4, 3.0)] {
            let right = [(12.0, y), (12.0 + reach, y + reach * 0.75)];
            veins.push(right.to_vec());
            veins.push(right.iter().map(|p| across(*p)).collect());
        }
    }
    let veins: Vec<&[(f64, f64)]> = veins.iter().map(Vec::as_slice).collect();
    paint(px, fine, &blade, &veins, &[(12.0, 5.6), (12.1, 1.2)])
}

/// A maple leaf: five pointed parts with teeth, and a vein to each point
fn maple(px: u32, fine: bool) -> Canvas {
    let right = [
        (12.0, 22.6), // the top point
        (13.4, 19.2),
        (15.4, 19.6),
        (14.0, 15.2), // the cut between the top part and the side part
        (16.8, 16.6),
        (17.2, 18.8),
        (18.4, 16.8),
        (21.4, 16.4), // the side point
        (18.9, 13.8),
        (19.8, 12.3),
        (16.3, 11.3), // the cut above the lowest part
        (19.9, 7.7),  // the lowest point
        (16.6, 8.4),
        (14.3, 6.6),
        (12.0, 7.5), // where the stem joins
    ];
    let blade = outline(&right);
    let base = (12.0, 7.8);
    let mut veins: Vec<Vec<(f64, f64)>> = vec![vec![base, (12.0, 21.2)]];
    for tip in [(19.6, 15.9), (18.2, 8.5)] {
        if fine || tip.1 > 12.0 {
            veins.push(vec![base, tip]);
            veins.push(vec![base, across(tip)]);
        }
    }
    let veins: Vec<&[(f64, f64)]> = veins.iter().map(Vec::as_slice).collect();
    paint(px, fine, &blade, &veins, &[(12.0, 8.0), (12.2, 4.6), (12.9, 1.5)])
}

/// An oak leaf: long, widest above the middle, with round lobes that do not line up left and right
fn oak(px: u32, fine: bool) -> Canvas {
    const BASE: f64 = 4.4;
    const LENGTH: f64 = 18.2;
    /// Lobes down one side
    const LOBES: f64 = 2.7;
    // A leaf for a heap is drawn wider (see `HEAP_WIDER`), as far as its circle allows
    let widest = if fine { 8.6 } else { 10.3 };
    // Half the leaf's width at `t` (0 at the base, 1 at the tip): a smooth shape, widest at six
    // tenths of the way up, pinched in between the lobes. `shift` moves the lobes along one side.
    let half_width = |t: f64, shift: f64| {
        let smooth = widest * (std::f64::consts::PI * t.powf(1.25)).sin().max(0.0).powf(0.7);
        let lobes = 0.66 + 0.34 * (std::f64::consts::TAU * LOBES * t + shift).cos();
        smooth * lobes
    };
    const STEPS: usize = 44;
    let (right_shift, left_shift) = (0.9, 2.9);
    let mut blade = Path::new();
    blade.move_to(12.0, BASE);
    for i in 1..STEPS {
        let t = i as f64 / STEPS as f64;
        blade.line_to(12.0 + half_width(t, right_shift), BASE + LENGTH * t);
    }
    blade.line_to(12.0, BASE + LENGTH);
    for i in (1..STEPS).rev() {
        let t = i as f64 / STEPS as f64;
        blade.line_to(12.0 - half_width(t, left_shift), BASE + LENGTH * t);
    }
    let mut veins: Vec<Vec<(f64, f64)>> = vec![vec![(12.0, BASE + 0.4), (12.0, BASE + LENGTH - 1.4)]];
    if fine {
        // A short vein into the middle of each lobe
        for (side, shift) in [(1.0, right_shift), (-1.0, left_shift)] {
            for k in 0..4 {
                let t = (k as f64 * std::f64::consts::TAU - shift) / (std::f64::consts::TAU * LOBES);
                if !(0.12..0.9).contains(&t) {
                    continue;
                }
                let reach = half_width(t, shift) * 0.8;
                veins.push(vec![(12.0, BASE + LENGTH * t - reach * 0.55), (12.0 + side * reach, BASE + LENGTH * t)]);
            }
        }
    }
    let veins: Vec<&[(f64, f64)]> = veins.iter().map(Vec::as_slice).collect();
    paint(px, fine, &blade, &veins, &[(12.0, BASE + 0.8), (11.9, 1.3)])
}
