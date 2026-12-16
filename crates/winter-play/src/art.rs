//! Snowball and snowman art, drawn in code into RGBA8 buffers.
//!
//! Port of `makeSnowballTexture`, `makeSpeckTexture` (Render/TextureFactory.swift) and the shapes in
//! `SnowballController.makeSnowman`. Every buffer has rows from top to bottom and premultiplied alpha.
//! The art is drawn once and registered once with the atlas.

use winter_core::SeededRng;

/// Side of the ball body and speck textures in pixels (same as the Swift app)
pub const BALL_PX: usize = 128;
/// Side of the snowman decor textures in pixels
pub const DECOR_PX: usize = 160;
/// The head decor quad covers [-HEAD_SPAN/2, HEAD_SPAN/2] head radii on each axis, centred on the head
pub const HEAD_SPAN: f64 = 3.2;
/// The body decor quad covers [-BODY_SPAN/2, BODY_SPAN/2] body radii on each axis, centred on the body
pub const BODY_SPAN: f64 = 3.6;

/// A square premultiplied RGBA8 canvas with y-up drawing coordinates in pixels (origin bottom-left),
/// like a CGContext.
pub struct Canvas {
    pub size: usize,
    pub px: Vec<u8>,
}

impl Canvas {
    pub fn new(size: usize) -> Self {
        Self { size, px: vec![0; size * size * 4] }
    }

    /// Blend straight-alpha colour `rgb` with coverage-weighted alpha `a` over pixel (col, row-from-top)
    fn blend(&mut self, col: usize, row: usize, rgb: [f64; 3], a: f64) {
        if a <= 0.0 {
            return;
        }
        let a = a.min(1.0);
        let i = (row * self.size + col) * 4;
        #[allow(clippy::needless_range_loop)]
        for k in 0..3 {
            let dst = self.px[i + k] as f64 / 255.0;
            self.px[i + k] = ((rgb[k] * a + dst * (1.0 - a)) * 255.0).round() as u8;
        }
        let da = self.px[i + 3] as f64 / 255.0;
        self.px[i + 3] = ((a + da * (1.0 - a)) * 255.0).round() as u8;
    }

    /// Fill a shape given by an inside test on y-up pixel coordinates, with 4x4 supersampling.
    /// `colour(x, y)` gives straight RGBA at a point inside the shape.
    pub fn fill(&mut self, inside: impl Fn(f64, f64) -> bool, colour: impl Fn(f64, f64) -> [f64; 4]) {
        let s = self.size;
        for row in 0..s {
            for col in 0..s {
                let mut hits = 0u32;
                for sy in 0..4 {
                    for sx in 0..4 {
                        let x = col as f64 + (sx as f64 + 0.5) / 4.0;
                        let y = (s - 1 - row) as f64 + (sy as f64 + 0.5) / 4.0;
                        if inside(x, y) {
                            hits += 1;
                        }
                    }
                }
                if hits == 0 {
                    continue;
                }
                let cx = col as f64 + 0.5;
                let cy = (s - 1 - row) as f64 + 0.5;
                let c = colour(cx, cy);
                self.blend(col, row, [c[0], c[1], c[2]], c[3] * hits as f64 / 16.0);
            }
        }
    }
}

fn in_ellipse(x: f64, y: f64, rx: f64, ry: f64, w: f64, h: f64) -> bool {
    let (cx, cy) = (rx + w / 2.0, ry + h / 2.0);
    let (dx, dy) = ((x - cx) / (w / 2.0), (y - cy) / (h / 2.0));
    dx * dx + dy * dy <= 1.0
}

fn lerp3(a: [f64; 3], b: [f64; 3], t: f64) -> [f64; 3] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

/// Parameter t of a CoreGraphics two-circle radial gradient at point p: the largest t >= 0 with
/// |p - (c0 + t (c1 - c0))| = r0 + t (r1 - r0). Here r0 = 0.
fn radial_t(p: (f64, f64), c0: (f64, f64), c1: (f64, f64), r1: f64) -> f64 {
    let (dx, dy) = (c1.0 - c0.0, c1.1 - c0.1);
    let (px, py) = (p.0 - c0.0, p.1 - c0.1);
    // (px - t dx)² + (py - t dy)² = t² r1²
    let a = dx * dx + dy * dy - r1 * r1;
    let b = -2.0 * (px * dx + py * dy);
    let c = px * px + py * py;
    if a.abs() < 1e-12 {
        return if b.abs() < 1e-12 { 0.0 } else { (-c / b).max(0.0) };
    }
    let disc = (b * b - 4.0 * a * c).max(0.0).sqrt();
    let t1 = (-b + disc) / (2.0 * a);
    let t2 = (-b - disc) / (2.0 * a);
    t1.max(t2).max(0.0)
}

