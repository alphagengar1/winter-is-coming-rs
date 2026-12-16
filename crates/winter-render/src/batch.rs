//! Per-frame sprite collection, bucketed by layer so no sort is needed.

use crate::atlas::NO_SLOT;
use crate::sprite::{layer, Sprite};

pub struct SpriteBatch {
    layers: [Vec<Sprite>; layer::COUNT],
}

impl SpriteBatch {
    pub fn with_capacity(per_layer: usize) -> Self {
        Self { layers: std::array::from_fn(|_| Vec::with_capacity(per_layer)) }
    }
    #[inline(always)]
    pub fn push(&mut self, s: Sprite) {
        if s.tex == NO_SLOT || s.rgba[3] == 0 && s._pad & crate::sprite::flags::ADDITIVE == 0 {
            return;
        }
        let l = (s.layer as usize).min(layer::COUNT - 1);
        self.layers[l].push(s);
    }
    pub fn clear(&mut self) {
        for l in &mut self.layers {
            l.clear();
        }
    }
    pub fn len(&self) -> usize {
        self.layers.iter().map(Vec::len).sum()
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    pub fn layer(&self, l: usize) -> &[Sprite] {
        &self.layers[l]
    }
    /// Copy every layer, back to front, into `out`. Returns where each layer starts (plus the end).
    /// `out` must hold at least `len()` sprites.
    pub fn write_ordered(&self, out: &mut [Sprite]) -> [u32; layer::COUNT + 1] {
        let mut starts = [0u32; layer::COUNT + 1];
        let mut at = 0usize;
        for (i, l) in self.layers.iter().enumerate() {
            starts[i] = at as u32;
            out[at..at + l.len()].copy_from_slice(l);
            at += l.len();
        }
        starts[layer::COUNT] = at as u32;
        starts
    }
    /// Drop the extra capacity a busy moment left behind (call when the display goes idle)
    pub fn shrink(&mut self, per_layer: usize) {
        for l in &mut self.layers {
            l.shrink_to(per_layer);
        }
    }
}

/// A bare batch has no atlas: `atlas_slot` always answers [`NO_SLOT`]. Register art through
/// a renderer `Frame` or `Gpu::atlas_slot` instead.
impl crate::sprite::SpriteSink for SpriteBatch {
    #[inline(always)]
    fn push(&mut self, s: Sprite) {
        SpriteBatch::push(self, s);
    }
    fn atlas_slot(&mut self, _key: &str, _w: u32, _h: u32, _rgba: &[u8]) -> u16 {
        NO_SLOT
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orders_by_layer_then_push_order() {
        let mut b = SpriteBatch::with_capacity(4);
        b.push(Sprite::new(1.0, 0.0, 1.0, 1.0, 0, 4));
        b.push(Sprite::new(2.0, 0.0, 1.0, 1.0, 0, 0));
        b.push(Sprite::new(3.0, 0.0, 1.0, 1.0, 0, 4));
        b.push(Sprite::new(4.0, 0.0, 1.0, 1.0, 0, 9)); // clamped to the front layer
        b.push(Sprite::new(5.0, 0.0, 1.0, 1.0, NO_SLOT, 0)); // skipped
        b.push(Sprite::new(6.0, 0.0, 1.0, 1.0, 0, 0).alpha(0)); // invisible, skipped
        let mut out = [Sprite::default(); 8];
        let starts = b.write_ordered(&mut out);
        let xs: Vec<f32> = out[..b.len()].iter().map(|s| s.x).collect();
        assert_eq!(xs, [2.0, 1.0, 3.0, 4.0]);
        assert_eq!(starts, [0, 1, 1, 1, 1, 3, 4]);
    }
}
