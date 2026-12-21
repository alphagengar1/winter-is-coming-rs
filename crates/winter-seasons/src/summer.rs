//! Summer: nothing falls. After dark a few fireflies drift over the desktop and blink.
//!
//! The flies themselves are `winter_core::FireflySystem` and are drawn by
//! `winter_render::Frame::fireflies`. This file has the season's numbers, and the picture and the
//! colours the flies are drawn with.

use crate::SeasonSpec;
use winter_core::{LightMode, Season};
use winter_render::looks::{FireflyLook, GlowPart, SeasonLook};
use winter_render::SpriteSink;

pub static SPEC: SeasonSpec =
    SeasonSpec { season: Season::Summer, fall: None, weather: None, pile_height: 0.0, lights: LightMode::Warm, fireflies: true };

/// Nothing falls in summer, so there are no pieces to draw
pub fn look(_sink: &mut dyn SpriteSink) -> Option<SeasonLook> {
    None
}

/// Side of the glow picture in pixels. It adds 24 x 24 = 576 pixels to the atlas.
pub const GLOW_SIDE: u32 = 24;

/// The soft round glow: white, strongest in the middle, fading to nothing at the edge of the
/// circle that touches the sides of its square. Premultiplied, rows top to bottom.
fn glow_picture() -> Vec<u8> {
    let n = GLOW_SIDE as usize;
    let mid = n as f32 * 0.5;
    let mut out = Vec::with_capacity(n * n * 4);
    for row in 0..n {
        for col in 0..n {
            // 0 in the middle, 1 at the edge of the circle
            let d = (col as f32 + 0.5 - mid).hypot(row as f32 + 0.5 - mid) / mid;
            // A bell, cut off smoothly at the edge
            let bell = (-5.5 * d * d).exp();
            let edge = (1.0 - d * d).max(0.0);
            let v = (bell * edge * 255.0).round() as u8;
            out.extend_from_slice(&[v, v, v, v]);
        }
    }
    out
}

/// How summer's fireflies are drawn. Puts the glow picture into the atlas the first time it is
/// called (the same key gives the same slot after that), so call it when summer is first shown,
/// not before. The picture is 24 x 24 pixels.
///
/// Over a dark desktop a fly is warm yellow-green light with a paler hot middle. Over a light
/// desktop it is a small olive-amber body in a soft yellow halo.
// Nothing outside this file uses it until the crate's front page hands it on.
#[allow(dead_code)]
pub fn firefly_look(sink: &mut dyn SpriteSink) -> FireflyLook {
    let glow = sink.atlas_slot("summer.glow", GLOW_SIDE, GLOW_SIDE, &glow_picture());
    FireflyLook {
        glow,
        swell: 0.35,
        dark_glow: GlowPart { scale: 14.0, rgba: [216, 255, 106, 190] },
        dark_core: GlowPart { scale: 4.0, rgba: [244, 255, 190, 255] },
        light_halo: GlowPart { scale: 12.0, rgba: [255, 214, 40, 215] },
        light_body: GlowPart { scale: 4.0, rgba: [112, 98, 14, 255] },
    }
}
