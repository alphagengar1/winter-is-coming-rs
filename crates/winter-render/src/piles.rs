//! Snow piles, ported from `PileRenderer.swift`.
//!
//! Each pile is one quad. Its data is one row of texels, one per 3 px column plus padding: R = top of
//! the snow, G = how far its underside sits below the surface line (deeper inside a rounded window
//! corner), B = visible. The fragment shader turns that row into a mound with an antialiased outline,
//! soft shading toward the base, a faint grain and a thin cool halo. A pile whose `SnowField::version()`
//! has not changed is not re-encoded.
//!
//! Other seasons use the same quads and the same rows. Only the shader's fill differs: it lays single
//! pieces (leaves, petals, confetti) on the shape instead of a smooth drift (see `PileLook`).
//!
//! The rows live in per-frame GPU buffers (one per frame in flight). Each pile remembers which version
//! it last wrote into each of those buffers, so a change is written once per buffer and never while the
//! GPU may still read it.

use winter_core::{Rect, SnowField, Surface, SurfaceKind, SurfaceManager};

pub const SPRITE_H: f32 = 80.0;
/// How far below the surface line the quad starts (room for rounded corners)
pub const BASE: f32 = 16.0;
/// Extra texels either side for snow that bulges past a square edge
pub const PAD: usize = 2;
pub const TOP_BIAS: f64 = 16.0;
pub const TOP_RANGE: f64 = 72.0;
pub const UNDER_RANGE: f64 = 24.0;
/// Frames in flight; one data buffer each
pub const SLOTS: usize = 3;

/// One pile quad for the GPU. Matches `PileInstance` in the shader.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PileInstance {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    /// First texel of this pile's row in the data buffer
    pub offset: u32,
    pub texels: u32,
    /// A number of the pile's own, the same for as long as its surface lives. A pile of pieces
    /// arranges them from it, so two piles do not show the same arrangement. Snow does not use it.
    pub seed: u32,
    pub _pad: u32,
}

/// The pile's own number, from its surface id
fn seed_of(id: i64) -> u32 {
    let h = (id as u64).wrapping_add(0x9e37_79b9_7f4a_7c15).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    (h ^ (h >> 31)) as u32
}

#[derive(Clone, Copy, Debug)]
struct Entry {
    id: i64,
    offset: u32,
    texels: u32,
    /// `version + 1` last written into each slot's buffer; 0 = nothing valid there
    written: [u64; SLOTS],
    /// `version + 1` seen by the last plan, to tell whether the snow changed
    seen: u64,
    stamp: u64,
}

#[derive(Default)]
pub struct PileSet {
    entries: Vec<Entry>,
    instances: Vec<PileInstance>,
    /// Last frame's instances, to tell whether anything moved
    prev: Vec<PileInstance>,
    /// Surface id of each instance
    ids: Vec<i64>,
    /// Texels each slot's data buffer must hold
    capacity: usize,
    used: usize,
    stamp: u64,
    /// The last plan differs from the one before (a pile's snow changed, or it moved, appeared or left)
    changed: bool,
}

/// Does the pile reach into `view`?
fn on_view(f: &SnowField, view: &Rect) -> bool {
    f.max_x() > view.min_x
        && f.min_x() < view.max_x()
        && f.top_y() + f.max_h() > view.min_y
        && f.top_y() - (BASE as f64) < view.max_y()
}

fn for_each_shown(surfaces: &SurfaceManager, mut f: impl FnMut(&Surface)) {
    for s in surfaces.windows() {
        f(s);
    }
    for s in surfaces.limbo() {
        f(s);
    }
    if let Some(d) = surfaces.dock() {
        if d.on_screen() {
            f(d);
        }
    }
    for g in surfaces.grounds() {
        f(g);
    }
}

impl PileSet {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn instances(&self) -> &[PileInstance] {
        &self.instances
    }
    /// Texels each data buffer must hold after [`PileSet::plan`]
    pub fn capacity(&self) -> usize {
        self.capacity
    }
    pub fn changed(&self) -> bool {
        self.changed
    }
    /// A slot's data buffer was replaced: everything must be written into it again
    pub fn invalidate_slot(&mut self, slot: usize) {
        for e in &mut self.entries {
            e.written[slot] = 0;
        }
    }
    /// Forget every pile (display went idle)
    pub fn clear(&mut self) {
        self.instances = Vec::new();
        self.prev = Vec::new();
        self.ids = Vec::new();
        self.entries = Vec::new();
        self.used = 0;
        self.changed = true;
    }

