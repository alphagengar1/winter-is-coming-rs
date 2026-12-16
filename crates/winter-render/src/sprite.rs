//! Shared drawing interface. Festive, Play and the renderer all speak `Sprite`.

/// One textured quad instance. Coordinates are global points, y up (same as winter-core).
///
/// `x`, `y` is the quad centre. `w`, `h` is the size in points; a negative `w` mirrors the art horizontally. `rot` is radians, counter-clockwise.
/// `tex` is a slot from [`SpriteSink::atlas_slot`] (or a built-in slot from [`crate::atlas::builtin`]).
/// `rgba` is a straight-alpha tint multiplied with the texture; `[255; 4]` means no change.
/// `_pad` holds flags: bit 0 ([`flags::ADDITIVE`]) draws the sprite with additive blending.
/// Within one layer, sprites draw in push order.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sprite {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub rot: f32,
    pub tex: u16,
    pub layer: u8,
    pub _pad: u8,
    pub rgba: [u8; 4],
}

impl Sprite {
    /// Convenience constructor: white, unrotated.
    pub const fn new(x: f32, y: f32, w: f32, h: f32, tex: u16, layer: u8) -> Self {
        Sprite { x, y, w, h, rot: 0.0, tex, layer, _pad: 0, rgba: [255; 4] }
    }
    pub const fn rot(mut self, r: f32) -> Self {
        self.rot = r;
        self
    }
    pub const fn rgba(mut self, c: [u8; 4]) -> Self {
        self.rgba = c;
        self
    }
    pub const fn alpha(mut self, a: u8) -> Self {
        self.rgba[3] = a;
        self
    }
    pub const fn additive(mut self) -> Self {
        self._pad |= flags::ADDITIVE;
        self
    }
}

/// Bits of `Sprite::_pad`.
pub mod flags {
    /// Add the sprite's light to what is behind it (glows, sparkles, shooting stars).
    pub const ADDITIVE: u8 = 1;
}

/// Draw layers, back to front.
pub mod layer {
    pub const FAR_FLAKES: u8 = 0;
    pub const PILES: u8 = 1;
    pub const MID_FLAKES: u8 = 2;
    pub const FESTIVE_BEHIND: u8 = 3;
    pub const NEAR_FLAKES: u8 = 4;
    pub const FRONT: u8 = 5;
    pub const COUNT: usize = 6;
}

/// Somewhere to put sprites. Implemented by the renderer and by test recorders.
pub trait SpriteSink {
    /// Queue one sprite for this frame. Must not allocate once warm.
    fn push(&mut self, s: Sprite);
    /// Register procedurally drawn art once, by key. Returns the same slot for the same key.
    /// `w`, `h` are pixel sizes. `rgba` is `w * h * 4` bytes, premultiplied alpha (like a CGContext with
    /// `premultipliedLast`), rows top to bottom. Draw art at 2x its point size for Retina.
    /// Returns [`crate::atlas::NO_SLOT`] if the atlas is full; sprites with that slot are skipped.
    fn atlas_slot(&mut self, key: &str, w: u32, h: u32, rgba: &[u8]) -> u16;
}

/// A sink that records into a Vec. Useful in tests for Festive and Play.
#[derive(Default)]
pub struct RecordingSink {
    pub sprites: Vec<Sprite>,
    pub slots: Vec<(String, u32, u32)>,
}

impl SpriteSink for RecordingSink {
    fn push(&mut self, s: Sprite) {
        self.sprites.push(s);
    }
    fn atlas_slot(&mut self, key: &str, w: u32, h: u32, rgba: &[u8]) -> u16 {
        assert_eq!(rgba.len(), (w * h * 4) as usize, "atlas_slot: rgba size mismatch for {key}");
        if let Some(i) = self.slots.iter().position(|(k, _, _)| k == key) {
            return (i + crate::atlas::builtin::COUNT as usize) as u16;
        }
        self.slots.push((key.to_string(), w, h));
        (self.slots.len() - 1 + crate::atlas::builtin::COUNT as usize) as u16
    }
}

const _: () = assert!(std::mem::size_of::<Sprite>() == 28);
