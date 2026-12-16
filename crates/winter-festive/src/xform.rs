//! 2D affine transforms, to place the parts of the companion the way SpriteKit's node tree did.

use winter_render::Sprite;

/// Maps (x, y) to (a x + c y + tx, b x + d y + ty)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Affine {
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub d: f64,
    pub tx: f64,
    pub ty: f64,
}

impl Affine {
    pub const IDENTITY: Affine = Affine { a: 1.0, b: 0.0, c: 0.0, d: 1.0, tx: 0.0, ty: 0.0 };

    /// A SpriteKit node transform: scale, then rotate, then translate
    pub fn node(x: f64, y: f64, rot: f64, sx: f64, sy: f64) -> Self {
        let (s, c) = rot.sin_cos();
        Affine { a: c * sx, b: s * sx, c: -s * sy, d: c * sy, tx: x, ty: y }
    }

    /// `self` applied after `child`: maps the child's space through this one
    pub fn then(&self, child: &Affine) -> Affine {
        Affine {
            a: self.a * child.a + self.c * child.b,
            b: self.b * child.a + self.d * child.b,
            c: self.a * child.c + self.c * child.d,
            d: self.b * child.c + self.d * child.d,
            tx: self.a * child.tx + self.c * child.ty + self.tx,
            ty: self.b * child.tx + self.d * child.ty + self.ty,
        }
    }

    pub fn point(&self, x: f64, y: f64) -> (f64, f64) {
        (self.a * x + self.c * y + self.tx, self.b * x + self.d * y + self.ty)
    }

    pub fn vector(&self, x: f64, y: f64) -> (f64, f64) {
        (self.a * x + self.c * y, self.b * x + self.d * y)
    }

    /// The quad of a sprite of local size `w` x `h` whose anchor sits at this transform's origin,
    /// with `anchor` as in SpriteKit (0.5, 0.5 is the centre). A mirrored transform gives a negative
    /// width. A non-uniform scale combined with rotation would shear; the quad keeps the
    /// transformed x axis and the length of the transformed y axis, which is close for the small
    /// angles used here.
    pub fn sprite(&self, w: f64, h: f64, anchor: (f64, f64)) -> Sprite {
        let (cx, cy) = self.point((0.5 - anchor.0) * w, (0.5 - anchor.1) * h);
        let (xx, xy) = self.vector(w, 0.0);
        let (yx, yy) = self.vector(0.0, h);
        let det = xx * yy - xy * yx;
        let (sw, ux, uy) = if det < 0.0 { (-xx.hypot(xy), -xx, -xy) } else { (xx.hypot(xy), xx, xy) };
        Sprite {
            x: cx as f32,
            y: cy as f32,
            w: sw as f32,
            h: yx.hypot(yy) as f32,
            rot: uy.atan2(ux) as f32,
            ..Sprite::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mirrored_node_gives_negative_width_and_keeps_rotation() {
        let t = Affine::node(100.0, 50.0, 0.0, -2.0, 2.0);
        let s = t.sprite(10.0, 4.0, (0.0, 0.5));
        // Anchored at its left edge, mirrored: the quad extends to the left of the anchor
        assert_eq!((s.x, s.y, s.w, s.h), (90.0, 50.0, -20.0, 8.0));
        assert!(s.rot.abs() < 1e-6);
    }

    #[test]
    fn child_rotation_composes() {
        let parent = Affine::node(10.0, 0.0, std::f64::consts::FRAC_PI_2, 1.0, 1.0);
        let child = Affine::node(5.0, 0.0, 0.0, 1.0, 1.0);
        let p = parent.then(&child).point(0.0, 0.0);
        assert!((p.0 - 10.0).abs() < 1e-9 && (p.1 - 5.0).abs() < 1e-9);
        let s = parent.then(&child).sprite(2.0, 2.0, (0.5, 0.5));
        assert!((s.rot - std::f32::consts::FRAC_PI_2).abs() < 1e-6);
    }
}
