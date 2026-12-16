//! Accumulated snow on one surface: a height map with one value per 3 px column.
//!
//! Snow is measured as area (px²): a column of height `h` holds `h * COL_W`. Every operation either
//! conserves that area or reports exactly how much it removed, so callers can turn it into powder.

use crate::random::noise;

#[derive(Clone, Debug)]
pub struct SnowField {
    min_x: f64,
    top_y: f64,
    width: f64,
    max_h: f64,
    pub seed: u64,
    /// Radius of the window's top corners (0 for the Dock and the ground)
    pub corner_radius: f64,
    h: Vec<f64>,
    /// How far the supporting edge sits below `top_y` in each column (0 or negative)
    base: Vec<f64>,
    /// Most snow each column can hold
    caps: Vec<f64>,
    /// How readily each column catches falling snow (about 0.45...1.5)
    catch_factor: Vec<f64>,
    /// False where a window in front covers this column. Hidden snow is kept, not deleted.
    visible: Vec<bool>,
    /// Changes whenever heights, visibility or geometry change; renderers compare it to skip work.
    version: u64,
    noise_origin: i64,
    sweep_right: bool,
    /// Reused by `slide`, so a jerk does not allocate
    scratch: Vec<f64>,
}

// Where one landing flake's snow goes, relative to the column it hit. Sums to 1.
const KERNEL_OFFSETS: [i64; 7] = [0, -1, 1, -2, 2, -3, 3];
const KERNEL_WEIGHTS: [f64; 7] = [0.26, 0.20, 0.20, 0.11, 0.11, 0.06, 0.06];

impl SnowField {
    pub const COL_W: f64 = 3.0;

    pub fn new(min_x: f64, top_y: f64, width: f64, max_h: f64, seed: u64, corner_radius: f64) -> Self {
        let n = Self::columns(width);
        let mut f = Self {
            min_x,
            top_y,
            width,
            max_h,
            seed,
            corner_radius,
            h: vec![0.0; n],
            base: Vec::new(),
            caps: Vec::new(),
            catch_factor: Vec::new(),
            visible: vec![true; n],
            version: 1,
            noise_origin: 0,
            sweep_right: true,
            scratch: Vec::new(),
        };
        f.make_profile(n);
        f
    }

    fn columns(width: f64) -> usize {
        ((width / Self::COL_W).ceil() as i64).max(1) as usize
    }

    /// Per-column cap, catch factor and base. All come from coherent noise along the surface, sampled
    /// in screen-anchored columns so the pattern stays put when the surface is resized.
    fn make_profile(&mut self, n: usize) {
        let (max_h, seed, origin, r) = (self.max_h, self.seed, self.noise_origin, self.corner_radius);
        self.caps.clear();
        self.caps.resize(n, 0.0);
        self.catch_factor.clear();
        self.catch_factor.resize(n, 1.0);
        self.base.clear();
        self.base.resize(n, 0.0);
        let cw = Self::COL_W;
        for i in 0..n {
            let edge = (i as f64 + 0.5).min(n as f64 - i as f64 - 0.5) * cw;
            let taper = ((edge + 3.0) / (max_h * 1.8)).min(1.0).sqrt();
            let u = (i as i64 + origin) as f64 * cw;
            // Three scales of unevenness: long swells, hummocks, and small lumps
            let broad = noise::value3(u / 140.0, 0.37, 0.5, seed);
            let mid = noise::value3(u / 55.0, 5.1, 0.5, seed ^ 0xABCD);
            let fine = noise::value3(u / 21.0, 9.7, 0.5, seed ^ 0x1234);
            let vary = (0.74 + 0.62 * (0.5 * broad + 0.3 * mid + 0.2 * fine)).max(0.42).min(1.0);
            self.caps[i] = max_h * taper * vary;
            // Wind leaves more snow in some places than others
            let drift = noise::value3(u / 80.0, 2.9, 0.5, seed ^ 0x7777);
            let ripple = noise::value3(u / 26.0, 7.3, 0.5, seed ^ 0x4242);
            self.catch_factor[i] = (0.95 + 0.9 * (0.65 * drift + 0.35 * ripple)).max(0.45).min(1.5);
            // Rounded corner: the ledge curves away. Snow follows it down until it is too steep to hold any.
            if r > 0.0 && edge < r && (n * 3) as i64 > (r as i64) * 4 {
                let drop = r - (r * r - (r - edge) * (r - edge)).sqrt();
                if drop > r * 0.45 {
                    self.caps[i] = 0.0;
                    self.base[i] = -r * 0.45;
                } else {
                    self.base[i] = -drop;
                    self.caps[i] *= 1.0 - drop / (r * 0.45) * 0.6;
                }
            }
        }
    }

