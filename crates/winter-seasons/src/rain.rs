//! Rain: fast thin streaks slanted by the wind, and small splashes where they land. Nothing piles.
//!
//! Source of the numbers (ported, converted to this engine's units, nothing copied):
//! - The streaks (fall speed, length, width, how see-through, slant by the wind): the "Desktop
//!   Weather" mod for Windhawk (file desktop-snowfall.wh.cpp in ramensoftware/windhawk-mods),
//!   MIT by that repository's rule for mods that name no licence.
//!   Copyright (c) mikybuilds (Windhawk Desktop Weather mod).
//! - The splash droplets' arc (thrown up and out to both sides, pulled back down, gone when they
//!   come back to the surface): auranym/js-rain, MIT License, Copyright (c) 2024 auranym. The
//!   droplets themselves are made by `PowderSystem::emit_splash` in winter-core.
//!
//! Two pictures, drawn here in code: a thin streak with soft ends, and a round droplet. Both are
//! pale grey so the look's colours tint them. Together they add 164 atlas pixels.

use std::sync::OnceLock;

use crate::art::{colours, register, Picture};
use crate::SeasonSpec;
use winter_core::{FallSpec, Landing, LightMode, PieceSpec, Season, WeatherParams};
use winter_festive::raster::{Canvas, Path, Rgba};
use winter_render::looks::{PieceLook, SeasonLook};
use winter_render::SpriteSink;

// MARK: Numbers

/// One kind of drop. Rain does not weave, spin or rock: it falls straight along the wind.
static DROPS: [PieceSpec; 1] = [PieceSpec {
    weight: 1.0,
    // Half the drawn width, far to near. With the look's `scale` of 2 a streak is drawn 2.2 to
    // 3.2 pixels wide, which shows as a line about 1 to 1.5 pixels thick (Windhawk: 0.9 to 1.5).
    radius: [0.55, 0.8],
    // Fairly see-through, far drops the most (Windhawk: 0.25 to 0.55)
    alpha: [0.25, 0.55],
    // Falling speed, far to near, in pixels a second (Windhawk: 850 to 1300). A drop crosses a
    // 900 pixel screen in under a second.
    terminal: [850.0, 1300.0],
    // How fast a drop takes up a change in the wind: quick, so a gust tilts the streaks at once,
    // but not instant, so the slant swings smoothly
    response: 8.0,
    // No weave from side to side
    sway: [0.0, 0.0],
    sway_freq: [0.0, 0.0],
    lift: 0.0,
    // No turning: the picture is pointed along the motion by the look instead
    spin: [0.0, 0.0],
    rock: 0.0,
    variants: 1,
    // Three shades of blue-grey, so the rain is not one flat colour
    tints: 3,
}];

static FALL: FallSpec = FallSpec {
    pieces: &DROPS,
    // A drop that reaches a window top, the Dock or the ground is gone, and throws up a splash
    landing: Landing::Splash,
    // Unused: nothing piles
    area: 0.0,
    // A third of the far drops pass in front of windows instead of landing on them, so the air in
    // front of a window is not empty
    front: 0.35,
};

pub static SPEC: SeasonSpec = SeasonSpec {
    season: Season::Rain,
    fall: Some(&FALL),
    // In order: about 320 drops in the air over a bare 1440 x 900 screen at the middle setting
    // (Windhawk draws 220 at full strength on a larger screen; more are needed here because far
    // drops are faint); the fall speeds above as written; a steady wind of 160 px/s, which slants
    // near streaks about 8 degrees and far ones about 4 (Windhawk: sideways speed is three times
    // its wind setting); small swirls of 15 px/s so the slant is not ruler-straight everywhere;
    // gusts of up to 70 px/s that lean the rain further now and then; and piling, which is
    // ignored because a splash adds nothing.
    weather: Some(WeatherParams::new(370.0, 1.0, 160.0, 15.0, 70.0, 1.0)),
    // No pile at all
    pile_height: 0.0,
    lights: LightMode::Warm,
    fireflies: false,
};

// MARK: The look

