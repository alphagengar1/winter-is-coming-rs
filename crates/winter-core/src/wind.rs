//! Spatially varying air velocity.

use crate::random::noise;

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct WindParams {
    /// Prevailing horizontal wind (px/s, signed)
    pub mean: f64,
    /// Amplitude of the slowly swirling component (px/s)
    pub turbulence: f64,
    /// Peak extra speed inside a travelling gust (px/s)
    pub gust: f64,
}

impl WindParams {
    pub const fn new(mean: f64, turbulence: f64, gust: f64) -> Self {
        Self { mean, turbulence, gust }
    }
}

/// Coherent noise is evaluated on a coarse grid once per step and flakes sample it bilinearly, so the
/// per-flake cost is a handful of multiplications. The noise pattern is carried downwind over time and
/// gusts travel across the screen as broad fronts.
///
/// The grid stores `(u, v)` pairs side by side, so one sample touches two cache lines at most.
#[derive(Clone, Debug)]
pub struct WindField {
    cols: usize,
    rows: usize,
    uv: Vec<[f64; 2]>,
    drift: f64,
    origin_x: f64,
    origin_y: f64,
    pub seed: u64,
}

impl WindField {
    pub const CELL: f64 = 140.0;
    const MARGIN: usize = 1;

    pub fn new(width: f64, height: f64, seed: u64) -> Self {
        let mut w = Self { cols: 0, rows: 0, uv: Vec::new(), drift: 0.0, origin_x: 0.0, origin_y: 0.0, seed };
        w.resize(width, height);
        w
    }

    pub fn cols(&self) -> usize {
        self.cols
    }
    pub fn rows(&self) -> usize {
        self.rows
    }
    pub fn origin_x(&self) -> f64 {
        self.origin_x
    }
    pub fn origin_y(&self) -> f64 {
        self.origin_y
    }

    /// Cover a different region (displays were added, removed or rearranged)
    pub fn resize_region(&mut self, min_x: f64, min_y: f64, width: f64, height: f64) {
        self.origin_x = min_x;
        self.origin_y = min_y;
        self.resize(width, height);
    }

    pub fn resize(&mut self, width: f64, height: f64) {
        self.cols = (width / Self::CELL).ceil() as usize + 1 + 2 * Self::MARGIN;
        self.rows = (height / Self::CELL).ceil() as usize + 1 + 2 * Self::MARGIN;
        self.uv.clear();
        self.uv.resize(self.cols * self.rows, [0.0, 0.0]);
        self.uv.shrink_to_fit();
    }

    /// Recompute the grid for the given moment. `dt` only advances how far the pattern has been carried.
    pub fn update(&mut self, time: f64, dt: f64, p: WindParams) {
        self.drift += p.mean * dt * 0.6;
        // Direction factor that passes smoothly through zero when the prevailing wind turns around
        let dir = p.mean / (p.mean * p.mean + 25.0).sqrt();
        let cell = Self::CELL;
        let seed = self.seed;
        let drift = self.drift;
        for gy in 0..self.rows {
            let wy = self.origin_y + (gy as f64 - Self::MARGIN as f64) * cell;
            for gx in 0..self.cols {
                let wx = self.origin_x + (gx as f64 - Self::MARGIN as f64) * cell;
                let nx = (wx - drift) / 420.0;
                let ny = wy / 420.0;
                let broad = noise::value3(nx, ny, time * 0.11, seed);
                let fine = noise::value3(nx * 2.3, ny * 2.3, time * 0.23, seed ^ 0x51);
                let lift = noise::value3(nx + 31.7, ny - 12.3, time * 0.13, seed ^ 0xA7);
                let g = noise::value3((wx - drift * 2.5) / 1100.0, wy / 1600.0, time * 0.07, seed ^ 0xF3);
                // Only the upper lobes of the gust noise count, so gusts come and go with calm in between
                let mut gust = ((g - 0.1) / 0.5).clamp(0.0, 1.0);
                gust = gust * gust * (3.0 - 2.0 * gust);
                let k = gy * self.cols + gx;
                self.uv[k] = [
                    p.mean + (broad + 0.45 * fine) * p.turbulence + gust * p.gust * dir,
                    lift * p.turbulence * 0.3,
                ];
            }
        }
    }

    /// Air velocity at a point (px/s). Points outside the grid use the nearest edge value.
    #[inline(always)]
    pub fn sample(&self, x: f64, y: f64) -> (f64, f64) {
        let cell = Self::CELL;
        let mut fx = (x - self.origin_x) / cell + Self::MARGIN as f64;
        let mut fy = (y - self.origin_y) / cell + Self::MARGIN as f64;
        let max_x = (self.cols - 1) as f64 - 0.001;
        let max_y = (self.rows - 1) as f64 - 0.001;
        fx = if fx < 0.0 { 0.0 } else if fx > max_x { max_x } else { fx };
        fy = if fy < 0.0 { 0.0 } else if fy > max_y { max_y } else { fy };
        let ix = fx as usize;
        let iy = fy as usize;
        let tx = fx - ix as f64;
        let ty = fy - iy as f64;
        let c = self.cols;
        let k = iy * c + ix;
        let (a, b, d, e) = (self.uv[k], self.uv[k + 1], self.uv[k + c], self.uv[k + c + 1]);
        let u0 = a[0] + (b[0] - a[0]) * tx;
        let u1 = d[0] + (e[0] - d[0]) * tx;
        let v0 = a[1] + (b[1] - a[1]) * tx;
        let v1 = d[1] + (e[1] - d[1]) * tx;
        (u0 + (u1 - u0) * ty, v0 + (v1 - v0) * ty)
    }
}
