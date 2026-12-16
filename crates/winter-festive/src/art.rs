//! The festive artwork, drawn in code. Ported from `Festive/FestiveArt.swift` and the textures in
//! `Festive/Decorations.swift`.
//!
//! Every function returns a `Canvas` in point coordinates (origin bottom-left). Everything faces
//! right; the drawing code mirrors it. The Swift app drew at 4x; here the art is drawn at
//! [`SCALE`] = 2x, which is the Retina pixel size and a quarter of the memory.

use crate::raster::{Canvas, Path, RoundRect, Rgba};
use winter_core::SeededRng;

/// Pixels per point for every festive texture
pub const SCALE: f64 = 2.0;

pub const RED: Rgba = Rgba::rgb(0.78, 0.12, 0.14);
pub const DARK_RED: Rgba = Rgba::rgb(0.56, 0.07, 0.10);
pub const GOLD: Rgba = Rgba::rgb(0.95, 0.76, 0.28);
pub const WHITE: Rgba = Rgba::rgb(1.0, 1.0, 1.0);
pub const SNOW_SHADE: Rgba = Rgba::rgb(0.80, 0.86, 0.95);
pub const BROWN: Rgba = Rgba::rgb(0.52, 0.34, 0.19);
pub const DARK_BROWN: Rgba = Rgba::rgb(0.33, 0.21, 0.12);
pub const CREAM: Rgba = Rgba::rgb(0.88, 0.80, 0.68);
pub const SKIN: Rgba = Rgba::rgb(0.97, 0.80, 0.68);

fn canvas(w: f64, h: f64) -> Canvas {
    Canvas::new(w, h, SCALE)
}

/// Penguin (18 x 22 pt), facing right, with a red scarf
pub fn penguin() -> Canvas {
    let mut c = canvas(18.0, 22.0);
    let black = Rgba::rgb(0.09, 0.10, 0.13);
    let orange = Rgba::rgb(0.96, 0.58, 0.16);
    c.ellipse(6.5, 1.2, 3.0, 1.1, orange); // feet
    c.ellipse(11.5, 1.2, 3.0, 1.1, orange);
    c.ellipse(9.0, 9.5, 6.4, 8.4, black); // body
    c.ellipse(9.0, 15.5, 4.6, 4.6, black); // head
    c.ellipse(10.2, 8.6, 4.2, 6.6, WHITE); // belly
    c.ellipse(11.2, 15.6, 2.4, 2.6, WHITE); // face
    c.ellipse(12.0, 16.4, 0.75, 0.8, black); // eye
    let mut beak = Path::new();
    beak.move_to(13.2, 15.6).line_to(17.0, 14.8).line_to(13.2, 14.1);
    c.fill(&beak, orange);
    c.ellipse_rot(4.2, 8.5, 1.8, 5.0, black, -0.25); // flipper
    c.line(&[(4.2, 12.4), (13.6, 12.4)], RED, 1.8); // scarf
    c.line(&[(5.2, 12.2), (3.6, 8.6)], DARK_RED, 1.6);
    c
}

