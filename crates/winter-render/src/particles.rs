//! Flakes and powder to sprites, ported from `ParticleRenderers.swift`.
//!
//! Swift draw order (zPosition): far and middle flakes 1–2, piles 5, powder 6, near flakes 7,
//! sparkles and glows 19. Mapped onto the shared layers: bands 0 and 1 → [`layer::FAR_FLAKES`],
//! powder → [`layer::MID_FLAKES`], band 2 → [`layer::NEAR_FLAKES`], trail sparkles → [`layer::FRONT`].

use crate::atlas::builtin;
use crate::sprite::{layer, Sprite, SpriteSink};
use crate::textures::SPRITE_SCALE;
use winter_core::{Flake, Grain, PowderSystem, Rect};

/// Snow colour. Over a light desktop snow is tinted blue-grey so it stays visible on white windows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SnowTint {
    rgb: [u8; 3],
}

impl SnowTint {
    pub const DARK: SnowTint = SnowTint { rgb: [255, 255, 255] };
    /// SpriteKit blends (0.50, 0.60, 0.78) in at 0.85 over white art
    pub const LIGHT: SnowTint = SnowTint { rgb: [146, 168, 207] };
    pub fn for_background(light: bool) -> Self {
        if light { Self::LIGHT } else { Self::DARK }
    }
    #[inline(always)]
    fn with_alpha(self, a: f64) -> [u8; 4] {
        [self.rgb[0], self.rgb[1], self.rgb[2], alpha8(a)]
    }
}

#[inline(always)]
fn alpha8(a: f64) -> u8 {
    (a.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

#[inline(always)]
fn visible(view: &Rect, x: f64, y: f64, half: f64) -> bool {
    x + half > view.min_x && x - half < view.max_x() && y + half > view.min_y && y - half < view.max_y()
}

/// Push every flake that reaches into `view`
pub fn push_flakes(sink: &mut dyn SpriteSink, flakes: &[Flake], view: Rect, tint: SnowTint) {
    for f in flakes {
        let kind = f.kind.min(3);
        let side = f.size * 2.0 * SPRITE_SCALE[kind as usize] as f64;
        if !visible(&view, f.x, f.y, side * 0.71) {
            continue;
        }
        let a = f.alpha * f.fade;
        if a <= 0.002 {
            continue;
        }
        let l = if f.band >= 2 { layer::NEAR_FLAKES } else { layer::FAR_FLAKES };
        sink.push(Sprite {
            x: f.x as f32,
            y: f.y as f32,
            w: side as f32,
            h: side as f32,
            rot: f.rot as f32,
            tex: builtin::flake(kind, f.variant),
            layer: l,
            _pad: 0,
            rgba: tint.with_alpha(a),
        });
    }
}

/// Push every powder grain, fragment and cursor-trail particle that reaches into `view`
pub fn push_powder(sink: &mut dyn SpriteSink, grains: &[Grain], view: Rect, tint: SnowTint) {
    for (i, g) in grains.iter().enumerate() {
        let kind = g.kind;
        let golden = kind == PowderSystem::SPARKLE_KIND || kind == PowderSystem::GLOW_KIND;
        let scale = if kind == PowderSystem::FRAGMENT_KIND {
            1.25
        } else if kind >= PowderSystem::SPARKLE_KIND {
            1.6
        } else {
            SPRITE_SCALE[0] as f64
        };
        let side = g.size * 2.0 * scale;
        if !visible(&view, g.x, g.y, side * 0.71) {
            continue;
        }
        let twinkle = if kind == PowderSystem::SPARKLE_KIND { 0.65 + 0.35 * (g.age * 34.0 + i as f64).sin() } else { 1.0 };
        let a = g.opacity() * twinkle;
        if a <= 0.002 {
            continue;
        }
        let tex = match kind {
            PowderSystem::FRAGMENT_KIND => builtin::fragment(g.variant),
            PowderSystem::SPARKLE_KIND => builtin::SPARKLE,
            PowderSystem::GLOW_KIND => builtin::GLOW,
            PowderSystem::TRAIL_FLAKE_KIND => builtin::flake(3, g.variant),
            _ => builtin::flake(0, g.variant),
        };
        let rgba = if golden { [255, 255, 255, alpha8(a)] } else { tint.with_alpha(a) };
        let l = if kind >= PowderSystem::SPARKLE_KIND { layer::FRONT } else { layer::MID_FLAKES };
        sink.push(Sprite { x: g.x as f32, y: g.y as f32, w: side as f32, h: side as f32, rot: g.rot as f32, tex, layer: l, _pad: 0, rgba });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::RecordingSink;

    fn flake(x: f64, y: f64, band: u8, kind: u8) -> Flake {
        Flake { x, y, size: 2.0, alpha: 0.8, fade: 1.0, kind, band, ..Default::default() }
    }

    #[test]
    fn flakes_map_to_layers_and_cull_off_display() {
        let view = Rect::new(0.0, 0.0, 100.0, 100.0);
        let fl = [flake(50.0, 50.0, 0, 0), flake(50.0, 50.0, 1, 1), flake(50.0, 50.0, 2, 3), flake(500.0, 50.0, 2, 0)];
        let mut s = RecordingSink::default();
        push_flakes(&mut s, &fl, view, SnowTint::DARK);
        assert_eq!(s.sprites.len(), 3);
        assert_eq!(s.sprites.iter().map(|s| s.layer).collect::<Vec<_>>(), [0, 0, 4]);
        assert_eq!(s.sprites[2].tex, builtin::CRYSTAL);
        assert_eq!(s.sprites[0].w, 8.0); // 2 * 2 * 2.0
        assert_eq!(s.sprites[0].rgba, [255, 255, 255, 204]);
    }

    #[test]
    fn faded_flake_is_skipped_and_light_tint_applies() {
        let mut f = flake(5.0, 5.0, 2, 0);
        f.fade = 0.0;
        let g = flake(5.0, 5.0, 2, 0);
        let mut s = RecordingSink::default();
        push_flakes(&mut s, &[f, g], Rect::new(0.0, 0.0, 10.0, 10.0), SnowTint::LIGHT);
        assert_eq!(s.sprites.len(), 1);
        assert_eq!(&s.sprites[0].rgba[..3], &[146, 168, 207]);
    }

    #[test]
    fn powder_kinds_and_gold_keeps_its_colour() {
        let mut p = PowderSystem::new(16, 3);
        p.emit_trail(PowderSystem::SPARKLE_KIND, 10.0, 10.0, 0.0, 0.0);
        p.emit_trail(PowderSystem::TRAIL_FLAKE_KIND, 10.0, 10.0, 0.0, 0.0);
        let mut s = RecordingSink::default();
        push_powder(&mut s, p.grains(), Rect::new(0.0, 0.0, 100.0, 100.0), SnowTint::LIGHT);
        assert!(!s.sprites.is_empty());
        for sp in &s.sprites {
            assert_eq!(sp.layer, layer::FRONT);
            if sp.tex == builtin::SPARKLE || sp.tex == builtin::GLOW {
                assert_eq!(&sp.rgba[..3], &[255, 255, 255]);
            } else {
                assert!(sp.tex >= builtin::CRYSTAL && sp.tex < builtin::FRAGMENT, "trail flakes use crystals");
            }
        }
    }
}
