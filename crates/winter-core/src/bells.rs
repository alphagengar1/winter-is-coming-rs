//! Sleigh-bell timing and original synthesized sounds (no recordings, nothing licensed).

use crate::random::SeededRng;
use std::f64::consts::PI;

/// One bell to play.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BellEvent {
    /// Which synthesized variant
    pub variant: usize,
    /// 0...1 before the master volume
    pub gain: f64,
    /// -1 left ... 1 right
    pub pan: f64,
}

/// Turns cursor movement into sleigh-bell activity. Pure logic: it decides *when* and *how loud*;
/// playing the sounds is someone else's job.
///
/// There are two layers. A continuous, very quiet shimmer whose level follows how fast the cursor is
/// moving, with slow attack and release so it never clicks in or out. And single bells, earned by
/// distance travelled at speed, held back by a minimum gap and a token budget.
#[derive(Clone, Debug)]
pub struct BellSequencer {
    pub variants: usize,
    shimmer_gain: f64,
    tokens: f64,
    distance: f64,
    next_distance: f64,
    since_last: f64,
    gap: f64,
    last_variant: Option<usize>,
    rng: SeededRng,
}

impl BellSequencer {
    pub const MAX_TOKENS: f64 = 5.0;
    /// Speed (px/s) below which no single bell rings
    pub const BELL_SPEED: f64 = 260.0;

    pub fn new(variants: usize, seed: u64) -> Self {
        Self {
            variants: variants.max(1),
            shimmer_gain: 0.0,
            tokens: Self::MAX_TOKENS,
            distance: 0.0,
            next_distance: 700.0,
            since_last: 10.0,
            gap: 0.3,
            last_variant: None,
            rng: SeededRng::new(seed),
        }
    }

    /// 0...1 level for the shimmer layer
    pub fn shimmer_gain(&self) -> f64 {
        self.shimmer_gain
    }
    pub fn tokens(&self) -> f64 {
        self.tokens
    }

    /// Silence at once (effect switched off)
    pub fn reset(&mut self) {
        self.shimmer_gain = 0.0;
        self.distance = 0.0;
        self.since_last = 10.0;
    }

    /// Advance by `dt` with the cursor moving at `speed` px/s. `pan` is where the cursor is across the
    /// screen (-1...1). Returns a bell to play now, if any.
    pub fn step(&mut self, dt: f64, speed: f64, pan: f64) -> Option<BellEvent> {
        // Shimmer follows speed: nothing below a slow drift, full by a brisk sweep
        let mut target = ((speed - 60.0) / 840.0).clamp(0.0, 1.0);
        target = target * target * (3.0 - 2.0 * target);
        let tau = if target > self.shimmer_gain { 0.22 } else { 0.55 };
        self.shimmer_gain += (target - self.shimmer_gain) * (dt / tau).min(1.0);
        if self.shimmer_gain < 0.0005 {
            self.shimmer_gain = 0.0;
        }

        self.tokens = (self.tokens + 0.7 * dt).min(Self::MAX_TOKENS);
        self.since_last += dt;
        if speed <= Self::BELL_SPEED {
            self.distance = (self.distance - 300.0 * dt).max(0.0); // a pause forgets part of the run-up
            return None;
        }
        self.distance += speed * dt;
        if !(self.distance >= self.next_distance && self.since_last >= self.gap && self.tokens >= 1.0) {
            return None;
        }

        self.tokens -= 1.0;
        self.distance = 0.0;
        self.since_last = 0.0;
        self.next_distance = self.rng.range(520.0, 1150.0); // irregular spacing: no mechanical rhythm
        self.gap = self.rng.range(0.16, 0.42);
        let n = self.variants as u64;
        let mut v = self.rng.below(n) as usize;
        if Some(v) == self.last_variant {
            v = (v + 1 + self.rng.below((n - 1).max(1)) as usize) % self.variants;
        }
        self.last_variant = Some(v);
        let energy = (speed / 1800.0).min(1.0);
        let gain = (0.45 + 0.4 * energy) * self.rng.range(0.75, 1.0);
        let pan = (pan * 0.7 + self.rng.range(-0.15, 0.15)).clamp(-1.0, 1.0);
        Some(BellEvent { variant: v, gain, pan })
    }
}

/// A sleigh bell is a small metal shell with a loose pellet, so each "ring" is two or three tiny
/// strikes a few hundredths of a second apart, each exciting a handful of high, inharmonic partials
/// that die away quickly.
pub mod synth {
    use super::*;

    pub const SAMPLE_RATE: f64 = 44_100.0;

