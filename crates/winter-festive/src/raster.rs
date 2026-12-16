//! A tiny software rasterizer for drawing the festive art once at start-up.
//!
//! Coordinates are in points with the origin at the bottom-left (like Core Graphics), and the canvas
//! is `scale` pixels per point. Shapes are anti-aliased with 4 x 4 supersampling. Colours are
//! premultiplied RGBA. Strokes have round caps, like the Swift artwork (`setLineCap(.round)`).
//!
//! This runs only while textures are made. The pixel buffers are handed to the atlas and dropped.

/// Straight (not premultiplied) RGBA colour, 0...1
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rgba(pub f32, pub f32, pub f32, pub f32);

impl Rgba {
    pub const fn rgb(r: f32, g: f32, b: f32) -> Self {
        Rgba(r, g, b, 1.0)
    }
    pub const fn gray(v: f32, a: f32) -> Self {
        Rgba(v, v, v, a)
    }
    fn premul(self) -> [f32; 4] {
        [self.0 * self.3, self.1 * self.3, self.2 * self.3, self.3]
    }
}

/// A closed area that can answer "is this point inside?"
pub trait Shape {
    /// (min_x, min_y, max_x, max_y) in points
    fn bounds(&self) -> (f64, f64, f64, f64);
    fn inside(&self, x: f64, y: f64) -> bool;
}

/// Ellipse centred at (cx, cy) with radii rx, ry, rotated by `rot` radians
pub struct Ellipse {
    pub cx: f64,
    pub cy: f64,
    pub rx: f64,
    pub ry: f64,
    pub rot: f64,
}

impl Shape for Ellipse {
    fn bounds(&self) -> (f64, f64, f64, f64) {
        let r = self.rx.max(self.ry);
        (self.cx - r, self.cy - r, self.cx + r, self.cy + r)
    }
    fn inside(&self, x: f64, y: f64) -> bool {
        let (dx, dy) = (x - self.cx, y - self.cy);
        let (s, c) = self.rot.sin_cos();
        let u = dx * c + dy * s;
        let v = -dx * s + dy * c;
        (u / self.rx).powi(2) + (v / self.ry).powi(2) <= 1.0
    }
}

/// Rectangle with rounded corners (radius 0 for a plain rectangle)
pub struct RoundRect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub r: f64,
}

impl Shape for RoundRect {
    fn bounds(&self) -> (f64, f64, f64, f64) {
        (self.x, self.y, self.x + self.w, self.y + self.h)
    }
    fn inside(&self, x: f64, y: f64) -> bool {
        if x < self.x || y < self.y || x > self.x + self.w || y > self.y + self.h {
            return false;
        }
        let r = self.r.min(self.w / 2.0).min(self.h / 2.0);
        let cx = x.max(self.x + r).min((self.x + self.w - r).max(self.x + r));
        let cy = y.max(self.y + r).min((self.y + self.h - r).max(self.y + r));
        (x - cx).powi(2) + (y - cy).powi(2) <= r * r
    }
}

/// Polyline stroked with round caps and joins: the union of capsules along it
pub struct Stroke<'a> {
    pub pts: &'a [(f64, f64)],
    pub width: f64,
}

impl Shape for Stroke<'_> {
    fn bounds(&self) -> (f64, f64, f64, f64) {
        let h = self.width / 2.0;
        let mut b = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
        for &(x, y) in self.pts {
            b = (b.0.min(x - h), b.1.min(y - h), b.2.max(x + h), b.3.max(y + h));
        }
        b
    }
    fn inside(&self, x: f64, y: f64) -> bool {
        let h2 = (self.width / 2.0).powi(2);
        if self.pts.len() == 1 {
            let (px, py) = self.pts[0];
            return (x - px).powi(2) + (y - py).powi(2) <= h2;
        }
        self.pts.windows(2).any(|s| segment_dist2(x, y, s[0], s[1]) <= h2)
    }
}

