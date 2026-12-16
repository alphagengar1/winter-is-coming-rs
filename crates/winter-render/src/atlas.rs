//! Texture atlas bookkeeping: shelf packing, slot rectangles, and pending uploads.
//!
//! Pure Rust. The Metal side copies pending uploads into one shared GPU texture and then drops the
//! CPU pixels, so the atlas keeps no second copy of the art. Slots are append-only and stay at the
//! same pixel position forever; when the atlas is full it doubles its side and keeps every slot where
//! it was (the GPU copies the old texture into the top-left of the new one).

/// Returned by `atlas_slot` when the atlas cannot hold the art. Sprites with this slot are skipped.
pub const NO_SLOT: u16 = u16::MAX;

/// Built-in slots, filled by [`crate::textures::register_builtin`] in this order.
pub mod builtin {
    use winter_core::{FlakeSystem, PowderSystem};
    pub const SPECK: u16 = 0;
    pub const TUFT: u16 = SPECK + FlakeSystem::VARIANT_COUNTS[0] as u16;
    pub const LARGE: u16 = TUFT + FlakeSystem::VARIANT_COUNTS[1] as u16;
    pub const CRYSTAL: u16 = LARGE + FlakeSystem::VARIANT_COUNTS[2] as u16;
    pub const FRAGMENT: u16 = CRYSTAL + FlakeSystem::VARIANT_COUNTS[3] as u16;
    pub const SPARKLE: u16 = FRAGMENT + PowderSystem::FRAGMENT_VARIANTS as u16;
    pub const GLOW: u16 = SPARKLE + 1;
    pub const COUNT: u16 = GLOW + 1;
    const FIRST: [u16; 4] = [SPECK, TUFT, LARGE, CRYSTAL];

    /// Slot of flake kind `kind` (0...3), variant `variant` (clamped to the kind's variant count)
    #[inline(always)]
    pub fn flake(kind: u8, variant: u8) -> u16 {
        let k = (kind as usize).min(3);
        let n = FlakeSystem::VARIANT_COUNTS[k] as u16;
        FIRST[k] + (variant as u16).min(n - 1)
    }
    #[inline(always)]
    pub fn fragment(variant: u8) -> u16 {
        FRAGMENT + (variant as u16).min(PowderSystem::FRAGMENT_VARIANTS as u16 - 1)
    }
}

/// A slot's place in the atlas, in pixels.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SlotRect {
    pub x: u16,
    pub y: u16,
    pub w: u16,
    pub h: u16,
}

/// Pixels waiting to be copied into the GPU texture.
pub struct Upload {
    pub rect: SlotRect,
    /// Premultiplied RGBA8, rows top to bottom, `rect.w * rect.h * 4` bytes
    pub pixels: Vec<u8>,
}

#[derive(Clone, Copy, Debug)]
struct Shelf {
    y: u32,
    h: u32,
    x: u32,
}

pub struct Atlas {
    side: u32,
    max_side: u32,
    shelves: Vec<Shelf>,
    slots: Vec<SlotRect>,
    keys: Vec<(Box<str>, u16)>,
    pending: Vec<Upload>,
    /// Bumped whenever `side` grows
    generation: u32,
}

/// Empty pixels kept around every slot so linear filtering never bleeds a neighbour in
const GUTTER: u32 = 1;

impl Atlas {
    pub fn new(side: u32, max_side: u32) -> Self {
        Self {
            side,
            max_side: max_side.max(side),
            shelves: Vec::new(),
            slots: Vec::with_capacity(64),
            keys: Vec::with_capacity(64),
            pending: Vec::new(),
            generation: 0,
        }
    }
    pub fn side(&self) -> u32 {
        self.side
    }
    pub fn generation(&self) -> u32 {
        self.generation
    }
    pub fn slots(&self) -> &[SlotRect] {
        &self.slots
    }
    pub fn slot_count(&self) -> usize {
        self.slots.len()
    }
    pub fn has_pending(&self) -> bool {
        !self.pending.is_empty()
    }
    /// Hand the pending uploads to the GPU side. Their pixels are freed when the caller drops them.
    pub fn take_uploads(&mut self) -> Vec<Upload> {
        std::mem::take(&mut self.pending)
    }
    /// Slot already registered under `key`, if any
    pub fn lookup(&self, key: &str) -> Option<u16> {
        self.keys.iter().find(|(k, _)| &**k == key).map(|&(_, s)| s)
    }