    /// Step 1 of a frame: decide which piles show on `view` and where their rows live.
    /// Afterwards make sure the slot's data buffer holds [`PileSet::capacity`] texels.
    pub fn plan(&mut self, surfaces: &SurfaceManager, view: Rect) {
        self.stamp += 1;
        let stamp = self.stamp;
        std::mem::swap(&mut self.instances, &mut self.prev);
        self.instances.clear();
        self.ids.clear();
        let mut snow_changed = false;
        let (entries, instances, ids) = (&mut self.entries, &mut self.instances, &mut self.ids);
        for_each_shown(surfaces, |s| {
            let f = &s.field;
            if !on_view(f, &view) {
                return;
            }
            let texels = (f.count() + 2 * PAD) as u32;
            match entries.iter_mut().find(|e| e.id == s.id) {
                Some(e) => {
                    if e.texels != texels {
                        // Width changed: it needs a fresh row
                        *e = Entry { id: s.id, offset: u32::MAX, texels, written: [0; SLOTS], seen: 0, stamp };
                    }
                    e.stamp = stamp;
                    let v = f.version() + 1;
                    snow_changed |= e.seen != v;
                    e.seen = v;
                }
                None => entries.push(Entry {
                    id: s.id,
                    offset: u32::MAX,
                    texels,
                    written: [0; SLOTS],
                    seen: f.version() + 1,
                    stamp,
                }),
            }
            ids.push(s.id);
            instances.push(PileInstance {
                x: (f.min_x() - PAD as f64 * SnowField::COL_W) as f32,
                y: f.top_y() as f32 - BASE,
                w: (texels as f64 * SnowField::COL_W) as f32,
                h: SPRITE_H,
                offset: u32::MAX,
                texels,
                seed: seed_of(s.id),
                _pad: 0,
            });
        });
        self.entries.retain(|e| e.stamp == stamp);
        // Give new rows space at the end; when that runs out, lay everything out again
        let mut need_pack = false;
        for e in &mut self.entries {
            if e.offset == u32::MAX {
                if self.used + e.texels as usize <= self.capacity {
                    e.offset = self.used as u32;
                    self.used += e.texels as usize;
                } else {
                    need_pack = true;
                }
            }
        }
        if need_pack {
            self.pack();
        }
        for (inst, id) in self.instances.iter_mut().zip(&self.ids) {
            inst.offset = self.entries.iter().find(|e| e.id == *id).map_or(0, |e| e.offset);
        }
        self.changed = snow_changed || self.instances != self.prev;
    }

    /// Lay every live row out again from offset 0, growing the buffers if needed
    fn pack(&mut self) {
        let total: usize = self.entries.iter().map(|e| e.texels as usize).sum();
        if total > self.capacity {
            self.capacity = (total + total / 2).next_power_of_two().max(1024);
        }
        let mut at = 0u32;
        for e in &mut self.entries {
            e.offset = at;
            e.written = [0; SLOTS];
            at += e.texels;
        }
        self.used = at as usize;
    }

    /// Step 2 of a frame: write every pile whose row in `slot`'s buffer is stale. `data` is that
    /// buffer (at least [`PileSet::capacity`] texels). Returns how many piles were written.
    pub fn write(&mut self, surfaces: &SurfaceManager, slot: usize, data: &mut [[u8; 4]]) -> usize {
        let mut n = 0;
        for e in &mut self.entries {
            let Some(s) = surfaces.surface(e.id) else { continue };
            let v = s.field.version() + 1;
            if e.written[slot] == v {
                continue;
            }
            let row = &mut data[e.offset as usize..(e.offset + e.texels) as usize];
            encode(&s.field, s.kind == SurfaceKind::Window && s.field.corner_radius < 1.0, row);
            e.written[slot] = v;
            n += 1;
        }
        n
    }
}

#[inline(always)]
fn byte(v: f64) -> u8 {
    (v * 255.0).round().clamp(0.0, 255.0) as u8
}