fn segment_dist2(x: f64, y: f64, a: (f64, f64), b: (f64, f64)) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let l2 = dx * dx + dy * dy;
    let t = if l2 > 0.0 { (((x - a.0) * dx + (y - a.1) * dy) / l2).clamp(0.0, 1.0) } else { 0.0 };
    let (px, py) = (a.0 + dx * t, a.1 + dy * t);
    (x - px).powi(2) + (y - py).powi(2)
}

/// A path of straight and quadratic segments, flattened to polygons. Filled with the non-zero rule.
#[derive(Default, Clone)]
pub struct Path {
    pts: Vec<(f64, f64)>,
    /// Start index of each contour in `pts`
    starts: Vec<usize>,
}

impl Path {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn move_to(&mut self, x: f64, y: f64) -> &mut Self {
        self.starts.push(self.pts.len());
        self.pts.push((x, y));
        self
    }
    pub fn line_to(&mut self, x: f64, y: f64) -> &mut Self {
        self.pts.push((x, y));
        self
    }
    /// Quadratic curve to (x, y) with control point (cx, cy)
    pub fn quad_to(&mut self, cx: f64, cy: f64, x: f64, y: f64) -> &mut Self {
        let (x0, y0) = *self.pts.last().expect("move_to first");
        const N: usize = 16;
        for i in 1..=N {
            let t = i as f64 / N as f64;
            let u = 1.0 - t;
            self.pts.push((u * u * x0 + 2.0 * u * t * cx + t * t * x, u * u * y0 + 2.0 * u * t * cy + t * t * y));
        }
        self
    }
    /// Points of contour `k`
    pub fn contour(&self, k: usize) -> &[(f64, f64)] {
        let end = self.starts.get(k + 1).copied().unwrap_or(self.pts.len());
        &self.pts[self.starts[k]..end]
    }
    pub fn contours(&self) -> usize {
        self.starts.len()
    }
}

impl Shape for Path {
    fn bounds(&self) -> (f64, f64, f64, f64) {
        let mut b = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
        for &(x, y) in &self.pts {
            b = (b.0.min(x), b.1.min(y), b.2.max(x), b.3.max(y));
        }
        b
    }
    fn inside(&self, x: f64, y: f64) -> bool {
        let mut wind = 0i32;
        for k in 0..self.contours() {
            let c = self.contour(k);
            let n = c.len();
            for i in 0..n {
                let (a, b) = (c[i], c[(i + 1) % n]);
                if a.1 <= y {
                    if b.1 > y && cross(a, b, (x, y)) > 0.0 {
                        wind += 1;
                    }
                } else if b.1 <= y && cross(a, b, (x, y)) < 0.0 {
                    wind -= 1;
                }
            }
        }
        wind != 0
    }
}

fn cross(a: (f64, f64), b: (f64, f64), p: (f64, f64)) -> f64 {
    (b.0 - a.0) * (p.1 - a.1) - (p.0 - a.0) * (b.1 - a.1)
}

/// Supersampling grid per pixel side
const SS: usize = 4;

/// Premultiplied RGBA canvas in points, origin bottom-left
pub struct Canvas {
    scale: f64,
    pw: usize,
    ph: usize,
    px: Vec<[f32; 4]>,
    clip: Option<Vec<f32>>,
}

impl Canvas {
    /// `w` x `h` points at `scale` pixels per point
    pub fn new(w: f64, h: f64, scale: f64) -> Self {
        let pw = (w * scale).round().max(1.0) as usize;
        let ph = (h * scale).round().max(1.0) as usize;
        Self { scale, pw, ph, px: vec![[0.0; 4]; pw * ph], clip: None }
    }

    pub fn pixel_width(&self) -> u32 {
        self.pw as u32
    }
    pub fn pixel_height(&self) -> u32 {
        self.ph as u32
    }