    /// Register premultiplied RGBA8 art under `key`. Same key, same slot (the art is not replaced).
    pub fn insert(&mut self, key: &str, w: u32, h: u32, rgba: &[u8]) -> u16 {
        if let Some(s) = self.lookup(key) {
            return s;
        }
        if w == 0 || h == 0 || rgba.len() < (w * h * 4) as usize || self.slots.len() >= NO_SLOT as usize {
            return NO_SLOT;
        }
        let Some((x, y)) = self.place(w, h) else { return NO_SLOT };
        let rect = SlotRect { x: x as u16, y: y as u16, w: w as u16, h: h as u16 };
        let slot = self.slots.len() as u16;
        self.slots.push(rect);
        self.keys.push((key.into(), slot));
        self.pending.push(Upload { rect, pixels: rgba[..(w * h * 4) as usize].to_vec() });
        slot
    }

    fn place(&mut self, w: u32, h: u32) -> Option<(u32, u32)> {
        let (gw, gh) = (w + 2 * GUTTER, h + 2 * GUTTER);
        loop {
            // Best-fitting existing shelf: tall enough, least wasted height
            let mut best: Option<usize> = None;
            for (i, s) in self.shelves.iter().enumerate() {
                let fits = s.h >= gh && s.x + gw <= self.side && s.h <= gh + gh / 2 + 2;
                if fits && best.is_none_or(|b| self.shelves[b].h > s.h) {
                    best = Some(i);
                }
            }
            if let Some(i) = best {
                let s = &mut self.shelves[i];
                let at = (s.x + GUTTER, s.y + GUTTER);
                s.x += gw;
                return Some(at);
            }
            let top = self.shelves.last().map_or(0, |s| s.y + s.h);
            if top + gh <= self.side && gw <= self.side {
                self.shelves.push(Shelf { y: top, h: gh, x: gw });
                return Some((GUTTER, top + GUTTER));
            }
            if self.side >= self.max_side {
                return None;
            }
            self.side *= 2;
            self.generation += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn art(w: u32, h: u32) -> Vec<u8> {
        vec![255; (w * h * 4) as usize]
    }

    fn overlap(a: SlotRect, b: SlotRect) -> bool {
        a.x < b.x + b.w + 1 && b.x < a.x + a.w + 1 && a.y < b.y + b.h + 1 && b.y < a.y + a.h + 1
    }

    #[test]
    fn same_key_same_slot_and_one_upload() {
        let mut a = Atlas::new(64, 64);
        let s = a.insert("x", 8, 8, &art(8, 8));
        assert_eq!(a.insert("x", 8, 8, &art(8, 8)), s);
        assert_eq!(a.take_uploads().len(), 1);
        assert!(!a.has_pending());
    }

    #[test]
    fn slots_never_overlap_and_grow_keeps_positions() {
        let mut a = Atlas::new(32, 512);
        let mut rects = Vec::new();
        for i in 0..60 {
            let (w, h) = (6 + (i * 7) % 40, 5 + (i * 11) % 30);
            let s = a.insert(&format!("k{i}"), w, h, &art(w, h));
            assert_ne!(s, NO_SLOT);
            rects.push(a.slots()[s as usize]);
        }
        assert!(a.generation() > 0);
        for (i, r) in a.slots().iter().enumerate() {
            assert_eq!(*r, rects[i], "slot moved after growth");
            assert!((r.x + r.w) as u32 <= a.side() && (r.y + r.h) as u32 <= a.side());
            for q in &a.slots()[i + 1..] {
                assert!(!overlap(*r, *q), "{r:?} overlaps {q:?}");
            }
        }
    }

    #[test]
    fn full_atlas_returns_no_slot() {
        let mut a = Atlas::new(16, 16);
        assert_eq!(a.insert("big", 40, 40, &art(40, 40)), NO_SLOT);
        assert_eq!(a.insert("short", 4, 4, &art(4, 3)), NO_SLOT, "too few bytes");
    }
}