    pub fn count(&self) -> usize {
        self.h.len()
    }
    pub fn min_x(&self) -> f64 {
        self.min_x
    }
    pub fn top_y(&self) -> f64 {
        self.top_y
    }
    pub fn width(&self) -> f64 {
        self.width
    }
    pub fn max_x(&self) -> f64 {
        self.min_x + self.width
    }
    pub fn max_h(&self) -> f64 {
        self.max_h
    }
    pub fn h(&self) -> &[f64] {
        &self.h
    }
    pub fn base(&self) -> &[f64] {
        &self.base
    }
    pub fn caps(&self) -> &[f64] {
        &self.caps
    }
    pub fn catch_factor(&self) -> &[f64] {
        &self.catch_factor
    }
    pub fn visible(&self) -> &[bool] {
        &self.visible
    }
    pub fn version(&self) -> u64 {
        self.version
    }

    /// Total snow held (px²), including hidden columns
    pub fn area(&self) -> f64 {
        self.h.iter().sum::<f64>() * Self::COL_W
    }

    #[inline(always)]
    pub fn col(&self, x: f64) -> Option<usize> {
        if !(x >= self.min_x) {
            return None;
        }
        let c = ((x - self.min_x) / Self::COL_W) as usize;
        (c < self.h.len()).then_some(c)
    }

    #[inline(always)]
    pub fn col_x(&self, c: usize) -> f64 {
        self.min_x + (c as f64 + 0.5) * Self::COL_W
    }

    #[inline(always)]
    pub fn surface(&self, c: usize) -> f64 {
        self.top_y + self.base[c] + self.h[c]
    }

    /// The surface follows its window; the snow rides along.
    pub fn move_to(&mut self, min_x: f64, top_y: f64) {
        if min_x == self.min_x && top_y == self.top_y {
            return;
        }
        self.min_x = min_x;
        self.top_y = top_y;
        self.version = self.version.wrapping_add(1);
    }

    /// Add `area` px² of snow around `x`. Returns how much stuck.
    ///
    /// Snow sticks less and less as a column nears its cap, so piles level off gradually. What does not
    /// stick is simply not deposited; it is the caller's loss to account for.
    pub fn deposit(&mut self, x: f64, area: f64) -> f64 {
        if !(area > 0.0) {
            return 0.0;
        }
        let Some(c) = self.col(x.max(self.min_x).min(self.max_x() - 0.001)) else { return 0.0 };
        let n = self.h.len() as i64;
        let mut stuck = 0.0;
        for k in 0..KERNEL_OFFSETS.len() {
            let i = c as i64 + KERNEL_OFFSETS[k];
            if i < 0 || i >= n {
                continue;
            }
            let i = i as usize;
            if !self.visible[i] {
                continue;
            }
            let cap = self.caps[i];
            if !(cap > 0.0) {
                continue;
            }
            let fill = self.h[i] / cap;
            let dh = (area * KERNEL_WEIGHTS[k] / Self::COL_W * self.catch_factor[i] * (1.0 - fill * fill)).min(cap - self.h[i]);
            if !(dh > 0.0) {
                continue;
            }
            self.h[i] += dh;
            stuck += dh;
        }
        if stuck > 0.0 {
            self.version = self.version.wrapping_add(1);
        }
        stuck * Self::COL_W
    }