    /// Pixel range (columns, rows with row 0 at the top) that covers a point-space box
    fn pixel_box(&self, b: (f64, f64, f64, f64)) -> (usize, usize, usize, usize) {
        let s = self.scale;
        let x0 = ((b.0 * s).floor().max(0.0) as usize).min(self.pw);
        let x1 = ((b.2 * s).ceil().max(0.0) as usize).min(self.pw);
        let r0 = ((self.ph as f64 - b.3 * s).floor().max(0.0) as usize).min(self.ph);
        let r1 = ((self.ph as f64 - b.1 * s).ceil().max(0.0) as usize).min(self.ph);
        (x0, x1, r0, r1)
    }

    /// Fraction of pixel (col, row) covered by the shape
    fn coverage(&self, shape: &dyn Shape, col: usize, row: usize) -> f32 {
        let mut hits = 0;
        for j in 0..SS {
            let y = (self.ph - row - 1) as f64 + (j as f64 + 0.5) / SS as f64;
            for i in 0..SS {
                let x = col as f64 + (i as f64 + 0.5) / SS as f64;
                if shape.inside(x / self.scale, y / self.scale) {
                    hits += 1;
                }
            }
        }
        hits as f32 / (SS * SS) as f32
    }

    fn blend(&mut self, k: usize, c: [f32; 4], cov: f32) {
        let m = cov * self.clip.as_ref().map_or(1.0, |m| m[k]);
        if m <= 0.0 {
            return;
        }
        let d = &mut self.px[k];
        let inv = 1.0 - c[3] * m;
        for i in 0..4 {
            d[i] = c[i] * m + d[i] * inv;
        }
    }

    /// Paint `shape` in `color` over what is there
    pub fn fill(&mut self, shape: &dyn Shape, color: Rgba) {
        let c = color.premul();
        let (x0, x1, r0, r1) = self.pixel_box(shape.bounds());
        for row in r0..r1 {
            for col in x0..x1 {
                let cov = self.coverage(shape, col, row);
                if cov > 0.0 {
                    self.blend(row * self.pw + col, c, cov);
                }
            }
        }
    }

    pub fn ellipse(&mut self, cx: f64, cy: f64, rx: f64, ry: f64, color: Rgba) {
        self.fill(&Ellipse { cx, cy, rx, ry, rot: 0.0 }, color);
    }

    pub fn ellipse_rot(&mut self, cx: f64, cy: f64, rx: f64, ry: f64, color: Rgba, rot: f64) {
        self.fill(&Ellipse { cx, cy, rx, ry, rot }, color);
    }

    pub fn line(&mut self, pts: &[(f64, f64)], color: Rgba, width: f64) {
        self.fill(&Stroke { pts, width }, color);
    }

    /// Stroke every contour of a path
    pub fn stroke_path(&mut self, p: &Path, color: Rgba, width: f64) {
        for k in 0..p.contours() {
            self.line(p.contour(k), color, width);
        }
    }

    /// Limit later drawing to `shape` until `reset_clip`
    pub fn clip(&mut self, shape: &dyn Shape) {
        let mut m = vec![0.0f32; self.pw * self.ph];
        let (x0, x1, r0, r1) = self.pixel_box(shape.bounds());
        for row in r0..r1 {
            for col in x0..x1 {
                m[row * self.pw + col] = self.coverage(shape, col, row);
            }
        }
        if let Some(old) = &self.clip {
            for (a, b) in m.iter_mut().zip(old) {
                *a *= *b;
            }
        }
        self.clip = Some(m);
    }

    pub fn reset_clip(&mut self) {
        self.clip = None;
    }

    /// Radial gradient centred at (cx, cy) out to `radius`; nothing is drawn beyond it.
    /// `stops` are (location 0...1, colour), in order.
    pub fn radial_gradient(&mut self, cx: f64, cy: f64, radius: f64, stops: &[(f64, Rgba)]) {
        let (x0, x1, r0, r1) = self.pixel_box((cx - radius, cy - radius, cx + radius, cy + radius));
        for row in r0..r1 {
            for col in x0..x1 {
                let x = (col as f64 + 0.5) / self.scale;
                let y = ((self.ph - row - 1) as f64 + 0.5) / self.scale;
                let t = (x - cx).hypot(y - cy) / radius;
                if t > 1.0 {
                    continue;
                }
                let c = gradient_at(stops, t);
                self.blend(row * self.pw + col, c.premul(), 1.0);
            }
        }
    }