    #[allow(clippy::too_many_arguments)]
    fn strike(out: &mut [f32], start: f64, f0: f64, amp: f64, decay: f64, rng: &mut SeededRng, wrap: bool) {
        const RATIOS: [f64; 5] = [1.0, 1.52, 2.11, 2.83, 3.44];
        const AMPS: [f64; 5] = [1.0, 0.6, 0.45, 0.3, 0.2];
        let n = out.len();
        let len = (decay * 7.0 * SAMPLE_RATE) as usize;
        let s0 = (start * SAMPLE_RATE) as usize;
        for p in 0..RATIOS.len() {
            let f = f0 * RATIOS[p] * rng.range(0.995, 1.005);
            if f >= SAMPLE_RATE * 0.45 {
                continue;
            }
            let d = decay / (1.0 + p as f64 * 0.45);
            let phase = rng.range(0.0, 2.0 * PI);
            for k in 0..len {
                let mut i = s0 + k;
                if i >= n {
                    if wrap {
                        i %= n;
                    } else {
                        break;
                    }
                }
                let t = k as f64 / SAMPLE_RATE;
                // 1 ms attack so the strike has no click
                let attack = (t / 0.001).min(1.0);
                out[i] += (amp * AMPS[p] * attack * (-t / d).exp() * (2.0 * PI * f * t + phase).sin()) as f32;
            }
        }
    }

    fn normalize(out: &mut [f32], peak: f32) {
        let m = out.iter().fold(0f32, |m, s| m.max(s.abs()));
        if m <= 0.0 {
            return;
        }
        let g = peak / m;
        for s in out.iter_mut() {
            *s *= g;
        }
    }

    /// One bell, about 0.7 s. Variants differ in pitch, decay and the timing of the pellet's rattle.
    pub fn bell(variant: usize) -> Vec<f32> {
        let mut rng = SeededRng::new(0xBE11u64.wrapping_add((variant as u64).wrapping_mul(7919)));
        let mut out = vec![0f32; (0.7 * SAMPLE_RATE) as usize];
        let f0 = 2100.0 + 190.0 * (variant % 8) as f64 + rng.range(-40.0, 40.0);
        let decay = rng.range(0.07, 0.11);
        strike(&mut out, 0.0, f0, 1.0, decay, &mut rng, false);
        let (s, f) = (rng.range(0.018, 0.04), f0 * rng.range(0.99, 1.01));
        strike(&mut out, s, f, 0.55, decay * 0.9, &mut rng, false);
        if variant % 3 != 0 {
            let (s, f) = (rng.range(0.06, 0.1), f0 * rng.range(0.99, 1.01));
            strike(&mut out, s, f, 0.33, decay * 0.8, &mut rng, false);
        }
        // Fade the tail to exact silence
        let fade = (0.02 * SAMPLE_RATE) as usize;
        let len = out.len();
        for k in 0..fade {
            out[len - 1 - k] *= k as f32 / fade as f32;
        }
        normalize(&mut out, 0.5);
        out
    }

    /// A seamless loop of faint, scattered jingles: the bed that swells and fades with movement
    pub fn shimmer_loop(seconds: f64) -> Vec<f32> {
        let mut rng = SeededRng::new(0x5117);
        let mut out = vec![0f32; (seconds * SAMPLE_RATE) as usize];
        for _ in 0..(seconds * 9.0) as usize {
            let start = rng.range(0.0, seconds);
            let f0 = rng.range(3000.0, 5600.0);
            let amp = rng.range(0.15, 0.45);
            let decay = rng.range(0.03, 0.07);
            strike(&mut out, start, f0, amp, decay, &mut rng, true);
        }
        normalize(&mut out, 0.3);
        out
    }

    /// A seamless loop of soft wind: filtered noise with slow swells, quiet and without any tone
    pub fn wind_loop(seconds: f64) -> Vec<f32> {
        let mut rng = SeededRng::new(0x71D);
        let n = (seconds * SAMPLE_RATE) as usize;
        let fade_n = (0.5 * SAMPLE_RATE) as usize;
        let mut raw = vec![0f32; n + fade_n];
        let (mut a, mut b) = (0.0f64, 0.0f64);
        for (i, r) in raw.iter_mut().enumerate() {
            // Two one-pole low-pass stages: the hiss goes, a soft rush remains
            a += 0.045 * (rng.range(-1.0, 1.0) - a);
            b += 0.12 * (a - b);
            let t = i as f64 / SAMPLE_RATE;
            let swell = 0.7 + 0.3 * (2.0 * PI * t / seconds).sin() * (2.0 * PI * 3.0 * t / seconds + 1.0).sin();
            *r = (b * swell) as f32;
        }
        // Cross-fade the overhang into the start so the loop point is inaudible
        let mut out = raw[..n].to_vec();
        for k in 0..fade_n {
            let u = k as f32 / fade_n as f32;
            out[k] = out[k] * u + raw[n + k] * (1.0 - u);
        }
        normalize(&mut out, 0.5);
        out
    }
}
