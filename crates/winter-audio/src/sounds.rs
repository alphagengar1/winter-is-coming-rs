//! The synthesized sounds, generated once and shared with the render thread.

use winter_core::synth;

/// Sample rate of every buffer and of the output stream
pub const SAMPLE_RATE: f64 = synth::SAMPLE_RATE;

/// Every sound the app plays, as 16-bit mono samples. 16 bits halve the memory of `f32` and are far
/// below audible resolution at these levels (about 1.6 MB in all instead of 3.2 MB).
pub struct Sounds {
    pub bells: Vec<Box<[i16]>>,
    pub shimmer: Box<[i16]>,
    pub wind: Box<[i16]>,
}

impl Sounds {
    /// Synthesizes every sound. Takes some tens of milliseconds; call once.
    pub fn generate(variants: usize) -> Self {
        Self {
            bells: (0..variants.max(1))
                .map(|v| to_i16(&synth::bell(v)))
                .collect(),
            shimmer: to_i16(&synth::shimmer_loop(4.0)),
            wind: to_i16(&synth::wind_loop(8.0)),
        }
    }

    /// Heap bytes held by the sample data
    pub fn bytes(&self) -> usize {
        let n: usize = self.bells.iter().map(|b| b.len()).sum::<usize>()
            + self.shimmer.len()
            + self.wind.len();
        n * std::mem::size_of::<i16>()
    }
}

pub(crate) const I16_SCALE: f32 = 1.0 / 32767.0;

fn to_i16(x: &[f32]) -> Box<[i16]> {
    x.iter()
        .map(|s| (s.clamp(-1.0, 1.0) * 32767.0).round() as i16)
        .collect()
}
