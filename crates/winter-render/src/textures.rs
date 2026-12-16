//! Procedural snow art, ported from `TextureFactory.swift` and the trail art in `FestiveArt.swift`.
//!
//! A tiny software rasterizer draws each texture once at startup into premultiplied RGBA8, in the
//! same pixel sizes as the Swift app. Coordinates here are y up (like a CGContext); rows come out top
//! to bottom. Nothing is a plain radial disc: specks are off-round grains, tufts and large flakes are
//! lumpy aggregates, crystals are six-armed dendrites.

#![allow(clippy::approx_constant)] // 3.14 and 6.28 are the Swift app's literal random ranges

use crate::atlas::{builtin, Atlas};
use winter_core::{FlakeSystem, PowderSystem, SeededRng};

/// How much bigger the sprite is than the flake's nominal diameter, per kind (texture padding)
pub const SPRITE_SCALE: [f32; 4] = [2.0, 1.45, 1.25, 1.2];
/// Swift seeds its texture generator with this
pub const SEED: u64 = 0x5EED;

/// A square premultiplied RGBA canvas, y up.
pub struct Canvas {
    pub size: usize,
    px: Vec<[f32; 4]>,
}

impl Canvas {
    pub fn new(size: usize) -> Self {
        Self { size, px: vec![[0.0; 4]; size * size] }
    }

    /// Source-over one straight-alpha colour at pixel (col, y-up row)
    #[inline]
    fn blend(&mut self, col: usize, row_up: usize, rgb: [f32; 3], a: f32) {
        if a <= 0.0 {
            return;
        }
        let a = a.min(1.0);
        let p = &mut self.px[(self.size - 1 - row_up) * self.size + col];
        for i in 0..3 {
            p[i] = rgb[i] * a + p[i] * (1.0 - a);
        }
        p[3] = a + p[3] * (1.0 - a);
    }

    /// Calls `f(x, y)` at each pixel centre (y up) and blends the colour it returns
    fn shade(&mut self, mut f: impl FnMut(f32, f32) -> Option<([f32; 3], f32)>) {
        for r in 0..self.size {
            for c in 0..self.size {
                if let Some((rgb, a)) = f(c as f32 + 0.5, r as f32 + 0.5) {
                    self.blend(c, r, rgb, a);
                }
            }
        }
    }

    /// Radial gradient over a rotated ellipse; nothing is drawn outside it (CG without extend options).
    /// `stops` are (location, straight rgb, alpha), sorted by location.
    pub fn radial(&mut self, cx: f32, cy: f32, rx: f32, ry: f32, angle: f32, stops: &[(f32, [f32; 3], f32)]) {
        let (sn, cs) = angle.sin_cos();
        self.shade(|x, y| {
            let (dx, dy) = (x - cx, y - cy);
            let u = (dx * cs + dy * sn) / rx;
            let v = (-dx * sn + dy * cs) / ry;
            let t = (u * u + v * v).sqrt();
            if t > 1.0 {
                return None;
            }
            Some(gradient(stops, t))
        });
    }

    /// Soft-edged elliptical white grain: solid through most of its body, then a short fade
    pub fn grain(&mut self, x: f32, y: f32, rx: f32, ry: f32, angle: f32, alpha: f32) {
        const W: [f32; 3] = [1.0; 3];
        self.radial(x, y, rx, ry, angle, &[(0.0, W, alpha), (0.55, W, alpha * 0.92), (1.0, W, 0.0)]);
    }

    /// Round-capped strokes, unioned (overlaps do not double up), in one straight colour
    pub fn strokes(&mut self, segs: &[(f32, f32, f32, f32, f32)], rgb: [f32; 3], alpha: f32) {
        self.shade(|x, y| {
            let mut cov = 0.0f32;
            for &(x0, y0, x1, y1, w) in segs {
                let d = seg_dist(x, y, x0, y0, x1, y1);
                cov = cov.max((w * 0.5 - d + 0.5).clamp(0.0, 1.0));
            }
            (cov > 0.0).then_some((rgb, alpha * cov))
        });
    }

    /// Even-odd polygon fill, 4x4 supersampled; `color(x, y)` gives the straight colour at a point
    pub fn polygon(&mut self, pts: &[(f32, f32)], mut color: impl FnMut(f32, f32) -> ([f32; 3], f32)) {
        self.shade(|x, y| {
            let mut hits = 0;
            for sy in 0..4 {
                for sx in 0..4 {
                    let px = x - 0.5 + (sx as f32 + 0.5) / 4.0;
                    let py = y - 0.5 + (sy as f32 + 0.5) / 4.0;
                    if inside(pts, px, py) {
                        hits += 1;
                    }
                }
            }
            if hits == 0 {
                return None;
            }
            let (rgb, a) = color(x, y);
            Some((rgb, a * hits as f32 / 16.0))
        });
    }

