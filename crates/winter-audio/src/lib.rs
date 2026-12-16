//! Sleigh bells, the shimmer bed and the wind ambience for WinterIsComing.
//!
//! A port of `Festive/BellAudio.swift`. All sound is synthesized by `winter_core::synth`; there are no
//! audio files and no network use. Sound plays through one CoreAudio default-output unit with a small
//! lock-free mixer ([`mixer`]).
//!
//! The output only exists while there is something to hear: it starts on the first sound after sound
//! is switched on and is stopped and disposed a few seconds after everything has gone quiet, so the
//! app does not hold the output device open. It plays through the normal system mix and never
//! changes the system volume, the output device, or any other app's audio.
//!
//! Memory: nothing is synthesized until sound first plays. The buffers (about 1.6 MB as 16-bit) are
//! then kept and shared with the render thread, until [`BellAudio::release`] or
//! [`BellAudio::apply_settings`] with all sound off frees them.

pub mod mixer;
pub mod output;
pub mod sounds;

use mixer::{Control, Mixer, VOICES};
use output::Output;
use sounds::Sounds;
use std::sync::Arc;
use std::time::Duration;
use winter_core::{AppSettings, BellEvent, WindParams};

pub use sounds::SAMPLE_RATE;

/// Level of the wind ambience (0...1) for the current wind, as the Swift `SnowModel` computes it
pub fn wind_level(wp: &WindParams) -> f64 {
    ((wp.mean.abs() + 0.5 * wp.gust + 10.0) / 90.0).min(1.0)
}

/// Plays the bells, the shimmer and the wind. Owned and driven by the main thread.
pub struct BellAudio {
    control: Arc<Control>,
    sounds: Option<Arc<Sounds>>,
    output: Option<Output>,
    wind_level: f64,
    idle: f64,
    next: usize,
    /// Seconds to wait before trying the output again after it failed to start
    retry: f64,
    /// 0...1 from the volume sliders. Full volume is still quiet by design.
    pub bell_volume: f64,
    pub ambient_volume: f64,
}

impl Default for BellAudio {
    fn default() -> Self {
        Self::new()
    }
}

impl BellAudio {
    pub const VOICES: usize = VOICES;
    /// Bell variants: create the `BellSequencer` with this many
    pub const VARIANTS: usize = 8;
    /// The output level under the per-sound gains (the Swift main mixer's `outputVolume`)
    const MASTER: f32 = 0.7;
    /// Seconds of silence before the output is stopped
    const IDLE_STOP: f64 = 4.0;

    /// Cheap: synthesizes nothing and opens no device
    pub fn new() -> Self {
        Self {
            control: Arc::new(Control::new(Self::MASTER)),
            sounds: None,
            output: None,
            wind_level: 0.0,
            idle: 0.0,
            next: 0,
            retry: 0.0,
            bell_volume: 0.5,
            ambient_volume: 0.4,
        }
    }

    /// True while the output unit exists
    pub fn running(&self) -> bool {
        self.output.is_some()
    }

    /// Bytes held by the synthesized sounds (0 until sound first plays or after `release`)
    pub fn sound_bytes(&self) -> usize {
        self.sounds.as_ref().map_or(0, |s| s.bytes())
    }

    /// Copy volumes from settings and work out what may sound. Returns `(bells_on, ambience_on)`:
    /// pass these to the sequencer and to [`update`](Self::update) (mute switches both off). With
    /// both off the output stops at once and the sound buffers are freed.
    pub fn apply_settings(&mut self, s: &AppSettings) -> (bool, bool) {
        self.bell_volume = s.bell_volume;
        self.ambient_volume = s.ambient_volume;
        let bells_on = s.bells && !s.muted;
        let ambience_on = s.wind_ambience && !s.muted;
        if !bells_on && !ambience_on {
            self.release();
        }
        (bells_on, ambience_on)
    }

    fn start(&mut self) -> bool {
        if self.output.is_some() {
            return true;
        }
        if self.retry > 0.0 {
            return false;
        }
        let sounds = self
            .sounds
            .get_or_insert_with(|| Arc::new(Sounds::generate(Self::VARIANTS)))
            .clone();
        self.control.set_shimmer(0.0);
        self.control.set_wind(0.0);
        match Output::start(Mixer::new(self.control.clone(), sounds)) {
            Ok(o) => {
                self.output = Some(o);
                true
            }
            Err(e) => {
                eprintln!("❄︎ Sleigh bells unavailable: {e}");
                self.retry = 5.0;
                false
            }
        }
    }

    /// Silence now: used when sound is switched off, muted, paused, or the cursor effect is disabled
    pub fn stop(&mut self) {
        self.control.set_shimmer(0.0);
        self.control.set_wind(0.0);
        self.wind_level = 0.0;
        self.idle = 0.0;
        self.output = None; // stops and disposes the unit
    }

    /// Stop and free the synthesized sounds too. They are made again the next time sound plays.
    pub fn release(&mut self) {
        self.stop();
        self.sounds = None;
    }

    /// Call every simulation step. `shimmer_gain` is `BellSequencer::shimmer_gain()` (0 when bells
    /// are off), `event` the sequencer's bell (None when bells are off), `wind` the ambience level
    /// 0...1 from [`wind_level`] (0 when the ambience is off). Allocates nothing once running.
    pub fn update(&mut self, dt: f64, shimmer_gain: f64, event: Option<BellEvent>, wind: f64) {
        if self.retry > 0.0 {
            self.retry = (self.retry - dt).max(0.0);
        }
        // The wind swells and fades over a second or two, never jumps
        self.wind_level += (wind - self.wind_level) * (dt / 1.5).min(1.0);
        if shimmer_gain <= 0.0 && event.is_none() && wind <= 0.0 && self.wind_level < 0.01 {
            self.idle += dt;
            if self.idle > Self::IDLE_STOP {
                self.stop();
            }
            self.control.set_shimmer(0.0);
            self.control.set_wind(0.0);
            return;
        }
        self.idle = 0.0;
        if !self.start() {
            return;
        }
        self.control
            .set_shimmer((shimmer_gain * 0.22 * self.bell_volume) as f32);
        self.control
            .set_wind((self.wind_level * 0.55 * self.ambient_volume) as f32);
        if let Some(e) = event {
            // Four voices, each capped well below full scale, so overlaps cannot add up to anything loud
            let v = self.next;
            self.next = (self.next + 1) % VOICES;
            self.control.trigger(
                v,
                e.variant,
                (e.gain * 0.4 * self.bell_volume) as f32,
                e.pan as f32,
            );
        }
    }

    /// Listening test (`--audition [volume]`): every bell in turn, then the shimmer rising and
    /// falling. Blocks the calling thread for about 12 s and stops the output at the end.
    pub fn audition(&mut self) {
        std::thread::sleep(Duration::from_secs_f64(0.5));
        for i in 0..Self::VARIANTS {
            let pan = ((i % 3) as f64 - 1.0) * 0.5;
            self.update(
                0.01,
                0.0,
                Some(BellEvent {
                    variant: i,
                    gain: 0.8,
                    pan,
                }),
                0.0,
            );
            self.idle = 0.0;
            std::thread::sleep(Duration::from_secs_f64(0.6));
        }
        for k in 0..120 {
            let x = k as f64 / 120.0;
            self.update(0.05, (x * std::f64::consts::PI).sin(), None, 0.0);
            self.idle = 0.0;
            std::thread::sleep(Duration::from_secs_f64(0.05));
        }
        std::thread::sleep(Duration::from_secs_f64(0.5));
        self.stop();
    }
}

#[cfg(test)]
mod tests;
