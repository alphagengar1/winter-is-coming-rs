# winter-festive

Port of `Festive/Decorations.swift`, `Festive/FestiveArt.swift`, `Festive/CompanionRenderer.swift`, and
the festive parts of `SnowModel.swift` and `SnowScene.swift`. Pure Rust. It draws through
`winter_render::SpriteSink` and never touches Metal or AppKit.

## Public API

- `Festive::new(seed)`: all festive state shared by every display. Use the model seed.
- `Festive::step(dt, time, &AppSettings, reduce_motion, &CursorState, World) -> FestiveAudio`: call once per
  fixed simulation step, where Swift's `SnowModel.step` called `updateCursor` (after the window poll, before
  `weather.step`). It covers `updateFestive`, `updateAtmosphere` and `updateWalkers`:
  - It moves the cursor companion and emits trail grains with `PowderSystem::emit_trail`.
  - It steps the cursor bells and the `EventDirector`.
  - It runs flyovers, shooting stars, gusts, intensity shifts, blown powder and formations.
  - It moves one penguin per display.
- `World { weather, wind, surfaces, powder, displays }` borrows the simulation for one step.
- `CursorState { x, y, vx, vy, typing }` comes from the platform cursor tracker (global points, y up).
- `FestiveAudio { bell, shimmer_gain }` goes to winter-audio. Bells follow `settings.bells && !settings.muted`.
- `Festive::start_flyover(time, displays)` is the menu's "Fly Santa Now".
- `Festive::trigger(AtmosEvent, time, &mut World)` is for the menu's event triggers.
- `FestiveArt::register(sink)`: call once. It draws every texture in code at 2x and registers it with
  `atlas_slot`. It returns the slots (`Copy`), so all displays can share them. The pixel buffers are dropped.
- `FestiveArt::draw(sink, &Festive, &DisplayView)`: call once per display per frame. It pushes frost, the
  penguin, the lights, the cursor companion and the flyover sleigh. It allocates nothing.
- `DisplayView { display_id, display, top_inset, time, settings, surfaces, wind }`: `top_inset` is the menu
  bar height of that screen (`screen.frame.maxY - screen.visibleFrame.maxY`). Swift uses 24 if it is unknown.
- `companion_offset`, `BASE_SCALE`, `FLYOVER_SIZE`, `BELL_VARIANTS` (8) are the Swift constants.

## The string under the menu bar (`garland.rs`)

Every season has one, and all of them are the same thing underneath.

- **The base** is the `Garland` trait plus `hang`. `hang` does what every string does: lays the
  ornaments along the top, sags and stirs them, gives each its colour and shimmer, and changes them
  for Claude (`StatusGlow`: amber for a waiting permission, blue for a question, green and gold when
  done, red on an error; a new card makes the whole string flicker and swing). With the string off,
  a short piece still shows while Claude has news. None of this is written twice.
- **A season's string** is an `impl Garland` that overrides only how it looks: `draw_ornament`,
  `link` or `draw_link` (the cord), `palette`, `spacing`, `resting_glow` (0 for things that give no
  light, like leaves and flags), `glow_tint`, `reach`. Everything it leaves alone is the base's.
- `ChristmasLights` overrides nothing but its name and colours: it is the base as it stands, and
  its sprites are pinned in `tests/lights.rs`.
- The others: `LeafGarland` (Autumn), `BlossomVine` (Spring), `PaperLanterns` (Summer), `Raindrops`
  (Rain), `Bunting` (Confetti), `JackOLanterns` (Halloween), `HeartString` (Valentine's Day),
  `GoldStars` (New Year). `garland_for(season)` picks one; the menu shows its `name()`.
- To add one: draw a white ornament in `art.rs`, add its slot to `GarlandArt`, write the `impl`,
  add a line to `garland_for`. `tests/garland.rs` then checks it reacts to Claude like the rest.

## Layers and blending

| What | Swift z | Layer |
|---|---|---|
| Window frost | 4 | `FESTIVE_BEHIND` |
| Penguin | 7 | `FESTIVE_BEHIND` |
| Light glows (additive), wires, bulbs | 8, 8.5, 9 | `FRONT`, in that push order |
| Cursor companion, flyover sleigh | 20 | `FRONT`, after the lights |

- Trail sparkles, glows, trail flakes and the shooting star are `PowderSystem` grains (kinds 2 to 4). The
  renderer draws them, as agreed with the renderer thread.
- A negative `Sprite::w` means the sprite is mirrored. The companion uses it when it faces left. The right
  frost corner and a penguin walking left use it too.

## Memory

- There are 12 atlas textures, about 270 KB in all. Three 128 x 128 frost patterns make up 196 KB of that.
- State is a few hundred bytes plus one `Wanderer` per display.
- `step` and `draw` do not allocate. The only exception is the first step after a display is added, when its
  penguin is added to a small `Vec`.

## Done

- All art: penguin, reindeer (plain and lead), leg, sleigh with Santa, hat, bulb, light glow, frost. A small
  software rasterizer (`raster.rs`) draws it, with 4 x 4 supersampling, clipping and radial gradients.
- Companion assembly as in the SpriteKit node tree: gallop, legs, reins, mirror when it turns, tilt, hover,
  and the hat swing.
- Lights: the menu bar string and the front-window string, with sway, sag, twinkle and the visibility check.
- The Santa cap (`art::santa_cap`, `SANTA_CAP`, 13 x 7 pixels at `PIX` = 3) is pixel art. This crate no longer draws the Claude pet: the app's corner window draws Clawd and puts the cap on its head, using the cap from here.
- Frost on both bottom corners of each window. It is hidden behind front windows and off this display.
- Penguin modes: walk, pause and slide. It stands on the ground snow and is hidden where a window covers it.
- Flyover path, trail and distant bells. Shooting star, formation, gust, intensity and blown powder.

## Tests

- 19 tests run on Linux (`cargo test -p winter-festive`). They cover the rasterizer, the transforms, every
  texture, the trail, typing fade, bells and mute, the flyover duration and bells, events, the director, the
  penguins, sprite counts and layers, the light positions, frost mirroring, and the atlas budget.
- `cargo check --target aarch64-apple-darwin` and `cargo clippy --all-targets` are clean.
- I checked the art and the assembled sleigh team by eye with a throwaway software sprite blitter.

## Untested

- Nothing has run on a Mac or through the Metal renderer.
- With a non-uniform scale and a rotation together (only while the sleigh turns round), a quad cannot
  shear. The sprite keeps the transformed x axis, so the result differs a little from SpriteKit.
- The bulb tint copies `colorBlendFactor 0.85` as `0.15 + 0.85 * colour`. Compare it with the Swift app on screen.
