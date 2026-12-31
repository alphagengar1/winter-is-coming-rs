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

## Seasons: pieces and piles of pieces

Snow keeps its own calls (`flakes`, `powder`, `piles`) and is drawn exactly as before. Every other
season draws the same particles and the same pile shapes with a look (`src/looks.rs`):

```rust
f.pieces(display_flakes.flakes(), &look, light_bg);          // falling pieces
f.loose(powder.grains(), &look, light_bg);                   // bits knocked off a pile, splashes, the cursor trail
if let Some(pile) = &look.pile { f.piles_as(&surfaces, light_bg, pile); }
```

- `PieceLook`: how one kind of piece is drawn in the air. Width = size x 2 x `scale`, height = width
  x `aspect`. `flip` makes it turn over as its `phase` runs (the width goes through zero and comes
  back mirrored, never thinner than 15%). `align` points the picture's top along the motion and
  `stretch` makes it longer with speed (rain). Colours come from `dark` or `light` by `Flake::tint`.
- `SeasonLook`: one `PieceLook` for each flake kind, `shed` for loose bits (powder kinds 0 and 1,
  each bit keeps a colour and picture of its own for its whole life), `splash` for powder kind 5,
  and the `PileLook`.
- `PileLook`: how a pile is drawn. Up to four pictures of single pieces, the length of a lying
  piece, how flat it lies, how many places hold a piece, the colours, and the colour of the bed.

### How a pile of pieces is drawn

The pile is still one quad fed by one row of heights. The pile shader has two ways to fill that
shape, chosen by a small block of numbers (`PileU`, built by `looks::PileUniforms`): smooth snow,
which is the old code, or single pieces.

For pieces the shader divides the pile into places: three sets of columns about one piece wide,
shifted against each other, and in every column two stacks of pieces, one half a row above the
other. Each place works out from its own position whether it holds a piece, and that piece's small
shift, turn, size, picture and colour. Nothing depends on time, so the arrangement does not change
between frames, and it is measured from the pile's left edge, so it travels with the window. Each
pile also has a number of its own (from its surface id), so two piles do not look the same.

- A piece is drawn whole or not at all. It shows when the pile under the middle of its column is as
  deep as the piece is high up. So the outline of a heap is whole pieces sticking up.
- The lowest piece of each column rests on the surface. Each shows at a depth of its own between
  0.3 points and about half a lying piece, so a thin pile is a scatter of single pieces.
- Pieces are squashed so they read as lying down, and turned every way.
- The bed is a dark fill under and between the pieces. It stops about half a lying piece below the
  top and its top is lumpy, so it is seen between pieces and not as a line above them.
- Stacks drawn first, and pieces deep under the top, are mixed with the bed's colour: they are in
  shadow. A piece is also a little darker along its cut edge and its lower side.
- The row's "visible" flag and the dip at a rounded corner are used exactly as for snow: nothing is
  drawn where a window in front covers the pile, or below the surface.
- Cost for one pixel: 5 reads of the row of heights and at most 6 of the atlas. A pixel under the
  surface, or in a column a window in front covers, stops after the first two reads.
- A switch of fill (a season change) marks the frame for a redraw, so a pile that lies still does
  not keep its old fill. Going back to `piles` gives the snow picture exactly, as if the display
  had never drawn pieces.
- If a season's pictures did not fit in the atlas (`NO_SLOT`), its pieces are left out, in the air
  and in the pile; a pile then shows its bed alone.

Advice for whoever draws the pictures and picks the numbers:

- Keep each picture inside the circle that touches the sides of its square. Pieces are turned every
  way; what is outside that circle can be cut off at the edge of its place.
- Fill the circle well. A thin picture leaves more of the bed showing.
- The app draws at one pixel per point, so a lying piece is small: 12 to 16 points long for a leaf,
  about 9 for a petal or confetti. `squash` near 0.6 and `cover` near 0.85 looked right.
- Small round pieces: a petal 7.5 long with `squash` 0.6 is 4.5 points high, and a low pile of them
  on a window reads as a dashed line. 9 long with `squash` near 0.7 reads as petals. Rounder than
  that (0.8) and the top row sits on the heap like balls with a gap under some of them.
- Keep the lying height (`piece` x `squash`) under about 14 points. A piece on top sticks up about
  half its lying height above the pile, a full pile is 56 points high, and the pile's quad ends 64
  points above the surface: taller pieces are cut off in a straight line on a full pile.
- Draw a pile's pictures small, about 16 pixels across. The pile reads the picture at its full size
  with no smaller copies to fall back on, so a 32 pixel leaf squashed to 9 points high comes out
  blocky. The same piece in the air can use a larger picture.
- Where the side of a heap is steep and the pieces are thin, the bed's own edge can show as a
  smooth slope between them (seen with the test leaves on a light desktop). Fuller pictures or a
  higher `cover` hide it. At a window's rounded corner a piece is cut by the corner's curve, as the
  snow is.
- The bed's colour is also the colour of shadow in the heap. A dark shade of the pieces' own colour
  works on dark and on light desktops (dark brown under leaves, deep pink under petals).

`cargo run -p winter-render --example pile_demo -- <folder>` draws test piles (leaves, petals,
confetti; thin to full; dark and light desktop) and rows of falling pieces off screen, at normal
size and three times enlarged. `tests/looks.rs` draws piles too and checks what the eye would: the
arrangement stays the same and travels with the window, nothing is under the surface or floating
above the pile, a thin pile is separate pieces, the top of a deep one is ragged, colours and
pictures are mixed, two piles are not arranged alike, and snow drawn after pieces is the snow alone.

## Fireflies (summer nights)

```rust
f.fireflies(flies.flies(), &look, light_bg);   // flies: &[winter_core::Firefly], look: &FireflyLook
```

- `FireflyLook` (`src/looks.rs`): one soft round picture (`glow`, an atlas slot) drawn twice for each
  fly: a wide patch and a small one in its middle, each a `GlowPart` (width = size x 2 x `scale`, a
  colour, and its strength at full glow). Over a dark desktop the two are light added to what is
  behind (`dark_glow`, `dark_core`: warm yellow-green with a paler middle). Over a light desktop
  added light barely shows, so there they are drawn normally (`light_halo`, `light_body`: a yellow
  halo and a darker olive-amber body). `swell` makes a fly grow a little as it brightens.
- `push_fireflies` (`src/particles.rs`): skips dark flies (`glow` 0) and flies outside the view, so
  only the handful that glow cost anything. Flies in front go on the near-flake layer, the rest on
  the far one. Strength follows `glow`.
- `Frame::fireflies` (`src/metal.rs`) calls it, the same way as `Frame::pieces`.
- Tests: `tests/fireflies.rs`.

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
