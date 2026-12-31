//! The app icon, drawn in code like everything else (`AppIcon.swift`): a six-armed snowflake over a
//! night-blue rounded square with a drift of snow along the bottom.

use std::f64::consts::PI;
use std::path::Path as FsPath;

use winter_festive::raster::{Canvas, Path, RoundRect, Rgba};

/// Draw the icon at `px` pixels square. Returns premultiplied RGBA8, rows top to bottom.
pub fn draw(px: u32) -> Vec<u8> {
    let s = px as f64;
    let mut c = Canvas::new(s, s, 1.0);
    let inset = s * 0.09;
    let (rx, ry, rw, rh) = (inset, inset, s - 2.0 * inset, s - 2.0 * inset);
    c.clip(&RoundRect { x: rx, y: ry, w: rw, h: rh, r: rw * 0.225 });

    // Sky: night blue at the top to a lighter blue at the bottom, in thin bands
    let top = (0.10, 0.18, 0.38);
    let bottom = (0.28, 0.45, 0.72);
    let bands = 96;
    // Each band runs from its lower edge to the top, drawn bottom first: every band edge then
    // blends into an opaque neighbour and no seams show
    for k in (0..bands).rev() {
        let t = (k as f64 + 0.5) / bands as f64; // 0 at the top
        let col = Rgba::rgb(
            (top.0 + (bottom.0 - top.0) * t) as f32,
            (top.1 + (bottom.1 - top.1) * t) as f32,
            (top.2 + (bottom.2 - top.2) * t) as f32,
        );
        let y0 = ry + rh * (1.0 - (k + 1) as f64 / bands as f64);
        c.fill(&RoundRect { x: rx, y: y0, w: rw, h: ry + rh - y0, r: 0.0 }, col);
    }

    // The drift: a soft hump of snow
    let mut drift = Path::new();
    drift.move_to(rx, ry);
    drift.line_to(rx, ry + rh * 0.17);
    let (p0, p1, p2, p3) = (
        (rx, ry + rh * 0.17),
        (rx + rw * 0.35, ry + rh * 0.30),
        (rx + rw * 0.65, ry + rh * 0.05),
        (rx + rw, ry + rh * 0.12),
    );
    for i in 1..=48 {
        let t = i as f64 / 48.0;
        let u = 1.0 - t;
        let x = u * u * u * p0.0 + 3.0 * u * u * t * p1.0 + 3.0 * u * t * t * p2.0 + t * t * t * p3.0;
        let y = u * u * u * p0.1 + 3.0 * u * u * t * p1.1 + 3.0 * u * t * t * p2.1 + t * t * t * p3.1;
        drift.line_to(x, y);
    }
    drift.line_to(rx + rw, ry);
    c.fill(&drift, Rgba::rgb(0.93, 0.96, 1.0));

    // A few small background flakes
    for (fx, fy, fr) in [(0.22, 0.78, 0.012), (0.80, 0.70, 0.015), (0.72, 0.88, 0.01), (0.18, 0.45, 0.01), (0.86, 0.40, 0.012)] {
        c.ellipse(s * fx, s * fy, s * fr, s * fr, Rgba::gray(1.0, 0.75));
    }

    // The snowflake
    let (cx, cy, arm) = (s * 0.5, s * 0.56, s * 0.25);
    let width = s * 0.032;
    let white = Rgba::gray(1.0, 1.0);
    for k in 0..6 {
        let a = k as f64 * PI / 3.0 + PI / 2.0;
        c.line(&[(cx, cy), (cx + a.cos() * arm, cy + a.sin() * arm)], white, width);
        for (t, l) in [(0.5, 0.36), (0.75, 0.24)] {
            let p = (cx + a.cos() * arm * t, cy + a.sin() * arm * t);
            for side in [-1.0, 1.0] {
                let b = a + side * PI / 3.0;
                c.line(&[p, (p.0 + b.cos() * arm * l, p.1 + b.sin() * arm * l)], white, width);
            }
        }
    }
    c.reset_clip();
    c.to_rgba8()
}

/// Writes every size macOS wants into `dir` (an `.iconset` folder) for `iconutil`
pub fn write_iconset(dir: &str) -> bool {
    let dir = FsPath::new(dir);
    if std::fs::create_dir_all(dir).is_err() {
        return false;
    }
    for base in [16u32, 32, 128, 256, 512] {
        for scale in [1u32, 2] {
            let px = base * scale;
            let mut rgba = draw(px);
            winter_render::png::unpremultiply(&mut rgba);
            let name = if scale == 1 { format!("icon_{base}x{base}.png") } else { format!("icon_{base}x{base}@2x.png") };
            if std::fs::write(dir.join(name), winter_render::png::encode_rgba(px, px, &rgba)).is_err() {
                return false;
            }
        }
    }
    true
}

#[cfg(test)]
mod tests {
    #[test]
    fn icon_has_transparent_corners_and_a_white_flake() {
        let px = 64;
        let img = super::draw(px);
        assert_eq!(img[3], 0, "corner should be transparent");
        // Centre of the flake (0.5, 0.56 from the bottom) is white and opaque
        let (x, y) = (32usize, (64.0 - 64.0 * 0.56) as usize);
        let i = (y * px as usize + x) * 4;
        assert!(img[i] > 240 && img[i + 3] > 240, "{:?}", &img[i..i + 4]);
    }
}