    /// Premultiplied RGBA8, rows top to bottom
    pub fn to_rgba8(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.px.len() * 4);
        for p in &self.px {
            for v in p {
                out.push((v.clamp(0.0, 1.0) * 255.0).round() as u8);
            }
        }
        out
    }
}

fn gradient(stops: &[(f32, [f32; 3], f32)], t: f32) -> ([f32; 3], f32) {
    let mut prev = stops[0];
    for &s in stops {
        if t <= s.0 {
            let span = (s.0 - prev.0).max(1e-6);
            let k = ((t - prev.0) / span).clamp(0.0, 1.0);
            let rgb = std::array::from_fn(|i| prev.1[i] + (s.1[i] - prev.1[i]) * k);
            return (rgb, prev.2 + (s.2 - prev.2) * k);
        }
        prev = s;
    }
    (prev.1, prev.2)
}

fn seg_dist(x: f32, y: f32, x0: f32, y0: f32, x1: f32, y1: f32) -> f32 {
    let (dx, dy) = (x1 - x0, y1 - y0);
    let len2 = dx * dx + dy * dy;
    let t = if len2 > 0.0 { (((x - x0) * dx + (y - y0) * dy) / len2).clamp(0.0, 1.0) } else { 0.0 };
    let (px, py) = (x0 + dx * t - x, y0 + dy * t - y);
    (px * px + py * py).sqrt()
}

fn inside(pts: &[(f32, f32)], x: f32, y: f32) -> bool {
    let mut odd = false;
    let n = pts.len();
    for i in 0..n {
        let (a, b) = (pts[i], pts[(i + 1) % n]);
        if (a.1 > y) != (b.1 > y) && x < a.0 + (y - a.1) / (b.1 - a.1) * (b.0 - a.0) {
            odd = !odd;
        }
    }
    odd
}

fn r(rng: &mut SeededRng, a: f64, b: f64) -> f32 {
    rng.range(a, b) as f32
}

/// Several grains stuck together off-centre: reads as a clump of crystals, not a ball
fn aggregate(cv: &mut Canvas, grains: usize, reach: f32, gs: (f64, f64), rng: &mut SeededRng) {
    let s = cv.size as f32;
    let c = s / 2.0;
    for g in 0..grains {
        let a = r(rng, 0.0, 6.28);
        let d = if g == 0 { 0.0 } else { s * reach * r(rng, 0.35, 1.0) };
        let rad = s * r(rng, gs.0, gs.1);
        let ry = rad * r(rng, 0.6, 0.95);
        let ang = r(rng, 0.0, 3.14);
        let alpha = r(rng, 0.6, 0.95);
        cv.grain(c + a.cos() * d, c + a.sin() * d, rad, ry, ang, alpha);
    }
}

pub fn speck(v: usize, rng: &mut SeededRng) -> Canvas {
    let mut cv = Canvas::new(24);
    let s = 24.0f32;
    let c = s / 2.0;
    let ry = s * r(rng, 0.19, 0.27);
    let ang = r(rng, 0.0, 3.14);
    cv.grain(c, c, s * 0.30, ry, ang, 1.0);
    if v > 0 {
        let a = r(rng, 0.0, 6.28);
        cv.grain(c + a.cos() * s * 0.17, c + a.sin() * s * 0.17, s * 0.15, s * 0.12, a, 0.8);
    }
    cv
}

pub fn tuft(v: usize, rng: &mut SeededRng) -> Canvas {
    let mut cv = Canvas::new(40);
    aggregate(&mut cv, 4 + v % 3, 0.20, (0.15, 0.24), rng);
    cv
}

pub fn large(v: usize, rng: &mut SeededRng) -> Canvas {
    let mut cv = Canvas::new(56);
    aggregate(&mut cv, 8 + v * 2, 0.27, (0.10, 0.19), rng);
    cv
}