/// Snowball body: lit from the top-left, bluish shade at the bottom-right. This part never rotates.
pub fn snowball_body() -> Canvas {
    let s = BALL_PX as f64;
    let mut cv = Canvas::new(BALL_PX);
    let stops: [(f64, [f64; 3]); 3] = [
        (0.0, [1.00, 1.00, 1.00]),
        (0.55, [0.94, 0.96, 1.00]),
        (1.0, [0.68, 0.75, 0.88]),
    ];
    let c0 = (s * 0.38, s * 0.64);
    let c1 = (s * 0.5, s * 0.5);
    let r1 = s * 0.55;
    cv.fill(
        |x, y| in_ellipse(x, y, 1.0, 1.0, s - 2.0, s - 2.0),
        |x, y| {
            let t = radial_t((x, y), c0, c1, r1).min(1.0); // drawsAfterEndLocation
            let rgb = if t <= stops[1].0 {
                lerp3(stops[0].1, stops[1].1, t / stops[1].0)
            } else {
                lerp3(stops[1].1, stops[2].1, (t - stops[1].0) / (1.0 - stops[1].0))
            };
            [rgb[0], rgb[1], rgb[2], 1.0]
        },
    );
    cv
}

/// Little grey-blue specks on top of the body. This layer rotates so the ball is seen to roll.
pub fn snowball_specks(seed: u64) -> Canvas {
    let s = BALL_PX as f64;
    let mut cv = Canvas::new(BALL_PX);
    let mut rng = SeededRng::new(seed);
    for _ in 0..30 {
        let d = rng.range(3.0, 8.0);
        let a = rng.range(0.25, 0.55);
        let x = rng.range(6.0, s - 14.0);
        let y = rng.range(6.0, s - 14.0);
        cv.fill(
            |px, py| in_ellipse(px, py, 6.0, 6.0, s - 12.0, s - 12.0) && in_ellipse(px, py, x, y, d, d),
            |_, _| [0.66, 0.73, 0.87, a],
        );
    }
    cv
}

fn in_circle(x: f64, y: f64, cx: f64, cy: f64, r: f64) -> bool {
    (x - cx) * (x - cx) + (y - cy) * (y - cy) <= r * r
}

fn in_triangle(x: f64, y: f64, a: (f64, f64), b: (f64, f64), c: (f64, f64)) -> bool {
    let e = |p: (f64, f64), q: (f64, f64)| (q.0 - p.0) * (y - p.1) - (q.1 - p.1) * (x - p.0);
    let (d1, d2, d3) = (e(a, b), e(b, c), e(c, a));
    (d1 >= 0.0 && d2 >= 0.0 && d3 >= 0.0) || (d1 <= 0.0 && d2 <= 0.0 && d3 <= 0.0)
}

/// Rounded rectangle (x, y, w, h, corner) rotated by `rot` around the origin
fn in_round_rect(px: f64, py: f64, r: (f64, f64, f64, f64), corner: f64, rot: f64) -> bool {
    let (c, s) = (rot.cos(), rot.sin());
    // Undo the rotation
    let x = px * c + py * s;
    let y = -px * s + py * c;
    let (rx, ry, w, h) = r;
    if x < rx || x > rx + w || y < ry || y > ry + h {
        return false;
    }
    let cx = x.clamp(rx + corner, rx + w - corner);
    let cy = y.clamp(ry + corner, ry + h - corner);
    in_circle(x, y, cx, cy, corner)
}

