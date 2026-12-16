# winter-audio

Port of `Festive/BellAudio.swift`: sleigh bells, the shimmer bed and the wind ambience.

## Public API

- `BellAudio::new()`: cheap. Synthesizes nothing and opens no device.
- `BellAudio::VARIANTS` (8): create `BellSequencer::new(BellAudio::VARIANTS, 0xBE11)` with it. `BellAudio::VOICES` (4).
- `apply_settings(&AppSettings) -> (bells_on, ambience_on)`: copies `bell_volume` and `ambient_volume`, applies mute, and stops and frees the buffers when both are off (same as `AppDelegate.applySettings`).
- `update(dt, shimmer_gain, event, wind)`: call every simulation step, as `SnowModel` does:
  `if bells_on || ambience_on || audio.running() { audio.update(dt, if bells_on { seq.shimmer_gain() } else { 0.0 }, if bells_on { event } else { None }, if ambience_on { winter_audio::wind_level(&weather.wind()) } else { 0.0 }) }`
- `wind_level(&WindParams) -> f64`: the Swift formula `min(1, (|mean| + 0.5 gust + 10) / 90)`.
- `stop()`: silence now (pause, sound off, quit). `release()`: stop and free the buffers.
- `running()`, `sound_bytes()`, public fields `bell_volume`, `ambient_volume`.
- `audition()`: the `--audition [volume]` listening test. Set `bell_volume` first. Blocks for about 12 s.

## How it works

- One CoreAudio default-output unit (`objc2-audio-toolbox`), 44.1 kHz interleaved stereo float. The unit converts to the device format.
- The unit exists only while sound plays. It starts on the first sound and is stopped and disposed after 4 s of silence. If the start fails, it retries after 5 s.
- Lock-free mixer (`mixer.rs`): the main thread writes gains and bell triggers into atomics. The render thread reads them, glides gains over about 20 ms, and allocates nothing.
- Levels match Swift: bell voice `gain * 0.4 * bell_volume`, shimmer `0.22 * bell_volume`, wind `0.55 * ambient_volume`, master 0.7. Bell pan uses the mono-in-stereo-mixer balance law (full level in both channels at centre).
- Memory: buffers are made on first sound and stored as 16-bit, about 1.6 MB (8 bells, 4 s shimmer, 8 s wind). With sound off (the default) the crate holds no buffers.
- On non-macOS systems `Output` is a stub that plays nothing, so the logic tests run on Linux.

## Status

- Done: everything in `BellAudio.swift`.
- Tested on Linux: 11 unit tests for the mixer (silence, bell end, pan, retrigger, no clicks, peak bound) and the controller (start, idle stop, wind fade, mute and release).
- Checked: `cargo check --target aarch64-apple-darwin` and `x86_64-apple-darwin`, no warnings in this crate.
- Untested: real playback on a Mac. Listen with the `--audition` mode once the app shell wires it.

## For the integrator

- New dependencies (macOS only): `objc2-audio-toolbox 0.3.2` and `objc2-core-audio-types 0.3.2`. `Cargo.lock` gets new entries on the next build.
