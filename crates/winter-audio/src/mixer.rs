//! The lock-free mixer. The main thread writes targets into [`Control`] with atomics; the render
//! thread reads them in [`Mixer::render`]. No locks, no allocation, no system calls on the render
//! thread.

use crate::sounds::{Sounds, I16_SCALE, SAMPLE_RATE};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

/// Number of bell voices. Each voice plays one bell at a time; a new bell on a busy voice restarts it.
pub const VOICES: usize = 4;

#[derive(Default)]
struct AtomicF32(AtomicU32);
impl AtomicF32 {
    fn set(&self, v: f32) {
        self.0.store(v.to_bits(), Ordering::Relaxed)
    }
    fn get(&self) -> f32 {
        f32::from_bits(self.0.load(Ordering::Relaxed))
    }
}

#[derive(Default)]
struct VoiceSlot {
    /// Bumped (with release ordering) after the other fields are written: one bump is one bell
    serial: AtomicU32,
    variant: AtomicU32,
    gain: AtomicF32,
    pan: AtomicF32,
}

/// Values shared between the main thread and the render thread
#[derive(Default)]
pub struct Control {
    shimmer: AtomicF32,
    wind: AtomicF32,
    master: AtomicF32,
    voices: [VoiceSlot; VOICES],
}

impl Control {
    pub fn new(master: f32) -> Self {
        let c = Self::default();
        c.master.set(master);
        c
    }
    /// Linear gain of the shimmer loop (the render thread glides to it)
    pub fn set_shimmer(&self, g: f32) {
        self.shimmer.set(g.max(0.0))
    }
    /// Linear gain of the wind loop (the render thread glides to it)
    pub fn set_wind(&self, g: f32) {
        self.wind.set(g.max(0.0))
    }
    pub fn set_master(&self, g: f32) {
        self.master.set(g.max(0.0))
    }
    /// Start `variant` on `voice` from its beginning, at linear `gain`, `pan` -1 left ... 1 right
    pub fn trigger(&self, voice: usize, variant: usize, gain: f32, pan: f32) {
        let s = &self.voices[voice % VOICES];
        s.variant.store(variant as u32, Ordering::Relaxed);
        s.gain.set(gain.max(0.0));
        s.pan.set(pan.clamp(-1.0, 1.0));
        s.serial.fetch_add(1, Ordering::Release);
    }
}

#[derive(Clone, Copy, Default)]
struct Voice {
    seen: u32,
    playing: bool,
    variant: usize,
    pos: usize,
    left: f32,
    right: f32,
}

/// Render-thread state. Owned by the output callback.
pub struct Mixer {
    control: Arc<Control>,
    sounds: Arc<Sounds>,
    voices: [Voice; VOICES],
    shimmer_pos: usize,
    wind_pos: usize,
    shimmer_gain: f32,
    wind_gain: f32,
    master_gain: f32,
    /// One-pole glide per sample: about 20 ms, so gain changes never click
    glide: f32,
}

impl Mixer {
    pub fn new(control: Arc<Control>, sounds: Arc<Sounds>) -> Self {
        let mut voices = [Voice::default(); VOICES];
        // Bells triggered before the output existed are not replayed
        for (v, s) in voices.iter_mut().zip(&control.voices) {
            v.seen = s.serial.load(Ordering::Acquire);
        }
        Self {
            control,
            sounds,
            voices,
            shimmer_pos: 0,
            wind_pos: 0,
            shimmer_gain: 0.0,
            wind_gain: 0.0,
            master_gain: 0.0,
            glide: 1.0 - (-1.0 / (0.02 * SAMPLE_RATE)).exp() as f32,
        }
    }

    /// Fill `out` with interleaved stereo frames (L, R, L, R ...). Returns true when the block is
    /// pure silence.
    pub fn render(&mut self, out: &mut [f32]) -> bool {
        let c = &*self.control;
        let snd = &*self.sounds;
        for (v, s) in self.voices.iter_mut().zip(&c.voices) {
            let serial = s.serial.load(Ordering::Acquire);
            if serial != v.seen {
                v.seen = serial;
                v.variant = s.variant.load(Ordering::Relaxed) as usize % snd.bells.len();
                v.pos = 0;
                v.playing = true;
                // Balance law, like a mono source panned in a stereo mixer: full level in both
                // channels at centre, the far side fades out as the pan moves over
                let (g, p) = (s.gain.get(), s.pan.get());
                v.left = g * (1.0 - p).min(1.0);
                v.right = g * (1.0 + p).min(1.0);
            }
        }
        let (shimmer_t, wind_t, master_t) = (c.shimmer.get(), c.wind.get(), c.master.get());
        let k = self.glide;
        let (sh, wi) = (&snd.shimmer[..], &snd.wind[..]);
        let mut silent = true;
        for frame in out.chunks_exact_mut(2) {
            self.shimmer_gain += (shimmer_t - self.shimmer_gain) * k;
            self.wind_gain += (wind_t - self.wind_gain) * k;
            self.master_gain += (master_t - self.master_gain) * k;
            let mut mono = 0.0f32;
            if self.shimmer_gain > 1e-5 {
                mono += sh[self.shimmer_pos] as f32 * I16_SCALE * self.shimmer_gain;
            }
            if self.wind_gain > 1e-5 {
                mono += wi[self.wind_pos] as f32 * I16_SCALE * self.wind_gain;
            }
            // The loops keep their place while silent, so a swell resumes mid-loop like a player node
            self.shimmer_pos = (self.shimmer_pos + 1) % sh.len();
            self.wind_pos = (self.wind_pos + 1) % wi.len();
            let (mut l, mut r) = (mono, mono);
            for v in self.voices.iter_mut().filter(|v| v.playing) {
                let b = &snd.bells[v.variant];
                let x = b[v.pos] as f32 * I16_SCALE;
                l += x * v.left;
                r += x * v.right;
                v.pos += 1;
                if v.pos >= b.len() {
                    v.playing = false;
                }
            }
            frame[0] = l * self.master_gain;
            frame[1] = r * self.master_gain;
            silent &= frame[0] == 0.0 && frame[1] == 0.0;
        }
        silent
    }

    pub fn bells_playing(&self) -> usize {
        self.voices.iter().filter(|v| v.playing).count()
    }
}