    /// One pass of slumping: snow slides to the lower neighbour wherever the slope is steeper than
    /// `max_step` px per column. Conserves area exactly. Returns true while snow is still moving.
    pub fn relax_with(&mut self, max_step: f64, rate: f64) -> bool {
        let n = self.h.len();
        if n <= 1 {
            return false;
        }
        let mut moved = false;
        self.sweep_right = !self.sweep_right; // alternate direction so slumping has no left/right bias
        for k in 0..n - 1 {
            let i = if self.sweep_right { k } else { n - 2 - k };
            let d = self.h[i] - self.h[i + 1];
            let excess = d.abs() - max_step;
            if !(excess > 0.0) {
                continue;
            }
            let mut m = excess * rate;
            if d > 0.0 {
                m = m.min(self.h[i]).min((self.caps[i + 1] - self.h[i + 1]).max(0.0));
                self.h[i] -= m;
                self.h[i + 1] += m;
            } else {
                m = m.min(self.h[i + 1]).min((self.caps[i] - self.h[i]).max(0.0));
                self.h[i + 1] -= m;
                self.h[i] += m;
            }
            if m > 0.01 {
                moved = true;
            }
        }
        if moved {
            self.version = self.version.wrapping_add(1);
        }
        moved
    }

    pub fn relax(&mut self) -> bool {
        self.relax_with(1.5, 0.35)
    }

    /// Lower every column by `dh`. Returns the area removed.
    pub fn melt(&mut self, dh: f64) -> f64 {
        if !(dh > 0.0) {
            return 0.0;
        }
        let mut removed = 0.0;
        for h in self.h.iter_mut().filter(|h| **h > 0.0) {
            let r = h.min(dh);
            *h -= r;
            removed += r;
        }
        if removed > 0.0 {
            self.version = self.version.wrapping_add(1);
        }
        removed * Self::COL_W
    }

    /// Remove `fraction` of every column. `body` is told where each piece came from:
    /// (x, base y, height before removal, area removed, column was visible).
    pub fn shed(&mut self, fraction: f64, mut body: impl FnMut(f64, f64, f64, f64, bool)) {
        let f = fraction.max(0.0).min(1.0);
        if !(f > 0.0) {
            return;
        }
        let mut any = false;
        for i in 0..self.h.len() {
            if !(self.h[i] > 0.02) {
                continue;
            }
            let before = self.h[i];
            let r = before * f;
            self.h[i] = before - r;
            any = true;
            body(self.col_x(i), self.top_y + self.base[i], before, r * Self::COL_W, self.visible[i]);
        }
        if any {
            self.version = self.version.wrapping_add(1);
        }
    }

    pub fn clear(&mut self) {
        self.h.iter_mut().for_each(|h| *h = 0.0);
        self.version = self.version.wrapping_add(1);
    }

    /// Change how high this pile may grow (a user preference). Snow above the new limit is removed.
    pub fn set_max_h(&mut self, new_max_h: f64) {
        if new_max_h == self.max_h {
            return;
        }
        self.max_h = new_max_h;
        self.make_profile(self.h.len());
        for (h, cap) in self.h.iter_mut().zip(&self.caps) {
            if *h > *cap {
                *h = *cap;
            }
        }
        self.version = self.version.wrapping_add(1);
    }

    /// The surface changed width (window resized). Snow stays where it is on screen; columns that no
    /// longer exist, and snow above the new caps, are reported to `cut` as (x, y, area).
    pub fn resize(&mut self, new_min_x: f64, new_width: f64, mut cut: impl FnMut(f64, f64, f64)) {
        let shift = ((new_min_x - self.min_x) / Self::COL_W).round() as i64;
        let n = Self::columns(new_width);
        let mut nh = vec![0.0; n];
        for i in 0..self.h.len() {
            if !(self.h[i] > 0.0) {
                continue;
            }
            let j = i as i64 - shift;
            if j >= 0 && (j as usize) < n {
                nh[j as usize] = self.h[i];
            } else {
                cut(self.col_x(i), self.top_y + self.h[i] * 0.5, self.h[i] * Self::COL_W);
            }
        }
        self.noise_origin += shift; // keeps the cap pattern anchored on screen, not to the left edge
        self.min_x = new_min_x;
        self.width = new_width;
        self.make_profile(n);
        for j in 0..n {
            if nh[j] > self.caps[j] {
                cut(self.col_x(j), self.top_y + self.caps[j], (nh[j] - self.caps[j]) * Self::COL_W);
                nh[j] = self.caps[j];
            }
        }
        self.h = nh;
        self.visible.clear();
        self.visible.resize(n, true);
        self.visible.shrink_to_fit();
        self.version = self.version.wrapping_add(1);
    }

