# WinterIsComing Rust rewrite: parallel work parts (steps 2 and 3)

## Shared rules for every part

- **Source of truth for behaviour:** the Swift app at https://github.com/risshhabh/winter-is-coming (public). Each part lists the Swift files to port. Match their behaviour; do not invent features.
- **Code location until the GitHub repo exists:** `/mnt/project-files/winter-is-coming-rs/` (a Cargo workspace). Copy it to your own working directory, work there, and copy back **only your own crate folder** when you deliver. Never edit another part's crate, the root `Cargo.toml`, or `crates/winter-core` (ask the integrator thread instead). The folder is a network mount: use a trailing slash, re-read files before you change them.
- **Core API:** `crates/winter-core` is done and tested (simulation, settings, themes, bells logic and synthesis, companion motion, events, lights layout, wanderer). Read its `src/lib.rs` first. Use it; do not re-implement it.
- **Platform:** macOS 14+, Apple Silicon and Intel. Use the `objc2` family of crates (`objc2`, `objc2-foundation`, `objc2-app-kit`, `objc2-metal`, `objc2-quartz-core`, `objc2-core-graphics`, etc.). No SpriteKit, no Swift, no Electron, no `wgpu`, no web views.
- **Memory is the main goal.** The Swift app uses 200+ MB in practice. Target for the whole app: **under 30 MB RSS**. Rules: no per-frame heap allocation; textures generated procedurally at the smallest size that looks right and shared across displays; one Metal device and command queue for the whole app; release anything not visible.
- **Building:** this container is Linux. Check your crate with `cargo check --target aarch64-apple-darwin` (install with `rustup target add aarch64-apple-darwin`). Running needs the user's Mac; only the integrator thread runs it there.
- **Tests:** put pure logic in plain Rust functions with unit tests that run on Linux. Keep platform calls in thin wrappers.
- **Deliver:** your crate folder plus a short `NOTES.md` in it: public API, what is done, what is untested.

## Crate map and interfaces

| Crate | Owner part | Depends on |
|---|---|---|
| `winter-core` | done | none |
| `winter-platform` | Part 1 | core |
| `winter-render` | Part 2 | core |
| `winter-audio` | Part 3 | core |
| `winter-festive` | Part 4 | core, render (trait only) |
| `winter-play` | Part 5 | core, render (trait only) |
| `winter-app` | Part 6 (integrator) | all |

Shared drawing interface (Part 2 defines it first in `winter-render/src/lib.rs`, others code against it):

```rust
/// One textured quad instance. Coordinates are global points, y up (same as winter-core).
#[repr(C)] pub struct Sprite { pub x: f32, pub y: f32, pub w: f32, pub h: f32,
    pub rot: f32, pub tex: u16, pub layer: u8, pub _pad: u8, pub rgba: [u8; 4] }
/// Layers, back to front: 0 far flakes, 1 piles, 2 mid flakes, 3 festive behind, 4 near flakes, 5 front festive/companion
pub trait SpriteSink { fn push(&mut self, s: Sprite); fn atlas_slot(&mut self, key: &str, w: u32, h: u32, rgba: &[u8]) -> u16; }
```

Festive and Play parts produce `Sprite`s into a `SpriteSink` and register their procedurally drawn art once with `atlas_slot`. They never touch Metal.

## Part 1: Platform tracking (`winter-platform`)

Port `WindowSource.swift`, `DockTracker.swift`, `Power.swift`, `Festive/CursorTracker.swift`, and the display and Space logic in `AppDelegate.swift` / `OverlayController.swift`.