/// Reindeer body (32 x 26 pt). Legs are separate so they can gallop. The lead deer has a red nose.
pub fn reindeer(lead: bool) -> Canvas {
    let mut c = canvas(32.0, 26.0);
    c.ellipse(4.4, 13.4, 1.7, 1.3, CREAM); // tail
    c.ellipse(13.5, 12.0, 8.6, 4.6, BROWN); // body
    let mut neck = Path::new();
    neck.move_to(17.5, 9.4).line_to(21.5, 10.5).line_to(27.0, 18.6).line_to(23.2, 21.0).line_to(16.5, 15.6);
    c.fill(&neck, BROWN);
    c.ellipse(13.0, 9.5, 6.2, 1.7, Rgba(0.88, 0.80, 0.68, 0.6)); // pale belly
    c.ellipse_rot(21.5, 14.0, 2.2, 3.4, Rgba(0.88, 0.80, 0.68, 0.45), -0.6); // chest
    // Antlers, behind the head
    c.line(&[(24.6, 21.4), (23.5, 25.3)], CREAM, 0.9);
    c.line(&[(24.1, 23.2), (22.2, 24.3)], CREAM, 0.8);
    c.line(&[(23.8, 24.3), (25.2, 25.5)], CREAM, 0.8);
    c.line(&[(26.0, 21.6), (26.9, 25.1)], CREAM, 0.9);
    c.line(&[(26.5, 23.5), (28.2, 24.5)], CREAM, 0.8);
    c.ellipse_rot(23.4, 21.5, 1.7, 0.85, DARK_BROWN, 0.7); // ear
    c.ellipse_rot(26.2, 19.6, 3.4, 2.4, BROWN, -0.25); // head
    c.ellipse(28.9, 18.7, 1.9, 1.5, Rgba::rgb(0.62, 0.44, 0.28)); // muzzle
    c.ellipse(30.4, 18.7, 1.05, 1.05, if lead { Rgba::rgb(0.93, 0.14, 0.14) } else { DARK_BROWN });
    if lead {
        c.ellipse(30.1, 19.05, 0.35, 0.3, Rgba(1.0, 0.8, 0.8, 0.9));
    }
    c.ellipse(26.7, 20.3, 0.5, 0.55, Rgba::gray(0.08, 1.0)); // eye
    c.line(&[(18.3, 8.0), (19.3, 12.0), (18.9, 16.4)], RED, 1.3); // harness
    c.ellipse(18.4, 8.1, 0.95, 0.95, GOLD); // bell
    c
}

/// One reindeer leg (3 x 9 pt), hinged at the top
pub fn leg() -> Canvas {
    let mut c = canvas(3.0, 9.0);
    c.fill(&RoundRect { x: 0.8, y: 1.0, w: 1.4, h: 8.0, r: 0.7 }, BROWN);
    c.fill(&RoundRect { x: 0.6, y: 0.0, w: 1.8, h: 1.8, r: 0.5 }, DARK_BROWN);
    c
}

/// Sleigh with Santa and his sack (46 x 34 pt)
pub fn sleigh() -> Canvas {
    use crate::raster::Ellipse;
    let mut c = canvas(46.0, 34.0);
    // Sack and Santa first; the sleigh's side is drawn over their lower halves so they sit inside
    c.ellipse(12.4, 16.5, 4.8, 5.4, Rgba::rgb(0.44, 0.31, 0.18));
    c.ellipse(13.2, 21.6, 1.6, 1.0, Rgba::rgb(0.36, 0.25, 0.14));
    c.ellipse(21.0, 15.5, 5.3, 6.1, RED); // coat
    c.line(&[(23.2, 10.5), (23.6, 20.5)], WHITE, 1.3); // fur front
    c.clip(&Ellipse { cx: 21.0, cy: 15.5, rx: 5.3, ry: 6.1, rot: 0.0 }); // belt, clipped to the coat
    c.fill(&RoundRect { x: 14.0, y: 13.2, w: 14.0, h: 1.5, r: 0.0 }, Rgba::gray(0.1, 1.0));
    c.reset_clip();
    c.ellipse(23.5, 13.95, 0.95, 0.95, GOLD); // buckle
    c.line(&[(21.8, 17.6), (29.3, 14.6)], RED, 2.7); // arm reaching for the reins
    c.ellipse(30.1, 14.3, 1.4, 1.4, WHITE); // mitten
    c.ellipse(22.6, 23.2, 3.0, 3.0, SKIN); // head
    c.ellipse(23.5, 21.0, 3.1, 2.7, WHITE); // beard
    c.ellipse(21.0, 20.4, 1.8, 1.6, WHITE);
    c.ellipse(25.4, 22.9, 0.65, 0.6, Rgba::rgb(0.93, 0.6, 0.55)); // nose
    c.ellipse(24.1, 23.9, 0.42, 0.45, Rgba::gray(0.1, 1.0)); // eye
    let mut hat = Path::new(); // hat, tip streaming back
    hat.move_to(19.4, 24.8).quad_to(18.6, 30.4, 14.6, 29.2).quad_to(22.6, 30.6, 25.4, 25.0);
    c.fill(&hat, RED);
    c.line(&[(19.4, 25.3), (25.7, 24.7)], WHITE, 1.8); // brim
    c.ellipse(14.4, 29.3, 1.55, 1.55, WHITE); // pom

    // Runner and struts
    let mut runner = Path::new();
    runner.move_to(5.0, 2.2).line_to(34.0, 2.2).quad_to(41.4, 2.2, 41.4, 9.0).quad_to(41.4, 11.4, 38.8, 10.6);
    c.stroke_path(&runner, GOLD, 1.3);
    c.line(&[(12.0, 2.2), (12.0, 6.6)], GOLD, 1.1);
    c.line(&[(29.0, 2.2), (29.0, 6.6)], GOLD, 1.1);

    // Sleigh body: low front with a curl, high swept back
    let mut body = Path::new();
    body.move_to(7.0, 6.5)
        .line_to(33.0, 6.5)
        .quad_to(40.0, 6.5, 39.5, 14.5)
        .quad_to(38.6, 17.4, 36.2, 15.2)
        .quad_to(35.8, 11.8, 31.0, 11.8)
        .line_to(13.0, 11.8)
        .quad_to(9.2, 12.0, 8.6, 21.0)
        .quad_to(6.3, 23.4, 4.8, 20.2)
        .quad_to(3.6, 10.0, 7.0, 6.5);
    c.fill(&body, RED);
    c.clip(&body);
    c.fill(&RoundRect { x: 0.0, y: 6.0, w: 46.0, h: 2.4, r: 0.0 }, DARK_RED);
    c.reset_clip();
    let mut trim = Path::new(); // trim along the top edge
    trim.move_to(36.2, 15.2).quad_to(35.8, 11.8, 31.0, 11.8).line_to(13.0, 11.8).quad_to(9.2, 12.0, 8.6, 21.0);
    c.stroke_path(&trim, GOLD, 0.8);
    c
}