fn in_segment(x: f64, y: f64, a: (f64, f64), b: (f64, f64), half_w: f64) -> bool {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let t = (((x - a.0) * dx + (y - a.1) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
    in_circle(x, y, a.0 + t * dx, a.1 + t * dy, half_w)
}

const INK: [f64; 4] = [0.08, 0.08, 0.08, 1.0];
const MOUTH: [f64; 4] = [0.1, 0.1, 0.1, 1.0];
const CARROT: [f64; 4] = [0.96, 0.52, 0.13, 1.0];
const RED: [f64; 4] = [0.82, 0.16, 0.18, 1.0];
const BROWN: [f64; 4] = [0.42, 0.28, 0.16, 1.0];

/// Map a pixel coordinate to ball-radius units for a decor canvas that spans `span` radii
fn to_local(x: f64, y: f64, span: f64) -> (f64, f64) {
    let k = span / DECOR_PX as f64;
    (x * k - span / 2.0, y * k - span / 2.0)
}

/// Snowman head decor: eyes, carrot nose, coal mouth, red scarf and its tail. Units are head radii (R = 1).
pub fn snowman_head() -> Canvas {
    let mut cv = Canvas::new(DECOR_PX);
    let sp = HEAD_SPAN;
    for sx in [-1.0, 1.0] {
        cv.fill(|x, y| { let (u, v) = to_local(x, y, sp); in_circle(u, v, sx * 0.3, 0.22, 0.09) }, |_, _| INK);
    }
    cv.fill(
        |x, y| { let (u, v) = to_local(x, y, sp); in_triangle(u, v, (0.02, 0.06), (0.75, -0.04), (0.02, -0.12)) },
        |_, _| CARROT,
    );
    for k in 0..5 {
        let a = std::f64::consts::PI * (1.2 + 0.15 * k as f64);
        let (cx, cy) = (a.cos() * 0.42, a.sin() * 0.42 - 0.05);
        cv.fill(|x, y| { let (u, v) = to_local(x, y, sp); in_circle(u, v, cx, cy, 0.05) }, |_, _| MOUTH);
    }
    cv.fill(
        |x, y| { let (u, v) = to_local(x, y, sp); in_round_rect(u, v, (-0.85, -0.98, 1.7, 0.3), 0.12, 0.0) },
        |_, _| RED,
    );
    cv.fill(
        |x, y| { let (u, v) = to_local(x, y, sp); in_round_rect(u, v, (0.3, -1.55, 0.28, 0.7), 0.08, -0.15) },
        |_, _| RED,
    );
    cv
}

/// Snowman body decor: three coal buttons and two stick arms. Units are body radii (B = 1).
pub fn snowman_body() -> Canvas {
    let mut cv = Canvas::new(DECOR_PX);
    let sp = BODY_SPAN;
    for k in 0..3 {
        let cy = 0.35 - 0.33 * k as f64;
        cv.fill(|x, y| { let (u, v) = to_local(x, y, sp); in_circle(u, v, 0.0, cy, 0.07) }, |_, _| INK);
    }
    let hw = 0.09 / 2.0;
    for sx in [-1.0, 1.0] {
        cv.fill(
            |x, y| {
                let (u, v) = to_local(x, y, sp);
                in_segment(u, v, (sx * 0.85, 0.15), (sx * 1.75, 0.65), hw)
                    || in_segment(u, v, (sx * 1.4, 0.45), (sx * 1.55, 0.85), hw)
            },
            |_, _| BROWN,
        );
    }
    cv
}

#[cfg(test)]
mod tests {
    use super::*;

    fn alpha_at(cv: &Canvas, col: usize, row: usize) -> u8 {
        cv.px[(row * cv.size + col) * 4 + 3]
    }

    #[test]
    fn body_is_a_disc_lit_top_left() {
        let cv = snowball_body();
        assert_eq!(alpha_at(&cv, 0, 0), 0);
        assert_eq!(alpha_at(&cv, 64, 64), 255);
        let lum = |col: usize, row: usize| cv.px[(row * 128 + col) * 4] as u32;
        // top-left (row small = top) brighter than bottom-right
        assert!(lum(45, 45) > lum(95, 95));
    }

    #[test]
    fn premultiplied_rgb_never_exceeds_alpha() {
        for cv in [snowball_body(), snowball_specks(7), snowman_head(), snowman_body()] {
            for p in cv.px.chunks(4) {
                assert!(p[0] <= p[3] && p[1] <= p[3] && p[2] <= p[3]);
            }
        }
    }

    #[test]
    fn decor_has_content() {
        let head = snowman_head();
        assert!(head.px.chunks(4).filter(|p| p[3] > 0).count() > 500);
        // Carrot points right: centre-right of the head is orange
        let (u, v) = (0.4, -0.03);
        let col = ((u + HEAD_SPAN / 2.0) / HEAD_SPAN * DECOR_PX as f64) as usize;
        let row = DECOR_PX - 1 - ((v + HEAD_SPAN / 2.0) / HEAD_SPAN * DECOR_PX as f64) as usize;
        let i = (row * DECOR_PX + col) * 4;
        assert!(head.px[i] > 200 && head.px[i + 2] < 80, "{:?}", &head.px[i..i + 4]);
        assert!(snowman_body().px.chunks(4).filter(|p| p[3] > 0).count() > 300);
    }
}