    /// Premultiplied RGBA8, row 0 at the top
    pub fn to_rgba8(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.px.len() * 4);
        for p in &self.px {
            for v in p {
                out.push((v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8);
            }
        }
        out
    }

    /// Premultiplied pixel at (col, row), row 0 at the top (for tests)
    pub fn pixel(&self, col: usize, row: usize) -> [f32; 4] {
        self.px[row * self.pw + col]
    }
}

fn gradient_at(stops: &[(f64, Rgba)], t: f64) -> Rgba {
    if t <= stops[0].0 {
        return stops[0].1;
    }
    for w in stops.windows(2) {
        let ((ta, a), (tb, b)) = (w[0], w[1]);
        if t <= tb {
            let f = if tb > ta { ((t - ta) / (tb - ta)) as f32 } else { 1.0 };
            return Rgba(a.0 + (b.0 - a.0) * f, a.1 + (b.1 - a.1) * f, a.2 + (b.2 - a.2) * f, a.3 + (b.3 - a.3) * f);
        }
    }
    stops[stops.len() - 1].1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ellipse_covers_centre_not_corner() {
        let mut c = Canvas::new(10.0, 10.0, 2.0);
        c.ellipse(5.0, 5.0, 3.0, 3.0, Rgba::rgb(1.0, 0.0, 0.0));
        assert_eq!(c.pixel(10, 10), [1.0, 0.0, 0.0, 1.0]);
        assert_eq!(c.pixel(0, 0)[3], 0.0);
    }

    #[test]
    fn y_axis_points_up() {
        let mut c = Canvas::new(4.0, 4.0, 1.0);
        c.fill(&RoundRect { x: 0.0, y: 0.0, w: 4.0, h: 1.0, r: 0.0 }, Rgba::rgb(1.0, 1.0, 1.0));
        // Bottom row in points is the last pixel row
        assert_eq!(c.pixel(0, 3)[3], 1.0);
        assert_eq!(c.pixel(0, 0)[3], 0.0);
    }

    #[test]
    fn path_fill_and_clip() {
        let mut p = Path::new();
        p.move_to(0.0, 0.0).line_to(8.0, 0.0).line_to(8.0, 8.0).line_to(0.0, 8.0);
        let mut c = Canvas::new(8.0, 8.0, 1.0);
        c.clip(&RoundRect { x: 0.0, y: 0.0, w: 4.0, h: 8.0, r: 0.0 });
        c.fill(&p, Rgba::rgb(0.0, 1.0, 0.0));
        assert_eq!(c.pixel(1, 1)[3], 1.0);
        assert_eq!(c.pixel(6, 1)[3], 0.0);
    }

    #[test]
    fn stroke_has_round_caps_and_half_alpha_blends() {
        let mut c = Canvas::new(10.0, 4.0, 1.0);
        c.line(&[(2.0, 2.0), (8.0, 2.0)], Rgba(1.0, 1.0, 1.0, 0.5), 2.0);
        let p = c.pixel(5, 1);
        assert!((p[3] - 0.5).abs() < 1e-6 && (p[0] - 0.5).abs() < 1e-6);
        assert_eq!(c.pixel(9, 1)[3], 0.0);
    }

    #[test]
    fn gradient_stays_inside_radius() {
        let mut c = Canvas::new(10.0, 10.0, 1.0);
        c.radial_gradient(5.0, 5.0, 3.0, &[(0.0, Rgba::rgb(1.0, 1.0, 1.0)), (1.0, Rgba(1.0, 1.0, 1.0, 0.0))]);
        assert!(c.pixel(5, 4)[3] > 0.7);
        assert_eq!(c.pixel(0, 0)[3], 0.0);
    }
}