/// Santa hat (24 x 22 pt)
pub fn hat() -> Canvas {
    let mut c = canvas(24.0, 22.0);
    let mut cone = Path::new();
    cone.move_to(4.2, 6.0).quad_to(5.0, 16.5, 13.0, 19.4).quad_to(20.0, 20.5, 21.4, 12.0).quad_to(15.0, 13.5, 18.8, 6.0);
    c.fill(&cone, RED);
    c.clip(&cone); // soft shade on the far side
    c.ellipse_rot(18.0, 9.0, 5.0, 9.0, Rgba(0.56, 0.07, 0.10, 0.55), 0.5);
    c.reset_clip();
    c.fill(&RoundRect { x: 2.4, y: 2.6, w: 18.4, h: 4.4, r: 2.2 }, SNOW_SHADE); // brim with a cool underside
    c.fill(&RoundRect { x: 2.4, y: 3.5, w: 18.4, h: 4.2, r: 2.1 }, WHITE);
    c.ellipse(21.3, 10.8, 2.5, 2.5, SNOW_SHADE); // pom
    c.ellipse(21.1, 11.2, 2.3, 2.3, WHITE);
    c
}

/// Side of one pixel of the Santa cap and the bubbles (pt): the same as one unit of the Claude pet
/// (see `pet::PT_PER_UNIT`), so they line up with its pixels
pub const PIX: f64 = 3.0;
/// Size of the Santa cap texture (pt): 13 x 7 pixels, the bottom centre on the pet's head
pub const SANTA_CAP: (f64, f64) = (13.0 * PIX, 7.0 * PIX);
/// Side of one pixel of the speech bubbles (pt): finer than the pet, so the marks can be small
pub const BUBBLE_PIX: f64 = 2.0;
/// Size of a status speech bubble (pt), 11 x 10 pixels; its tail is at the bottom left
pub const BUBBLE: (f64, f64) = (11.0 * BUBBLE_PIX, 10.0 * BUBBLE_PIX);
/// Size of a blush mark on the pet's cheek (pt): one pet pixel
pub const BLUSH: (f64, f64) = (PIX, PIX);