Provide:
- `displays() -> Vec<DisplayInfo>` in winter-core global coordinates (origin bottom-left of primary, y up), plus change notifications.
- `WindowSource` that polls `CGWindowListCopyWindowInfo` with the adaptive rate from `docs/perf.md` (every frame while a mouse button is down, 30 Hz for 1 s after a change, 10 Hz, then 5 Hz after 6 quiet s), filters to normal app windows, returns `&[WindowInfo]` front to back with no allocation when unchanged, and answers `classify(id, seconds) -> VanishDecision` (closed vs minimized vs other Space), and `still_exists(id)`.
- Dock rect (any edge, auto-hide) as `Option<Rect>`.
- Cursor position, velocity, and mouse-button state.
- Power state: on battery, Low Power Mode, thermal state, screen locked or asleep, Reduce Motion.

## Part 2: Renderer (`winter-render`)

Port `SnowScene.swift`, `Render/ParticleRenderers.swift`, `Render/PileRenderer.swift`, `Render/TextureFactory.swift`.

Provide: one transparent, click-through `CAMetalLayer` renderer per display (the app creates the window, you get a layer or `NSView`), instanced quad drawing from a shared texture atlas, the `Sprite` and `SpriteSink` interface above, pile rendering from `SnowField` heights that uploads only changed piles (use `SnowField::version()`), flake and powder drawing from `FlakeSystem::flakes()` and `PowderSystem::grains()` with depth bands and the front/behind rules, the procedural flake textures from `TextureFactory.swift`, and a frame-cost number in ms for `QualityGovernor`. Draw only when something changed or particles are alive; pause cleanly.

## Part 3: Audio (`winter-audio`)

Port `Festive/BellAudio.swift`. Play `winter_core::synth::bell(v)` buffers on `BellSequencer` events with gain and pan, loop `synth::shimmer_loop(4.0)` at `shimmer_gain()`, loop `synth::wind_loop(8.0)` for ambience, master volume and mute. Use one CoreAudio output unit (via `objc2-audio-toolbox` or `coreaudio-rs`) with a small lock-free mixer. Stop the audio unit fully when everything is silent or paused. Generate the buffers once and share them.

## Part 4: Festive visuals (`winter-festive`)

Port `Festive/Decorations.swift`, `Festive/FestiveArt.swift`, `Festive/CompanionRenderer.swift`, and the festive parts of `SnowScene.swift`. Covers: sleigh with reindeer and Santa hat companions (motion from `winter_core::CursorCompanion`), cursor trails (`PowderSystem::emit_trail`), Christmas lights under the menu bar and along the front window (`winter_core::lights`), window frost corners (`Surface::frost()`), Santa flyovers, shooting stars and other `EventDirector` happenings, and the penguin (`Wanderer`). All art is drawn in code into RGBA buffers and registered with `atlas_slot`; output is `Sprite`s.

## Part 5: Play Mode (`winter-play`)

Port `Play/Snowball.swift` and `Play/SnowballController.swift`. Rolling snowballs that take snow from piles (`SnowField::take`, `add_height`), stacking into a snowman, knocked loose when a window sheds (`Surface::shed_serial()`), only active when Play Mode is on. Pure logic with unit tests, drawing through `SpriteSink`.

## Part 6: App shell and integration (`winter-app`), runs on the user's Mac

Port `main.swift`, `AppDelegate.swift`, `OverlayController.swift`, `SnowModel.swift`, `Preferences.swift`, `AppIcon.swift`, `Snapshot.swift`, `Scripts/bundle.sh`, `build.sh`. Covers: menu-bar-only app (no Dock icon), the ❄︎ menu with every item from the README, one borderless transparent click-through overlay window per display on all Spaces, the frame loop (`CADisplayLink` or `CVDisplayLink`, 60/30 fps, battery saver), the `SnowModel` step order, settings saved as JSON with `AppSettings::save`/`load` in Application Support, the Preferences window with every tab and setting in the README, themes, launch at login (`SMAppService`), the `--smoke N` and snapshot command-line modes, and a `bundle.sh` that builds `WinterIsComing.app` (ad-hoc signed, icon drawn in code). Integrates parts 1–5 as they land, keeps the root `Cargo.toml`, and owns step 4: run `docs/manual-tests.md` on the user's Mac and measure RSS and CPU against the Swift app.
