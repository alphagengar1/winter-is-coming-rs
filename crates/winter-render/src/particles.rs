//! Flakes and powder to sprites, ported from `ParticleRenderers.swift`.
//!
//! Swift draw order (zPosition): far and middle flakes 1–2, piles 5, powder 6, near flakes 7,
//! sparkles and glows 19. Mapped onto the shared layers: bands 0 and 1 → [`layer::FAR_FLAKES`],
//! powder → [`layer::MID_FLAKES`], band 2 → [`layer::NEAR_FLAKES`], trail sparkles → [`layer::FRONT`].
//!
//! Snow uses [`push_flakes`] and [`push_powder`]. Every other season uses [`push_pieces`] and
//! [`push_loose`], which draw the same particles with that season's [`SeasonLook`].

use crate::atlas::builtin;
use crate::looks::{PieceLook, SeasonLook};
use crate::sprite::{flags, layer, Sprite, SpriteSink};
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

/// One piece of a season, falling or thrown loose: where it is, how it moves and what it shows
struct Piece {
    x: f64,
    y: f64,
    vx: f64,
    vy: f64,
    size: f64,
    rot: f64,
    phase: f64,
    variant: u8,
    tint: u8,
    alpha: f64,
    layer: u8,
}

/// Narrowest a turning piece gets, as a share of its width: edge on, it is still a sliver
const FLIP_MIN: f64 = 0.15;

/// The sprite for one piece drawn with `look`, or nothing when it is off `view` or too faint to see
#[inline(always)]
fn piece_sprite(view: &Rect, look: &PieceLook, light: bool, p: Piece) -> Option<Sprite> {
    let full = p.size * 2.0 * look.scale as f64;
    let mut w = full;
    let mut h = full * look.aspect as f64;
    let mut rot = p.rot;
    if look.flip > 0.0 {
        // Turning over: the width shrinks to a sliver and comes back mirrored
        let c = (p.phase * look.flip as f64).cos();
        w *= if c.abs() < FLIP_MIN { FLIP_MIN.copysign(c) } else { c };
    }
    if look.align {
        // The picture's up axis points the way the piece moves, and speed makes it longer
        rot = (-p.vx).atan2(p.vy);
        h += look.stretch as f64 * p.vx.hypot(p.vy);
    }
    if !visible(view, p.x, p.y, full.max(h) * 0.71) {
        return None;
    }
    if p.alpha <= 0.002 {
        return None;
    }
    let c = look.colour(p.tint, light);
    Some(Sprite {
        x: p.x as f32,
        y: p.y as f32,
        w: w as f32,
        h: h as f32,
        rot: rot as f32,
        tex: look.slot(p.variant),
        layer: p.layer,
        _pad: if look.additive { flags::ADDITIVE } else { 0 },
        rgba: [c[0], c[1], c[2], alpha8(p.alpha)],
    })
}

/// Push every falling piece of a season that reaches into `view`. `light` picks the colours for a
/// light desktop. Layers are the same as for snow: band 2 in front of the piles, the rest behind.
pub fn push_pieces(sink: &mut dyn SpriteSink, flakes: &[Flake], view: Rect, look: &SeasonLook, light: bool) {
    for f in flakes {
        let piece = Piece {
            x: f.x,
            y: f.y,
            vx: f.vx,
            vy: f.vy,
            size: f.size,
            rot: f.rot,
            phase: f.phase,
            variant: f.variant,
            tint: f.tint,
            alpha: f.alpha * f.fade,
            layer: if f.band >= 2 { layer::NEAR_FLAKES } else { layer::FAR_FLAKES },
        };
        if let Some(s) = piece_sprite(&view, &look.pieces[f.kind.min(3) as usize], light, piece) {
            sink.push(s);
        }
    }
}

/// Splash droplets where a piece landed. Another part of the app adds `PowderSystem::SPLASH_KIND`
/// with this value; the number is written out here so this file builds before that lands.
const SPLASH_KIND: u8 = 5;

/// A number that stays the same for a grain's whole life. Its place in the list does not (grains
/// are swapped around as others die), so the colour and picture of a loose piece come from this.
#[inline(always)]
fn grain_mark(g: &Grain) -> u32 {
    let bits = g.alpha.to_bits() ^ g.life.to_bits().rotate_left(21) ^ ((g.variant as u64) << 7);
    ((bits ^ (bits >> 33)).wrapping_mul(0xff51_afd7_ed55_8ccd) >> 32) as u32
}