/// Warm palette in the spirit of Claude's own colours: clay orange, warm cream and a warm ink.
/// Original art; no shapes are taken from any Anthropic logo or mascot.
const CLAY: Rgba = Rgba::rgb(0.85, 0.47, 0.34);
const SANTA_RED: Rgba = Rgba::rgb(0.89, 0.25, 0.27);
const SANTA_RED_SHADE: Rgba = Rgba::rgb(0.72, 0.16, 0.2);
const HEART: Rgba = Rgba::rgb(0.93, 0.3, 0.42);
const BUBBLE_LINE: Rgba = Rgba::rgb(0.55, 0.5, 0.47);
const SNOW_CREAM: Rgba = Rgba::rgb(0.98, 0.96, 0.92);
const SNOW_CREAM_SHADE: Rgba = Rgba::rgb(0.88, 0.85, 0.80);
const BRICK: Rgba = Rgba::rgb(0.80, 0.30, 0.26);

/// Paint a pixel grid: `rows[0]` is the top row; each char picks a colour from `palette`, '.' is
/// empty
fn pixels(c: &mut Canvas, rows: &[&str], palette: &[(char, Rgba)]) {
    pixels_at(c, rows, PIX, palette);
}

/// [`pixels`] with pixels of side `pix` (pt)
fn pixels_at(c: &mut Canvas, rows: &[&str], pix: f64, palette: &[(char, Rgba)]) {
    let h = rows.len();
    for (r, row) in rows.iter().enumerate() {
        for (col, ch) in row.chars().enumerate() {
            if let Some((_, color)) = palette.iter().find(|(k, _)| *k == ch) {
                let y = (h - 1 - r) as f64 * pix;
                c.fill(&RoundRect { x: col as f64 * pix, y, w: pix, h: pix, r: 0.0 }, *color);
            }
        }
    }
}

/// A pixel Santa cap (13 x 7 pixels) for the Claude pet: a small round cap whose tip flops to the
/// right into a fluffy pompom, a shaded side, and a soft white brim as wide as the pet's head
pub fn santa_cap() -> Canvas {
    let mut c = canvas(SANTA_CAP.0, SANTA_CAP.1);
    #[rustfmt::skip]
    let rows = [
        "..........pp.",
        "........rdpq.",
        ".....rrrrd...",
        "...rrrrrrdd..",
        "..rrrrrrrrd..",
        ".wwwwwwwwwww.",
        "..sssssssss..",
    ];
    pixels(
        &mut c,
        &rows,
        &[('r', SANTA_RED), ('d', SANTA_RED_SHADE), ('p', SNOW_CREAM), ('q', SNOW_CREAM_SHADE), ('w', SNOW_CREAM), ('s', SNOW_CREAM_SHADE)],
    );
    c
}

/// A rosy cheek (one pet pixel), drawn with some see-through so the body shows
pub fn blush() -> Canvas {
    let mut c = canvas(BLUSH.0, BLUSH.1);
    c.fill(&RoundRect { x: 0.0, y: 0.0, w: BLUSH.0, h: BLUSH.1, r: 0.0 }, Rgba(0.98, 0.42, 0.55, 0.9));
    c
}

/// What a status speech bubble says
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BubbleMark {
    /// A permission request or a question waits
    Alert,
    /// A session is done
    Done,
    /// A session stopped with an error
    Error,
    /// Claude is working
    Busy,
}

