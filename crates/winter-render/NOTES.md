# winter-render

Metal renderer for the WinterIsComing Rust port (Part 2). Ports `SnowScene.swift` (render half),
`Render/ParticleRenderers.swift`, `Render/PileRenderer.swift` and `Render/TextureFactory.swift`.

## Public API

Shared with Festive and Play (any OS):

- `Sprite` (28 bytes, `#[repr(C)]`): centre `x, y` in global points (y up), `w, h` in points (negative `w` mirrors), `rot` radians CCW, `tex` atlas slot, `layer`, `_pad` flags, `rgba` straight-alpha tint (`[255; 4]` = none).
- `flags::ADDITIVE` (`_pad` bit 0) draws a sprite additively. `Sprite::new(..).rot(r).rgba(c).alpha(a).additive()`.
- `layer::{FAR_FLAKES, PILES, MID_FLAKES, FESTIVE_BEHIND, NEAR_FLAKES, FRONT}` = 0..5, back to front. Push order is kept inside a layer.
- `SpriteSink { push, atlas_slot(key, w_px, h_px, premultiplied_rgba_rows_top_down) -> u16 }`. Same key → same slot. `NO_SLOT` when full (atlas grows 256 → 2048 px first).
- `RecordingSink` for tests.

Metal (macOS only, `winter_render::{Gpu, DisplayRenderer, Frame, FrameStats, Image}`):

```rust
let mut gpu = Gpu::new()?;                                   // once per app: device, queue, pipelines, snow atlas
let mut r = DisplayRenderer::new(&gpu, display_rect, backing_scale); // once per display
r.attach(&overlay_content_view);                             // or use r.layer() yourself
r.set_view(rect, scale);                                     // on display changes

// each frame, per display (inside the display-link callback):
let mut f = r.begin(&mut gpu);
f.flakes(display_flakes.flakes(), light_bg);                 // that display's FlakeSystem
f.powder(powder.grains(), light_bg);                         // shared PowderSystem, culled here
f.piles(&surfaces, light_bg);                                // every pile touching this display
festive.draw(&mut f); play.draw(&mut f);                     // both use SpriteSink
let stats = f.finish();                                      // stats.cpu_ms → QualityGovernor::report (add sim time)

r.release();                                                 // paused / snow off / display gone: frees buffers + drawables
```

`gpu.atlas_slot(..)` registers art outside a frame too.

Off screen: `f.finish_image()` in place of `f.finish()` draws the same three draw calls into a
texture of the display's size and returns it as an `Image` (`width`, `height`, `rgba`: premultiplied
RGBA8, top row first). It always draws, waits for the GPU, and needs no view or window. The app's
`--snapshot` mode uses it.

## Mapping from the Swift draw order

| Swift zPosition | What | Layer |
|---|---|---|
| 1, 2 | flake bands 0 and 1 | 0 `FAR_FLAKES` |
| 5 | piles | 1 (own draw call) |
| 6 | powder, fragments | 2 `MID_FLAKES` |
| 6.5–9 | snowballs, festive | 3 `FESTIVE_BEHIND` |
| 7 | flake band 2 | 4 `NEAR_FLAKES` |
| 19, 20 | trail sparkles/glows, companion | 5 `FRONT` |

Note: Swift draws festive decorations (z 8–9) above band-2 flakes. Festive chose layer 3 or 5 per item.

## How it works

- One instanced draw for sprites behind the piles, one for the piles, one for everything else. The instance buffer is the `Sprite` array itself; the shader looks up atlas rectangles in a small slot table.
- Piles: one quad each, fed by one row of RGBA8 texels per pile (top height, underside depth, visible), decoded by a port of the Swift fragment shader. A pile is re-encoded only when `SnowField::version()` changes, once per frame-in-flight buffer.
- Three frames in flight. If the GPU is behind, the frame is skipped, never blocked.
- Draws only when sprites exist or piles changed. When everything goes, one clear frame is shown; after 2 s idle the layer is hidden and its drawables shrink to 1x1.
- Memory: atlas 256 KB for the snow art (grows only for festive art); instance buffers grow by powers of two to the scene size and then stay; `maximumDrawableCount = 2` (a 5K drawable is 59 MB, so this saves one). No per-frame heap allocation once warm (checked by `tests/scene.rs`: 340 sprites, 0.03 ms CPU per frame in a debug build).
- The textures are drawn by a small software rasterizer at the Swift pixel sizes (24–72 px); see `WINTER_DUMP_ATLAS=/tmp/a.rgba cargo test -p winter-render dump_atlas` to look at them.

## Status

- Done: everything above. `cargo check --target aarch64-apple-darwin` and `x86_64-apple-darwin` pass with no warnings; clippy is clean. 17 tests pass on Linux.
- **Untested (needs the Mac):** the Metal code path as a whole, and the MSL shaders, which compile at runtime from `src/shaders.metal` (`Gpu::new` returns the compiler error text if they fail). Also untested: the idle trim (hide + 1x1 drawable) and atlas growth blit.
- Not done here: the overlay window itself, the frame loop, and fps control (Part 6). Retina scale is whatever `set_view` gets; passing 1.0 on a 5K display would cut drawable memory by 4x at some crispness cost, worth measuring.
