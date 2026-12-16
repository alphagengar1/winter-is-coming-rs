//! Seedable random numbers and coherent noise.

/// Small, fast, seedable generator (SplitMix64) so simulations are reproducible in tests.
#[derive(Clone, Debug)]
pub struct SeededRng {
    state: u64,
}

impl SeededRng {
    pub fn new(seed: u64) -> Self {
        Self { state: seed.wrapping_add(0x9E37_79B9_7F4A_7C15) }
    }

    #[inline(always)]
    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Uniform in 0..1
    #[inline(always)]
    pub fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 * (1.0 / 9_007_199_254_740_992.0)
    }

    /// Uniform in a..b
    #[inline(always)]
    pub fn range(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.unit()
    }

    /// Uniform integer in 0..n (n > 0)
    #[inline(always)]
    pub fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

/// Coherent value noise. Output is in -1...1 and is continuous (C2) in every argument.
pub mod noise {
    #[inline(always)]
    fn hash(x: i64, y: i64, z: i64, seed: u64) -> f64 {
        let mut h = seed;
        h ^= (x as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        h ^= (y as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
        h ^= (z as u64).wrapping_mul(0x1656_67B1_9E37_79F9);
        h ^= h >> 31;
        h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
        h ^= h >> 29;
        h = h.wrapping_mul(0x94D0_49BB_1331_11EB);
        h ^= h >> 32;
        (h >> 11) as f64 * (2.0 / 9_007_199_254_740_992.0) - 1.0
    }

    #[inline(always)]
    fn fade(t: f64) -> f64 {
        t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
    }

    #[inline(always)]
    fn lerp(a: f64, b: f64, t: f64) -> f64 {
        a + (b - a) * t
    }

    pub fn value3(x: f64, y: f64, z: f64, seed: u64) -> f64 {
        let (fx, fy, fz) = (x.floor(), y.floor(), z.floor());
        let (ix, iy, iz) = (fx as i64, fy as i64, fz as i64);
        let (u, v, w) = (fade(x - fx), fade(y - fy), fade(z - fz));
        let x00 = lerp(hash(ix, iy, iz, seed), hash(ix + 1, iy, iz, seed), u);
        let x10 = lerp(hash(ix, iy + 1, iz, seed), hash(ix + 1, iy + 1, iz, seed), u);
        let x01 = lerp(hash(ix, iy, iz + 1, seed), hash(ix + 1, iy, iz + 1, seed), u);
        let x11 = lerp(hash(ix, iy + 1, iz + 1, seed), hash(ix + 1, iy + 1, iz + 1, seed), u);
        lerp(lerp(x00, x10, v), lerp(x01, x11, v), w)
    }

    pub fn value1(x: f64, seed: u64) -> f64 {
        value3(x, 0.5, 0.5, seed)
    }
}