// Streak colours over a dark desktop: pale blue-greys
const STREAK_DARK: [[u8; 3]; 8] = colours([[176, 196, 220], [156, 178, 206], [196, 210, 228]]);
// Over a light desktop: darker slate-blues, so the streaks still show
const STREAK_LIGHT: [[u8; 3]; 8] = colours([[74, 98, 132], [62, 86, 120], [88, 110, 140]]);
// Droplets: a little paler than the streaks, as light catches them
const DROPLET_DARK: [[u8; 3]; 8] = colours([[200, 216, 234], [184, 202, 224], [216, 226, 238]]);
const DROPLET_LIGHT: [[u8; 3]; 8] = colours([[70, 94, 128], [58, 82, 116], [84, 106, 136]]);

/// The pictures and how they are drawn. Drawn once and kept; asking again only looks two names up.
pub fn look(sink: &mut dyn SpriteSink) -> Option<SeasonLook> {
    let art = ART.get_or_init(Art::draw);
    let streak_slot = register(sink, std::slice::from_ref(&art.streak));
    let droplet_slot = register(sink, std::slice::from_ref(&art.droplet));
    let streak = PieceLook {
        first: streak_slot,
        variants: 1,
        // Drawn twice the drop's radius wide (see `radius` above)
        scale: 2.0,
        // Its length at rest is three times its width (7 to 10 pixels) ...
        aspect: 3.0,
        flip: 0.0,
        // ... pointed along the way it moves, so the wind slants it ...
        align: true,
        // ... and made longer by its speed: 0.009 pixels for each pixel a second, so a streak is
        // about 14 pixels long far away and 22 close up (Windhawk: 14 to 24)
        stretch: 0.009,
        additive: false,
        tints: 3,
        dark: STREAK_DARK,
        light: STREAK_LIGHT,
    };
    let splash = PieceLook {
        first: droplet_slot,
        // A droplet (radius 0.6 to 1.1 from `emit_splash`) is drawn 2 to 3.5 pixels across
        scale: 1.6,
        aspect: 1.0,
        // A droplet is round and keeps its picture upright
        align: false,
        stretch: 0.0,
        dark: DROPLET_DARK,
        light: DROPLET_LIGHT,
        ..streak
    };
    Some(SeasonLook {
        // Only one kind of drop; the other places are filled so a stray kind still draws a streak
        pieces: [streak; 4],
        // Nothing piles, so nothing is ever shaken off; the droplet fills the place
        shed: splash,
        splash,
        pile: None,
    })
}

// MARK: The pictures

struct Art {
    streak: Picture,
    droplet: Picture,
}

static ART: OnceLock<Art> = OnceLock::new();

impl Art {
    fn draw() -> Art {
        Art { streak: Picture::from_canvas("rain.streak", &streak()), droplet: Picture::from_canvas("rain.droplet", &droplet()) }
    }
}

/// A streak 4 pixels wide and 32 long, pointing up: a soft edge each side of a solid middle line,
/// and both ends tapering to a point, so a stretched streak has no blunt corners
fn streak() -> Canvas {
    const W: f64 = 4.0;
    const H: f64 = 32.0;
    let mut cv = Canvas::new(W, H, 1.0);
    // The soft outer part: a long thin diamond with its sides drawn in
    let mut outer = Path::new();
    outer.move_to(W / 2.0, 0.5);
    outer.line_to(W - 0.6, 7.0);
    outer.line_to(W - 0.6, H - 7.0);
    outer.line_to(W / 2.0, H - 0.5);
    outer.line_to(0.6, H - 7.0);
    outer.line_to(0.6, 7.0);
    cv.fill(&outer, Rgba::gray(0.95, 0.45));
    // The solid middle line, a little shorter
    cv.line(&[(W / 2.0, 4.0), (W / 2.0, H - 4.0)], Rgba::gray(1.0, 1.0), 1.2);
    cv
}

/// A round droplet 6 pixels across, solid in the middle and soft at its edge
fn droplet() -> Canvas {
    let mut cv = Canvas::new(6.0, 6.0, 1.0);
    cv.ellipse(3.0, 3.0, 2.8, 2.8, Rgba::gray(0.95, 0.5));
    cv.ellipse(3.0, 3.0, 1.8, 1.8, Rgba::gray(1.0, 1.0));
    cv
}