/// A small round speech bubble (11 x 10 pixels) with a soft outline and a tail at the bottom left
/// that points at the pet. Marks: a heart when done, "!" when something waits, "x" on an error,
/// three dots while working. In its own colours (not tinted).
pub fn bubble(mark: BubbleMark) -> Canvas {
    let mut c = canvas(BUBBLE.0, BUBBLE.1);
    let ink = match mark {
        BubbleMark::Alert => CLAY,
        BubbleMark::Done => HEART,
        BubbleMark::Error => BRICK,
        BubbleMark::Busy => Rgba::rgb(0.55, 0.52, 0.5),
    };
    #[rustfmt::skip]
    let inside: [&str; 5] = match mark {
        BubbleMark::Done => ["wmmwmmw", "mmmmmmm", "wmmmmmw", "wwmmmww", "wwwmwww"],
        BubbleMark::Alert => ["wwwmwww", "wwwmwww", "wwwmwww", "wwwwwww", "wwwmwww"],
        BubbleMark::Error => ["wmwwwmw", "wwmwmww", "wwwmwww", "wwmwmww", "wmwwwmw"],
        BubbleMark::Busy => ["wwwwwww", "wwwwwww", "mwwmwwm", "wwwwwww", "wwwwwww"],
    };
    let mut rows: Vec<String> = vec!["..ooooooo..".into(), ".owwwwwwwo.".into()];
    for r in inside {
        rows.push(format!("ow{r}wo"));
    }
    rows.push(".owwwwwwwo.".into());
    rows.push(".owooooooo.".into());
    rows.push(".oo........".into());
    let rows: Vec<&str> = rows.iter().map(|r| r.as_str()).collect();
    pixels_at(&mut c, &rows, BUBBLE_PIX, &[('w', SNOW_CREAM), ('o', BUBBLE_LINE), ('m', ink)]);
    c
}

/// Christmas light bulb (6 x 9 pt): bright teardrop with a dark cap where it meets the wire.
/// White, so the sprite colour tints it.
pub fn bulb() -> Canvas {
    let mut c = canvas(6.0, 9.0);
    c.ellipse(3.0, 3.4, 2.4, 3.2, WHITE);
    c.ellipse(2.3, 4.2, 0.8, 1.2, WHITE);
    c.fill(&RoundRect { x: 1.9, y: 6.4, w: 2.2, h: 2.2, r: 0.0 }, Rgba::rgb(0.12, 0.25, 0.14));
    c
}

/// The bulb at twice the size, drawn sharp, for when the strand shows a Claude event
pub fn bulb_big() -> Canvas {
    let mut c = canvas(12.0, 18.0);
    c.ellipse(6.0, 6.8, 4.8, 6.4, WHITE);
    c.ellipse(4.6, 8.4, 1.6, 2.4, WHITE);
    c.fill(&RoundRect { x: 3.8, y: 12.8, w: 4.4, h: 4.4, r: 0.6 }, Rgba::rgb(0.12, 0.25, 0.14));
    c
}

/// Soft white glow (16 x 16 pt) that the sprite colour tints, for the light bulbs. The Swift app
/// tinted its warm glow fully to the bulb colour (`colorBlendFactor = 1`); a white glow multiplied
/// by the colour gives the same result.
pub fn light_glow() -> Canvas {
    let mut c = canvas(16.0, 16.0);
    c.radial_gradient(8.0, 8.0, 8.0, &[(0.0, Rgba(1.0, 1.0, 1.0, 0.9)), (0.4, Rgba(1.0, 1.0, 1.0, 0.3)), (1.0, Rgba(1.0, 1.0, 1.0, 0.0))]);
    c
}

/// A white 1 x 1 pt square for wires and reins (tinted by the sprite colour)
pub fn solid() -> Canvas {
    let mut c = canvas(1.0, 1.0);
    c.fill(&RoundRect { x: 0.0, y: 0.0, w: 1.0, h: 1.0, r: 0.0 }, WHITE);
    c
}

/// Side of the frost texture in points
pub const FROST_SIDE: f64 = 64.0;