    /// Part of the snow lags behind when its window jerks sideways: `fraction` of every column moves
    /// `k` columns along the surface (positive = toward +x). Whatever is pushed off the end, or lands
    /// where there is no room for it, is reported to `cut` as (x, y, area).
    pub fn slide(&mut self, k: i64, fraction: f64, mut cut: impl FnMut(f64, f64, f64)) {
        let f = fraction.max(0.0).min(1.0);
        if k == 0 || !(f > 0.0) {
            return;
        }
        let n = self.h.len();
        let mut moved = std::mem::take(&mut self.scratch);
        moved.clear();
        moved.resize(n, 0.0);
        for i in 0..n {
            if !(self.h[i] > 0.0) {
                continue;
            }
            let m = self.h[i] * f;
            self.h[i] -= m;
            let j = i as i64 + k;
            if j >= 0 && (j as usize) < n {
                moved[j as usize] += m;
            } else {
                let edge = if j < 0 { 0 } else { n - 1 };
                cut(self.col_x(edge), self.top_y + self.base[i] + m * 0.5, m * Self::COL_W);
            }
        }
        for j in 0..n {
            if !(moved[j] > 0.0) {
                continue;
            }
            let room = (self.caps[j] - self.h[j]).max(0.0);
            let stay = room.min(moved[j]);
            self.h[j] += stay;
            if moved[j] > stay {
                cut(self.col_x(j), self.top_y + self.base[j] + self.h[j], (moved[j] - stay) * Self::COL_W);
            }
        }
        self.scratch = moved;
        self.version = self.version.wrapping_add(1);
    }

    // Visibility (occlusion by windows in front)

    pub fn set_all_visible(&mut self, v: bool) {
        self.visible.iter_mut().for_each(|x| *x = v);
        self.version = self.version.wrapping_add(1);
    }

    /// Mark the columns whose centre lies in `from_x..to_x` as hidden or visible
    pub fn set_visible(&mut self, v: bool, from_x: f64, to_x: f64) {
        if !(to_x > self.min_x) || !(from_x < self.max_x()) {
            return;
        }
        let c0 = (((from_x - self.min_x) / Self::COL_W - 0.5).ceil() as i64).max(0);
        let c1 = (self.h.len() as i64 - 1).min(((to_x - self.min_x) / Self::COL_W - 0.5).ceil() as i64 - 1);
        if c0 > c1 {
            return;
        }
        for i in c0 as usize..=c1 as usize {
            self.visible[i] = v;
        }
        self.version = self.version.wrapping_add(1);
    }

    // Direct edits used by Play mode (snowballs)

    /// Take `fraction` of one column's snow; returns the height taken
    pub fn take(&mut self, c: usize, fraction: f64) -> f64 {
        let t = self.h[c] * fraction.max(0.0).min(1.0);
        if !(t > 0.0) {
            return 0.0;
        }
        self.h[c] -= t;
        self.version = self.version.wrapping_add(1);
        t
    }

    /// Add height to one column, limited by its cap; returns the height added
    pub fn add_height(&mut self, c: usize, dh: f64) -> f64 {
        let a = dh.max(0.0).min(self.caps[c] - self.h[c]);
        if !(a > 0.0) {
            return 0.0;
        }
        self.h[c] += a;
        self.version = self.version.wrapping_add(1);
        a
    }
}
