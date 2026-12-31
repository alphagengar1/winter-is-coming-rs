//! New Year: confetti and curled streamers in gold, silver, white and champagne, settling as a thin
//! litter.
//!
//! Source. Built on the finished confetti season (`confetti.rs`): its four pieces, their pictures,
//! motion numbers and litter are reused; the colours change and streamers are made the most common
//! piece. Confetti's motion is ported from canvas-confetti (github.com/catdad/canvas-confetti), ISC
//! License, Copyright (c) 2020, Kiril Vatev.
//!
//! Atlas: confetti's eight pictures, shared; nothing of its own.

use crate::art::{colours, nth, register};
use crate::{confetti, SeasonSpec};
use winter_core::{FallSpec, Landing, LightMode, PieceSpec, Season, WeatherParams};
use winter_render::looks::{PieceLook, PileLook, SeasonLook};
use winter_render::SpriteSink;

// MARK: Numbers

/// How many colours each piece picks from
const TINTS: u8 = 6;

/// Confetti's pieces, with more streamers: they make up two fifths of what falls
static PIECES: [PieceSpec; 4] = [
    PieceSpec { weight: 0.27, tints: TINTS, ..confetti::PIECES[0] },
    PieceSpec { weight: 0.15, tints: TINTS, ..confetti::PIECES[1] },
    PieceSpec { weight: 0.18, tints: TINTS, ..confetti::PIECES[2] },
    PieceSpec { weight: 0.40, tints: TINTS, ..confetti::PIECES[3] },
];

static FALL: FallSpec = FallSpec { pieces: &PIECES, landing: Landing::Pile, area: 3.0, front: 0.4 };

pub static SPEC: SeasonSpec = SeasonSpec {
    season: Season::NewYear,
    fall: Some(&FALL),
    // Confetti's weather
    weather: Some(WeatherParams::new(220.0, 1.0, 12.0, 16.0, 24.0, 1.0)),
    // Confetti's thin litter: 5 points on a window, 10 on the ground
    pile_height: 0.3,
    lights: LightMode::Gala,
    fireflies: false,
};

// MARK: The look

/// Over a dark desktop: bright gold, deep gold, champagne, silver, white and pale gold
const GALA_DARK: [[u8; 3]; 8] =
    colours([[255, 204, 64], [226, 170, 46], [246, 228, 196], [196, 204, 214], [250, 250, 250], [255, 226, 140]]);
/// Over a light desktop: deeper, so silver and white still show on white (white becomes a pale
/// pewter)
const GALA_LIGHT: [[u8; 3]; 8] =
    colours([[214, 156, 18], [180, 124, 14], [196, 164, 112], [128, 138, 152], [160, 164, 172], [218, 172, 60]]);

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
        dark: GALA_DARK,
        light: GALA_LIGHT,
    }
}

pub fn look(sink: &mut dyn SpriteSink) -> Option<SeasonLook> {
    let art = confetti::art();
    let air = register(sink, &art.air);
    let heap = register(sink, &art.heap);
    // Confetti's turning-over speeds
    let rect = falling(nth(air, 0), 1.25);
    let square = falling(nth(air, 1), 1.25);
    let dot = falling(nth(air, 2), 1.25);
    let streamer = falling(nth(air, 3), 1.6);
    let shed = PieceLook { first: air, variants: 3, scale: 3.0, ..rect };
    Some(SeasonLook {
        pieces: [rect, square, dot, streamer],
        shed,
        splash: shed,
        pile: Some(PileLook {
            slots: [nth(heap, 0), nth(heap, 1), nth(heap, 2), nth(heap, 3)],
            variants: 4,
            piece: 9.0,
            squash: 0.6,
            cover: 0.85,
            tints: TINTS,
            dark: GALA_DARK,
            light: GALA_LIGHT,
            // A see-through warm shadow between the pieces
            bed_dark: [92, 72, 40, 120],
            bed_light: [150, 126, 86, 110],
        }),
    })
}