/// Ice ferns growing out of the bottom-left corner (64 x 64 pt). Pale cores inside thin icy-blue
/// edges, so they read on white windows as well as dark ones.
pub fn frost(rng: &mut SeededRng) -> Canvas {
    // Collect the needles first, then draw every edge before every core so cores stay on top
    /// From, to, width, fade
    type Needle = ((f64, f64), (f64, f64), f64, f64);
    let mut segments: Vec<Needle> = Vec::new();
    #[allow(clippy::too_many_arguments)]
    fn branch(
        segs: &mut Vec<Needle>,
        rng: &mut SeededRng,
        x: f64,
        y: f64,
        angle: f64,
        length: f64,
        width: f64,
        depth: u32,
    ) {
        if depth == 0 || length <= 1.5 {
            return;
        }
        let (ex, ey) = (x + angle.cos() * length, y + angle.sin() * length);
        // Fainter the further it gets from the corner
        segs.push(((x, y), (ex, ey), width, (1.0 - ex.hypot(ey) / 64.0).max(0.0)));
        // Side needles at the crystal angle of 60 degrees, alternating, shrinking toward the tip
        let steps = (length / 3.2) as usize;
        if steps == 0 {
            return;
        }
        for k in 1..steps.max(2) {
            let t = k as f64 / steps as f64;
            let side = if k % 2 == 0 { 1.0 } else { -1.0 };
            let l = length * 0.42 * (1.0 - t * 0.7) * rng.range(0.6, 1.1);
            branch(segs, rng, x + (ex - x) * t, y + (ey - y) * t, angle + side * std::f64::consts::PI / 3.0, l, width * 0.7, depth - 1);
        }
    }
    for k in 0..5 {
        let a = 0.08 + k as f64 * 0.35 + rng.range(-0.08, 0.08);
        let len = rng.range(30.0, 56.0);
        branch(&mut segments, rng, 0.0, 0.0, a, len, 1.1, 3);
    }
    let mut c = canvas(FROST_SIDE, FROST_SIDE);
    // A soft rime right in the corner, faintly blue so it shows on white
    c.radial_gradient(0.0, 0.0, 30.0, &[(0.0, Rgba(0.86, 0.93, 1.0, 0.75)), (1.0, Rgba(0.86, 0.93, 1.0, 0.0))]);
    for pass in 0..2 {
        for &(a, b, w, fade) in &segments {
            let (fade, w) = (fade as f32, w);
            if pass == 0 {
                c.line(&[a, b], Rgba(0.42, 0.60, 0.82, 0.55 * fade + 0.08), w + 0.9);
            } else {
                c.line(&[a, b], Rgba(0.97, 0.99, 1.0, 0.9 * fade + 0.1), w);
            }
        }
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opaque_fraction(c: &Canvas) -> f64 {
        let (w, h) = (c.pixel_width() as usize, c.pixel_height() as usize);
        let mut n = 0;
        for r in 0..h {
            for k in 0..w {
                if c.pixel(k, r)[3] > 0.5 {
                    n += 1;
                }
            }
        }
        n as f64 / (w * h) as f64
    }

    #[test]
    fn every_texture_has_ink_and_expected_size() {
        let cases: [(Canvas, u32, u32); 9] = [
            (light_glow(), 32, 32),
            (solid(), 2, 2),
            (penguin(), 36, 44),
            (reindeer(true), 64, 52),
            (leg(), 6, 18),
            (sleigh(), 92, 68),
            (hat(), 48, 44),
            (bulb(), 12, 18),
            (frost(&mut SeededRng::new(0xF057)), 128, 128),
        ];
        for (c, w, h) in &cases {
            assert_eq!((c.pixel_width(), c.pixel_height()), (*w, *h));
            let any = (0..*h as usize).any(|r| (0..*w as usize).any(|k| c.pixel(k, r)[3] > 0.05));
            assert!(any, "texture {w}x{h} is empty");
        }
    }

    #[test]
    fn penguin_body_is_dark_and_belly_white() {
        let p = penguin();
        // Body centre-left (x=5, y=9.5 pt) is black; belly (x=10.2, y=8.6) is white. Rows count from the top.
        let row = |y: f64| ((22.0 - y) * SCALE) as usize;
        let body = p.pixel((5.0 * SCALE) as usize, row(9.5));
        let belly = p.pixel((10.2 * SCALE) as usize, row(8.6));
        assert!(body[0] < 0.2 && body[3] > 0.99);
        assert!(belly[0] > 0.95);
        assert!(opaque_fraction(&p) > 0.3);
    }

    #[test]
    fn frost_is_heaviest_in_the_corner() {
        let f = frost(&mut SeededRng::new(1));
        let n = f.pixel_height() as usize;
        let corner = f.pixel(1, n - 2)[3];
        let far = f.pixel(n - 2, 1)[3];
        assert!(corner > 0.5 && far < 0.2);
    }
}