/// Six-armed dendrite with side branches. Thin strokes, no glow.
pub fn crystal(v: usize, rng: &mut SeededRng) -> Canvas {
    let mut cv = Canvas::new(72);
    let s = 72.0f32;
    let c = s / 2.0;
    let arm = s * 0.42;
    let b1 = r(rng, 0.38, 0.5);
    let b2 = r(rng, 0.62, 0.76);
    let l1 = arm * r(rng, 0.26, 0.36);
    let l2 = arm * r(rng, 0.14, 0.22);
    let mut segs = Vec::with_capacity(48);
    for k in 0..6 {
        // CG rotates the local +y axis by k·60°
        let (sn, cs) = (k as f32 * std::f32::consts::PI / 3.0).sin_cos();
        let tf = |x: f32, y: f32| (c + x * cs - y * sn, c + x * sn + y * cs);
        let mut seg = |a: (f32, f32), b: (f32, f32), w: f32| {
            let (p, q) = (tf(a.0, a.1), tf(b.0, b.1));
            segs.push((p.0, p.1, q.0, q.1, w));
        };
        seg((0.0, 0.0), (0.0, arm), s * 0.05);
        for (at, len) in [(b1, l1), (b2, l2)] {
            for side in [-1.0f32, 1.0] {
                seg((0.0, arm * at), (side * len * 0.866, arm * at + len * 0.5), s * 0.038);
            }
        }
        if v == 2 {
            seg((-s * 0.035, arm * 0.93), (s * 0.035, arm * 0.93), s * 0.038);
        }
    }
    cv.strokes(&segs, [1.0; 3], 0.95);
    cv.grain(c, c, s * 0.09, s * 0.09, 0.0, 0.9);
    cv
}

/// An angular lump of packed snow, lit from above
pub fn fragment(rng: &mut SeededRng) -> Canvas {
    let mut cv = Canvas::new(32);
    let s = 32.0f32;
    let c = s / 2.0;
    let n = 7;
    let pts: Vec<(f32, f32)> = (0..n)
        .map(|k| {
            let a = k as f32 / n as f32 * std::f32::consts::TAU + r(rng, -0.25, 0.25);
            let rad = s * 0.40 * r(rng, 0.62, 1.0);
            (c + a.cos() * rad, c + a.sin() * rad)
        })
        .collect();
    cv.polygon(&pts, |_, y| {
        let t = 1.0 - (y / s).clamp(0.0, 1.0);
        ([1.0 - 0.20 * t, 1.0 - 0.14 * t, 1.0 - 0.04 * t], 1.0)
    });
    cv
}

/// Four-pointed golden star (cursor trail)
pub fn sparkle() -> Canvas {
    let mut cv = Canvas::new(48);
    let s = 48.0f32;
    let c = s / 2.0;
    for (long, short) in [(s * 0.46, s * 0.07), (s * 0.07, s * 0.46)] {
        let corners = [(c - long, c), (c, c + short), (c + long, c), (c, c - short)];
        let mut pts = Vec::with_capacity(64);
        for i in 0..4 {
            let (p0, p2) = (corners[i], corners[(i + 1) % 4]);
            for k in 0..16 {
                let t = k as f32 / 16.0;
                let u = 1.0 - t;
                // quadratic with the control point at the centre
                pts.push((u * u * p0.0 + 2.0 * u * t * c + t * t * p2.0, u * u * p0.1 + 2.0 * u * t * c + t * t * p2.1));
            }
        }
        cv.polygon(&pts, |_, _| ([1.0, 0.84, 0.38], 1.0));
    }
    let core = s * 0.08;
    let rad: Vec<(f32, f32)> = (0..32)
        .map(|k| {
            let a = k as f32 / 32.0 * std::f32::consts::TAU;
            (c + a.cos() * core, c + a.sin() * core)
        })
        .collect();
    cv.polygon(&rad, |_, _| ([1.0, 0.97, 0.85], 1.0));
    cv
}

/// Soft warm glow (cursor trail)
pub fn glow() -> Canvas {
    let mut cv = Canvas::new(48);
    cv.radial(24.0, 24.0, 24.0, 24.0, 0.0, &[
        (0.0, [1.0, 0.9, 0.6], 0.9),
        (0.4, [1.0, 0.82, 0.4], 0.3),
        (1.0, [1.0, 0.8, 0.35], 0.0),
    ]);
    cv
}

