//! What falls in a season other than winter: leaves, petals, rain, confetti.
//!
//! A `FallSpec` is plain numbers that can sit in a `static`. `FlakeSystem::set_fall` switches a flake
//! system from snow to the pieces described here; the pieces are stored as `Flake`s, so depth layers,
//! wind, the cursor wake and landing work the way they do for snow.
//!
//! Where a field holds two numbers they are either "far to near" (the value for the most distant
//! piece, then for the closest) or "lowest, highest" (each piece gets a random value in between).

/// One kind of piece in the mix.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PieceSpec {
    /// Share of the mix
    pub weight: f64,
    /// Nominal radius in px, far to near
    pub radius: [f64; 2],
    /// Opacity, far to near
    pub alpha: [f64; 2],
    /// Fall speed in px/s, far to near
    pub terminal: [f64; 2],
    /// How quickly it takes up the air's speed, per second
    pub response: f64,
    /// Side-to-side speed in px/s (lowest, highest)
    pub sway: [f64; 2],
    /// How fast it swings from side to side, radians per second (lowest, highest)
    pub sway_freq: [f64; 2],
    /// 0...1: how much the fall slows while it glides sideways (a leaf's zigzag)
    pub lift: f64,
    /// Steady turning, radians per second (lowest, highest; the direction is random)
    pub spin: [f64; 2],
    /// Radians: it also rocks back and forth by this much, in time with the sway
    pub rock: f64,
    /// How many pictures
    pub variants: u8,
    /// How many colours
    pub tints: u8,
}

/// What happens when a piece reaches a surface
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Landing {
    /// It adds to the pile on that surface, like snow
    Pile,
    /// It is gone, and the place is recorded so a splash can be drawn there
    Splash,
    /// It is gone
    Vanish,
}

/// Everything a flake system needs to know about what falls.
#[derive(Clone, Copy, Debug)]
pub struct FallSpec {
    /// At most 4 (any more are never used); the position in this list is the piece's `Flake::kind`
    pub pieces: &'static [PieceSpec],
    pub landing: Landing,
    /// Pile area per landing = weather.accumulation * area * size (snow uses 2.0)
    pub area: f64,
    /// Share of far pieces that fall in front of windows (snow uses 0.25). The flake system reads
    /// this share from `FlakeEnvironment::foreground_fraction`; whoever fills that in copies it from here.
    pub front: f64,
}

impl FallSpec {
    /// A flake's `kind` indexes four looks, so only the first four pieces are ever used
    pub const MAX_PIECES: usize = 4;

    /// The pieces that can be picked
    pub fn used_pieces(&self) -> &'static [PieceSpec] {
        &self.pieces[..self.pieces.len().min(Self::MAX_PIECES)]
    }

    /// Mean of 1 / fall speed over the mix and the depth range. Screen height times this is how long
    /// an average piece stays in the air, which turns a target count into a spawn rate (snow has a
    /// fixed number for the same job).
    ///
    /// A piece with lift sinks at `terminal * (1 - lift * sin(phase)^2)`, which over a full sway is
    /// `terminal * (1 - lift / 2)` on average, so it counts as that much slower.
    pub fn mean_inverse_speed(&self) -> f64 {
        let mut total = 0.0;
        let mut sum = 0.0;
        for p in self.used_pieces() {
            let (far, near) = (p.terminal[0], p.terminal[1]);
            if !(p.weight > 0.0) || !(far > 0.0) || !(near > 0.0) {
                continue;
            }
            // Mean of 1 / speed while the speed runs evenly from `far` to `near`
            let inverse = if (near - far).abs() < 1e-9 { 1.0 / far } else { (near / far).ln() / (near - far) };
            let glide = 1.0 - 0.5 * p.lift.max(0.0).min(1.0);
            total += p.weight;
            sum += p.weight * inverse / glide;
        }
        // Nothing that can fall: any positive number will do, nothing is spawned anyway
        if total > 0.0 { sum / total } else { 0.02 }
    }
}