/// Encode one pile row. `row.len()` must be `f.count() + 2 * PAD`.
pub fn encode(f: &SnowField, overhang: bool, row: &mut [[u8; 4]]) {
    let count = f.count();
    let (h, base, caps, vis) = (f.h(), f.base(), f.caps(), f.visible());
    if count == 0 {
        row.fill([0, 0, 0, 255]);
        return;
    }
    // Snow at each end, averaged over two columns, drives the bulge past a square edge
    let left = if count > 1 { (h[0] + h[1]) * 0.5 } else { h[0] };
    let right = if count > 1 { (h[count - 1] + h[count - 2]) * 0.5 } else { h[0] };
    for (t, px) in row.iter_mut().enumerate() {
        let i = t as i64 - PAD as i64;
        let (mut top, mut under, mut visible) = (0.0, 0.0, true);
        if i >= 0 && (i as usize) < count {
            let i = i as usize;
            // Light smoothing so the outline is a curve, not a staircase of columns
            let a = h[i.saturating_sub(1)];
            let c = h[(i + 1).min(count - 1)];
            let hh = if caps[i] > 0.0 { (a + 2.0 * h[i] + c) * 0.25 } else { 0.0 };
            top = base[i] + hh;
            under = -base[i];
            visible = vis[i];
            if overhang {
                if i == 0 {
                    under += (left * 0.4).min(3.0) * 0.6;
                }
                if i == count - 1 {
                    under += (right * 0.4).min(3.0) * 0.6;
                }
            }
        } else if overhang {
            let edge = if i < 0 { left } else { right };
            let far = i < -1 || i > count as i64;
            top = edge * if far { 0.28 } else { 0.74 };
            under = (edge * 0.4).min(3.0) * if far { 0.4 } else { 1.0 };
            visible = vis[if i < 0 { 0 } else { count - 1 }];
        }
        *px = [byte((top + TOP_BIAS) / TOP_RANGE), byte(under / UNDER_RANGE), if visible { 255 } else { 0 }, 255];
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use winter_core::{DisplayInfo, WindowInfo};

    fn world() -> SurfaceManager {
        SurfaceManager::new(&[DisplayInfo { id: 1, rect: Rect::new(0.0, 0.0, 600.0, 400.0) }], 7)
    }

    fn data(p: &PileSet) -> Vec<[u8; 4]> {
        vec![[0; 4]; p.capacity()]
    }

    #[test]
    fn ground_is_planned_written_once_per_slot() {
        let sm = world();
        let mut p = PileSet::new();
        p.plan(&sm, Rect::new(0.0, 0.0, 600.0, 400.0));
        assert_eq!(p.instances().len(), 1);
        assert!(p.changed());
        let inst = p.instances()[0];
        assert_eq!(inst.texels as usize, sm.ground().field.count() + 2 * PAD);
        let mut d = data(&p);
        assert_eq!(p.write(&sm, 0, &mut d), 1);
        assert_eq!(p.write(&sm, 0, &mut d), 0, "unchanged pile is not rewritten");
        assert_eq!(p.write(&sm, 1, &mut d), 1, "each frame buffer gets its own copy");
        p.plan(&sm, Rect::new(0.0, 0.0, 600.0, 400.0));
        assert!(!p.changed(), "nothing moved");
        let mut sm = sm;
        let g = sm.ground().id;
        sm.surface_mut(g).unwrap().field.deposit(100.0, 50.0);
        p.plan(&sm, Rect::new(0.0, 0.0, 600.0, 400.0));
        assert!(p.changed(), "new snow is a change");
        assert_eq!(p.write(&sm, 0, &mut d), 1);
    }

    #[test]
    fn piles_off_the_view_are_dropped() {
        let sm = world();
        let mut p = PileSet::new();
        p.plan(&sm, Rect::new(5000.0, 0.0, 100.0, 100.0));
        assert!(p.instances().is_empty());
    }

    #[test]
    fn rows_never_overlap_after_windows_come_and_go() {
        let mut sm = world();
        let mut powder = winter_core::PowderSystem::new(64, 1);
        let view = Rect::new(0.0, 0.0, 600.0, 400.0);
        let mut p = PileSet::new();
        for round in 0..6 {
            let wins: Vec<WindowInfo> = (0..(round % 4 + 1))
                .map(|k| WindowInfo::new(10 + k as i64 + round as i64 * 2, Rect::new(20.0 + 60.0 * k as f64, 50.0, 90.0 + 40.0 * k as f64, 200.0)))
                .collect();
            sm.update(&wins, 1.0 / 60.0, round as f64, &mut powder, |_, _| winter_core::VanishDecision::Drop);
            p.plan(&sm, view);
            assert!(p.instances().len() >= 2, "ground plus at least one window");
            let mut spans: Vec<(u32, u32)> = p.instances().iter().map(|i| (i.offset, i.offset + i.texels)).collect();
            spans.sort();
            for w in spans.windows(2) {
                assert!(w[0].1 <= w[1].0, "rows overlap: {spans:?}");
            }
            assert!(spans.last().map_or(0, |s| s.1) as usize <= p.capacity());
            let mut d = data(&p);
            p.write(&sm, 0, &mut d);
        }
    }

    #[test]
    fn encodes_height_and_visibility() {
        let mut f = SnowField::new(0.0, 100.0, 30.0, 40.0, 1, 0.0);
        let mut row = vec![[0u8; 4]; f.count() + 2 * PAD];
        encode(&f, true, &mut row);
        // Empty field: top at bias, nothing under
        assert_eq!(row[PAD + 3][0], byte(TOP_BIAS / TOP_RANGE));
        for _ in 0..200 {
            f.deposit(15.0, 30.0);
        }
        encode(&f, true, &mut row);
        assert!(row[PAD + 5][0] > byte(TOP_BIAS / TOP_RANGE), "snow raises the top");
        assert!(row.iter().all(|p| p[2] == 255 && p[3] == 255));
    }
}

const _: () = assert!(std::mem::size_of::<PileInstance>() == 32);
const _: () = assert!(std::mem::size_of::<crate::atlas::SlotRect>() == 8);
