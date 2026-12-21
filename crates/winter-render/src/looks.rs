//! How a season's pieces are drawn: in the air ([`PieceLook`]), lying in a pile ([`PileLook`]), and
//! the two together for one season ([`SeasonLook`]).
//!
//! Snow does not use any of this. It keeps its own code (`push_flakes`, `push_powder`, `Frame::piles`).
//! A look is plain data: the pictures are atlas slots the season registered itself, and the colours
//! are tables indexed by `Flake::tint`.

use crate::atlas::SlotRect;

/// How one kind of falling piece is drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PieceLook {
    /// Atlas slot of picture 0; the other variants follow it
    pub first: u16,
    pub variants: u8,
    /// Sprite width = size * 2 * scale
    pub scale: f32,
    /// Height / width
    pub aspect: f32,
    /// Above 0: the width is multiplied by cos(phase * flip), so the piece turns over as it falls
    pub flip: f32,
    /// Point the picture along the velocity (rain streaks)
    pub align: bool,
    /// With `align`: extra length per px/s of speed
    pub stretch: f32,
    pub additive: bool,
    /// Colours used, at most 8
    pub tints: u8,
    /// Colour by `Flake::tint` over a dark desktop; `[255; 3]` = as drawn
    pub dark: [[u8; 3]; 8],
    /// Over a light desktop
    pub light: [[u8; 3]; 8],
}

/// How a pile of pieces is drawn. The pile shader lays single pieces on the surface; see NOTES.md.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PileLook {
    /// Pictures of single pieces. Keep each picture inside the circle that touches the sides of its
    /// square: pieces are turned every way, and corners outside that circle can be cut off.
    pub slots: [u16; 4],
    pub variants: u8,
    /// Length of a lying piece, points
    pub piece: f32,
    /// 0..1: how flat pieces lie (1 = as drawn)
    pub squash: f32,
    /// 0..1: share of places that hold a piece
    pub cover: f32,
    pub tints: u8,
    pub dark: [[u8; 3]; 8],
    pub light: [[u8; 3]; 8],
    /// The shadowed litter between pieces (alpha = how solid)
    pub bed_dark: [u8; 4],
    pub bed_light: [u8; 4],
}

/// Everything the renderer needs to draw one season.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SeasonLook {
    /// By `Flake::kind`
    pub pieces: [PieceLook; 4],
    /// Loose bits knocked off a pile (powder kinds 0 and 1)
    pub shed: PieceLook,
    /// Powder kind 5: droplets where a piece splashed
    pub splash: PieceLook,
    /// `None`: this season never draws a pile
    pub pile: Option<PileLook>,
}

/// One of the two round patches a firefly is drawn with: how wide, and its colour.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlowPart {
    /// Width = `Firefly::size` * 2 * scale
    pub scale: f32,
    /// Colour, and how strong it is at full `Firefly::glow` (the fourth number)
    pub rgba: [u8; 4],
}

/// How fireflies are drawn (summer nights). Each fly that glows is two patches of one soft round
/// picture: a wide one around it and a small one in its middle. Both get fainter as the fly's
/// `glow` drops, and a fly at 0 is not drawn.
///
/// Over a dark desktop the two patches are light added to what is behind them: a glow and a hot
/// middle. Added light barely shows over a light desktop, so there they are drawn normally: a soft
/// halo and a darker body in it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FireflyLook {
    /// Atlas slot of the soft round picture: white, strongest in the middle, nothing at its edge
    pub glow: u16,
    /// 0..1: how much of a patch's width follows `glow`. 0 keeps the full width always; with 0.4 a
    /// fly that has just begun to light up is drawn at 0.6 of it and grows as it brightens.
    pub swell: f32,
    /// Dark desktop, added light: the glow around the fly
    pub dark_glow: GlowPart,
    /// Dark desktop, added light: the hot middle
    pub dark_core: GlowPart,
    /// Light desktop, drawn normally: the halo around the fly
    pub light_halo: GlowPart,
    /// Light desktop, drawn normally: the body in the middle
    pub light_body: GlowPart,
}

impl PieceLook {
    /// The colour for `tint` over a light or a dark desktop
    #[inline(always)]
    pub fn colour(&self, tint: u8, light: bool) -> [u8; 3] {
        let n = self.tints.clamp(1, 8);
        let table = if light { &self.light } else { &self.dark };
        table[(tint % n) as usize]
    }

    /// The atlas slot of picture `variant` (the last picture for anything past the end). When the
    /// season's pictures did not fit in the atlas (`first` is [`crate::NO_SLOT`]) the answer stays
    /// `NO_SLOT` for every variant, and the batch skips the piece.
    #[inline(always)]
    pub fn slot(&self, variant: u8) -> u16 {
        self.first.saturating_add(variant.min(self.variants.max(1) - 1) as u16)
    }
}

/// What the pile shader is told about the look. Matches `PileU` in shaders.metal (240 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PileUniforms {
    /// 0 = smooth snow (everything else is ignored), 1 = single pieces
    pub mode: u32,
    /// Pictures in use, 0...4. With 0 only the bed is drawn.
    pub variants: u32,
    /// Colours in use, 1...8
    pub tints: u32,
    pub piece: f32,
    pub squash: f32,
    pub cover: f32,
    pub _pad: [f32; 2],
    /// Each picture's place in the atlas, pixels: x, y, width, height
    pub slots: [[f32; 4]; 4],
    /// Piece colours, 0...1
    pub tint: [[f32; 4]; 8],
    /// The bed's colour; the fourth number is how solid it is
    pub bed: [f32; 4],
}

const _: () = assert!(std::mem::size_of::<PileUniforms>() == 240);

impl PileUniforms {
    /// Smooth snow: the pile shader's first way of filling
    pub const SNOW: PileUniforms = PileUniforms {
        mode: 0,
        variants: 0,
        tints: 0,
        piece: 0.0,
        squash: 0.0,
        cover: 0.0,
        _pad: [0.0; 2],
        slots: [[0.0; 4]; 4],
        tint: [[0.0; 4]; 8],
        bed: [0.0; 4],
    };

    /// The block for a pile of pieces. `atlas` is the atlas's slot table; pictures that are not in
    /// it (a full atlas gave [`crate::NO_SLOT`]) are left out.
    pub fn pieces(look: &PileLook, light: bool, atlas: &[SlotRect]) -> Self {
        let mut u = Self::SNOW;
        u.mode = 1;
        for &slot in look.slots.iter().take(look.variants.min(4) as usize) {
            if let Some(r) = atlas.get(slot as usize) {
                u.slots[u.variants as usize] = [r.x as f32, r.y as f32, r.w as f32, r.h as f32];
                u.variants += 1;
            }
        }
        u.tints = look.tints.clamp(1, 8) as u32;
        u.piece = look.piece.max(2.0);
        u.squash = look.squash.clamp(0.15, 1.0);
        u.cover = look.cover.clamp(0.0, 1.0);
        let table = if light { &look.light } else { &look.dark };
        for (dst, c) in u.tint.iter_mut().zip(table) {
            *dst = [c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0, 1.0];
        }
        let bed = if light { look.bed_light } else { look.bed_dark };
        u.bed = bed.map(|v| v as f32 / 255.0);
        u
    }
}