/// Push a season's loose bits that reach into `view`: what is knocked off a pile (kinds 0 and 1,
/// drawn with `look.shed`, each in a colour and picture of its own so a shaken pile of leaves
/// throws mixed leaves), splash droplets (kind 5, `look.splash`), and the golden cursor trail
/// (kinds 2 to 4), which is drawn as [`push_powder`] draws it.
pub fn push_loose(sink: &mut dyn SpriteSink, grains: &[Grain], view: Rect, look: &SeasonLook, light: bool) {
    let snow = SnowTint::for_background(light);
    for (i, g) in grains.iter().enumerate() {
        let kind = g.kind;
        if (PowderSystem::SPARKLE_KIND..=PowderSystem::GLOW_KIND).contains(&kind) {
            // The trail, as in `push_powder`
            let side = g.size * 2.0 * 1.6;
            if !visible(&view, g.x, g.y, side * 0.71) {
                continue;
            }
            let twinkle = if kind == PowderSystem::SPARKLE_KIND { 0.65 + 0.35 * (g.age * 34.0 + i as f64).sin() } else { 1.0 };
            let a = g.opacity() * twinkle;
            if a <= 0.002 {
                continue;
            }
            let (tex, rgba) = match kind {
                PowderSystem::SPARKLE_KIND => (builtin::SPARKLE, [255, 255, 255, alpha8(a)]),
                PowderSystem::GLOW_KIND => (builtin::GLOW, [255, 255, 255, alpha8(a)]),
                _ => (builtin::flake(3, g.variant), snow.with_alpha(a)),
            };
            sink.push(Sprite { x: g.x as f32, y: g.y as f32, w: side as f32, h: side as f32, rot: g.rot as f32, tex, layer: layer::FRONT, _pad: 0, rgba });
            continue;
        }
        let piece_look = match kind {
            PowderSystem::POWDER_KIND | PowderSystem::FRAGMENT_KIND => &look.shed,
            SPLASH_KIND => &look.splash,
            _ => continue,
        };
        let mark = grain_mark(g);
        let piece = Piece {
            x: g.x,
            y: g.y,
            vx: g.vx,
            vy: g.vy,
            size: g.size,
            rot: g.rot,
            // Loose bits tumble: they turn over a few times a second, each from its own start
            phase: g.age * 7.0 + (mark >> 16) as f64 * (std::f64::consts::TAU / 65536.0),
            variant: (mark % piece_look.variants.max(1) as u32) as u8,
            tint: (mark >> 8) as u8,
            alpha: g.opacity(),
            layer: layer::MID_FLAKES,
        };
        if let Some(s) = piece_sprite(&view, piece_look, light, piece) {
            sink.push(s);
        }
    }
}

/// Push every firefly that glows and reaches into `view`: two sprites each, the wide patch first and
/// the small one over it, both of `look.glow`. A dark fly (`glow` 0) pushes nothing. `light` picks
/// the look for a light desktop, which is drawn normally; over a dark desktop the light is added.
/// Flies in front go on the layer of the near flakes, the rest on the layer of the far ones.
pub fn push_fireflies(
    sink: &mut dyn SpriteSink,
    flies: &[winter_core::Firefly],
    view: Rect,
    look: &crate::looks::FireflyLook,
    light: bool,
) {
    // Blended normally over a dark desktop too: the overlay is transparent, and light added with
    // zero alpha is dropped when the window is composited, so added light never reached the screen
    let (parts, flag) = if light { ([look.light_halo, look.light_body], 0) } else { ([look.dark_glow, look.dark_core], 0) };
    let widest = parts[0].scale.max(parts[1].scale) as f64;
    let swell = look.swell.clamp(0.0, 1.0) as f64;
    for f in flies {
        // A glow that is not a number is skipped too
        if f.glow.is_nan() || f.glow <= 0.002 {
            continue;
        }
        let glow = f.glow.min(1.0);
        let full = f.size * 2.0 * (1.0 - swell * (1.0 - glow));
        if !visible(&view, f.x, f.y, full * widest * 0.5) {
            continue;
        }
        let l = if f.near { layer::NEAR_FLAKES } else { layer::FAR_FLAKES };
        for part in parts {
            let a = alpha8(part.rgba[3] as f64 * (1.0 / 255.0) * glow);
            if a == 0 {
                continue;
            }
            let side = (full * part.scale as f64) as f32;
            sink.push(Sprite {
                x: f.x as f32,
                y: f.y as f32,
                w: side,
                h: side,
                rot: 0.0,
                tex: look.glow,
                layer: l,
                _pad: flag,
                rgba: [part.rgba[0], part.rgba[1], part.rgba[2], a],
            });
        }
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