/// Draw every built-in texture into the atlas, in [`builtin`] slot order. Call once per atlas.
pub fn register_builtin(atlas: &mut Atlas) {
    let mut rng = SeededRng::new(SEED);
    let add = |atlas: &mut Atlas, key: String, cv: Canvas| {
        atlas.insert(&key, cv.size as u32, cv.size as u32, &cv.to_rgba8());
    };
    let n = FlakeSystem::VARIANT_COUNTS;
    for v in 0..n[0] as usize {
        add(atlas, format!("snow.speck{v}"), speck(v, &mut rng));
    }
    for v in 0..n[1] as usize {
        add(atlas, format!("snow.tuft{v}"), tuft(v, &mut rng));
    }
    for v in 0..n[2] as usize {
        add(atlas, format!("snow.large{v}"), large(v, &mut rng));
    }
    for v in 0..n[3] as usize {
        add(atlas, format!("snow.crystal{v}"), crystal(v, &mut rng));
    }
    for v in 0..PowderSystem::FRAGMENT_VARIANTS as usize {
        add(atlas, format!("snow.fragment{v}"), fragment(&mut rng));
    }
    add(atlas, "snow.sparkle".into(), sparkle());
    add(atlas, "snow.glow".into(), glow());
    debug_assert_eq!(atlas.slot_count(), builtin::COUNT as usize);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn alpha_at(cv: &Canvas, col: usize, row_top: usize) -> u8 {
        cv.to_rgba8()[(row_top * cv.size + col) * 4 + 3]
    }

    /// `WINTER_DUMP_ATLAS=/path.rgba cargo test` writes the 256x256 snow atlas for a visual check
    #[test]
    fn dump_atlas_when_asked() {
        let Ok(path) = std::env::var("WINTER_DUMP_ATLAS") else { return };
        let mut a = Atlas::new(256, 256);
        register_builtin(&mut a);
        let mut img = vec![0u8; 256 * 256 * 4];
        for u in a.take_uploads() {
            for row in 0..u.rect.h as usize {
                let src = &u.pixels[row * u.rect.w as usize * 4..(row + 1) * u.rect.w as usize * 4];
                let at = ((u.rect.y as usize + row) * 256 + u.rect.x as usize) * 4;
                img[at..at + src.len()].copy_from_slice(src);
            }
        }
        std::fs::write(path, img).unwrap();
    }

    #[test]
    fn builtins_fill_their_slots_in_order() {
        let mut a = Atlas::new(256, 2048);
        register_builtin(&mut a);
        assert_eq!(a.slot_count(), builtin::COUNT as usize);
        assert_eq!(a.lookup("snow.crystal0"), Some(builtin::CRYSTAL));
        assert_eq!(a.lookup("snow.glow"), Some(builtin::GLOW));
        assert_eq!(builtin::flake(3, 2), builtin::CRYSTAL + 2);
        assert_eq!(builtin::flake(0, 99), builtin::SPECK + 2);
        assert_eq!(a.side(), 256, "the snow art fits in 256 px");
    }

    #[test]
    fn premultiplied_and_soft_edged() {
        let mut rng = SeededRng::new(SEED);
        let cv = speck(0, &mut rng);
        let px = cv.to_rgba8();
        for p in px.chunks(4) {
            assert!(p[0] <= p[3] && p[1] <= p[3] && p[2] <= p[3], "not premultiplied: {p:?}");
        }
        assert!(alpha_at(&cv, 12, 12) > 200, "solid centre");
        assert_eq!(alpha_at(&cv, 0, 0), 0, "clear corner");
    }

    #[test]
    fn fragment_is_lit_from_above() {
        let mut rng = SeededRng::new(1);
        let px = fragment(&mut rng).to_rgba8();
        let at = |row: usize| &px[(row * 32 + 16) * 4..(row * 32 + 16) * 4 + 4];
        let (top, bottom) = (at(10), at(22));
        assert!(top[3] == 255 && bottom[3] == 255);
        assert!(top[0] > bottom[0], "top {top:?} should be whiter than bottom {bottom:?}");
    }

    #[test]
    fn crystal_has_six_arms() {
        let mut rng = SeededRng::new(SEED);
        let cv = crystal(0, &mut rng);
        // Arm tips at 90° (straight up) and 30° (lower right) are drawn; between arms is clear
        let tip = 72.0 * 0.42 * 0.95;
        let a_up = alpha_at(&cv, 36, (36.0 - tip) as usize);
        let rad = (-30f32).to_radians();
        let a_side = alpha_at(&cv, (36.0 + tip * rad.cos()) as usize, (36.0 - tip * rad.sin()) as usize);
        let gap = alpha_at(&cv, (36.0 + tip * 0.5) as usize, (36.0 - tip * 0.866) as usize);
        assert!(a_up > 150 && a_side > 100, "{a_up} {a_side}");
        assert!(gap < 20, "between arms should be clear, got {gap}");
    }
}
