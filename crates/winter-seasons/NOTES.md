# winter-seasons

The seasons: for each one, what falls, how it looks, and the hat the corner pet wears. The contract
is `docs/seasons-design.md`. The hats are all here. Autumn is the first season that is finished
(`src/autumn.rs`); the other season files still hold only a placeholder that drops nothing.

Pure Rust. Depends on winter-core, winter-render and winter-festive (for its rasterizer). No Metal,
no AppKit, no crates from outside.

## Hats (`src/hats.rs`)

- `Hat { name, rows, palette, sit, dx }`: pixel art in the Santa cap's format. `rows[0]` is the top
  row, each character picks a colour from `palette`, `.` is empty. One art pixel is `art::PIX`
  (3 points) at the usual pet size.
- `sit`: how many of the bottom rows lie over the head. `dx`: shift to the right in art pixels;
  0 means the hat's middle is the head's middle.
- `Hat::size()` in art pixels, `Hat::size_pt()` in points, `Hat::canvas()` the picture, drawn
  with `art::pixels_at` exactly as `art::santa_cap()` is.
- The nine hats, in the order of `ALL` (the order of the seasons):

  | Hat | Season | Size | sit | dx |
  |---|---|---|---|---|
  | `SANTA` | Winter | 13 x 7 | 1 | 0 |
  | `ACORN` | Autumn | 13 x 7 | 2 | 0 |
  | `FLOWERS` | Spring | 13 x 5 | 2 | 0 |
  | `STRAW` | Summer | 15 x 6 | 1 | 0 |
  | `RAIN` | Rain | 17 x 10 | 4 | -1 |
  | `PARTY` | Confetti | 9 x 10 | 1 | 0 |
  | `WITCH` | Halloween | 15 x 9 | 1 | 0 |
  | `HEARTS` | Valentine's Day | 13 x 9 | 1 | 0 |
  | `TOP_HAT` | New Year | 13 x 8 | 1 | 0 |

- `SANTA` is the cap from `winter_festive::art::santa_cap()`, same rows and same colours. A test
  compares the two pictures byte for byte.
- New Year got the top hat, not a gold crown: it reads at a glance, and its charcoal has a paler
  top and left edge so it still shows over a dark desktop.
- The rain hat is the fisherman's kind: a bell shape whose brim slopes down all round, with a
  long flap at the back (left) that runs down beside the head as far as the eyes. That is why its
  `sit` is 4: one row of brim lies across the top of the head, the three below it are the flap,
  which is outside the head. An earlier drawing with a flat brim looked like a cap worn backwards.
- The style, so new hats match: flat colours, no outlines, light from the upper left (the right
  side and the underside are a shade darker), a brim about as wide as the head (11 pixels), and
  an odd width so the middle column sits on the middle of the head. All art is original.
- `winter_seasons::hat(season)` (in `src/lib.rs`) picks the hat for a season; no season, no hat.

## Looking at the hats

    cargo run -p winter-seasons --example hat_sheet -- out.png

draws every hat on a stand-in head (a clay-orange block 11 x 9 art pixels with two eyes; the real
pet is drawn by the app): the row at 8 times its size on dark and on light, then at actual size
(3 pixels per art pixel) on dark and on light. The last one drawn is kept as
`docs/seasons/hats.png`. Redraw it after changing a hat.

## Summer (`src/summer.rs`)

Nothing falls and nothing piles (`fall: None`, `weather: None`, `pile_height: 0`); `fireflies: true`.
`look()` is still `None`. `firefly_look(sink) -> FireflyLook` draws the glow picture in code (a
round bell that fades to nothing at its edge, 24 x 24 = 576 pixels) and registers it as
`"summer.glow"`; calling it again gives the same slot. The crate's front page (`lib.rs`) does not
hand `firefly_look` on yet, so `tests/summer.rs` and the example build `src/summer.rs` in directly;
once `lib.rs` re-exports it, use that and drop the `#[path]` lines.

    cargo run -p winter-seasons --example firefly_demo -- <out dir>

runs 14 flies for a minute on a 1440 x 900 stand-in desktop and writes one instant over a dark and
a light desktop, a ten-second long exposure, and close-ups of one fly. The dark instant and the long
exposure are kept as `docs/seasons/summer-fireflies.png` and `docs/seasons/summer-fireflies-paths.png`.

## The one change outside this crate

`winter_festive::art::pixels_at` is public now, so the hats are drawn by the same code as the cap.

## How to add a season

Autumn (`src/autumn.rs`) is the worked example. Copy its order. Everything below happens in the
season's own file unless a step names another one.

1. **The numbers.** Fill in `pub static SPEC`:
   - A list of `PieceSpec`, one per kind of thing that falls (up to four). A piece's place in the
     list is its kind. Start from autumn's numbers and write next to each one what it does to the
     look. What they do: `radius` is half the size on screen, far to near. `terminal` is the
     sinking speed. `sway` and `sway_freq` make the weave from side to side (one swing is about
     twice `sway / sway_freq` pixels wide). `lift` holds the fall up at the fast part of each
     swing. `spin` turns it steadily, `rock` tips it in time with the weave.
   - A `FallSpec`: the list, what happens on landing (`Landing::Pile` heaps up), `area` (how much
     heap one landing adds) and `front` (the share of far pieces that pass in front of windows).
   - `weather`: `WeatherParams::new(amount, speed, wind, swirl, gust, piling)`. The amount is not
     the number of pieces; check the number with the test in step 5.
   - `pile_height` (a share of the snow maximum: 16 points on a window, 34 on the ground, 18 on
     the Dock), `lights` (which light colours) and `fireflies`.
2. **The pictures.** Draw each piece in code with `winter_festive::raster` (`Canvas`, `Path`):
   pale grey-white with darker detail, so the look's colours can tint it. Keep them small, about
   the size they have on screen (autumn: 20 pixels in the air, 16 in a heap), and inside the
   circle that touches the picture's sides, because a heap turns its pieces every way.
   Keep the drawn pictures in a `static OnceLock` so they are drawn once (`art::Picture`).
3. **The look.** `pub fn look(sink) -> Option<SeasonLook>`:
   - `art::register(sink, &pictures)` puts a run of pictures into the atlas under
     "<season>.<name>" and gives the first slot; `art::nth(first, i)` is the i-th of the run.
     Asking twice gives the same slots and adds nothing.
   - One `PieceLook` per kind, in the order of the list in step 1: its picture, `flip` (how fast
     it turns over, compared with its weave), and its colours on a dark and on a light desktop
     (`art::colours([...])`, up to eight; make the light ones a little deeper). The look
     must have at least as many colours as `tints` in the `PieceSpec` picks from.
   - `shed`: what flies off a heap that is shaken. `splash`: what a landing throws up; give it
     `shed` if nothing splashes.
   - `pile`: a `PileLook` if it heaps up, `None` if not. `piece` is how long one lying piece is,
     `squash` how flat it lies, `cover` the share of places that hold a piece, `bed_*` the colour
     between the pieces. What worked for leaves: piece 15, squash 0.5, cover 0.95, and a bed the
     colour of a piece in shade (a darker bed shows as stripes between the pieces).
4. **The lights**, only if the season needs colours that do not exist yet: add a list of colours
   and a line in `palette` in `crates/winter-festive/src/draw.rs`, and a test in
   `crates/winter-festive/tests/lights.rs`. Off, Warm and Multi must stay as they are; that test
   file pins them.
5. **The tests.** Copy `tests/autumn.rs` to `tests/<season>.rs` and change the season.
   `tests/common/mod.rs` has the world the tests run in (ground, one window, the Dock, the
   season's own weather) and the checks every season needs: `check_look`,
   `check_pieces_in_the_air`, `Tracks` to follow single pieces, `KeepingSink` to look at the
   pictures. Two tests are measurements and only run when asked for:
   `cargo test -p winter-seasons --test autumn -- --ignored --nocapture` prints what drawing the
   pictures costs and how fast the heaps grow.
6. **Look at it.** Nothing more to write: the picture tool has three scenes for every season,
   `<name>`, `<name>-light` and `<name>-heap` (names in lower case with dashes: `new-year`).

       winter-is-coming --snapshot DIR autumn autumn-light autumn-heap
       winter-is-coming --snapshot DIR --scale 3 autumn

   The second writes `DIR/autumn@3x.png`, every pixel three times as big, nothing smoothed. The
   number printed is always that of the picture at its real size. For the pictures alone, each
   in each colour, at real size and 8 times:

       WINTER_SEASON_SHEET=DIR cargo test -p winter-seasons --test autumn sheet

   Look, change one thing, look again. What moved autumn from "orange snow" to leaves, in order
   of how much it helped: bigger pieces (10 to 18 pixels), fewer of them, three clearly different
   outlines, a fold down the middle of each leaf, flat heaps two to four pieces deep, and more
   pieces in front of windows.
7. **Keep the result.** `sips -s format png DIR/<name>.png --out docs/seasons/<name>.png` for
   the three scenes, and say in the season's file how many atlas pixels it adds.

Things the engine decides, which a season cannot change (so do not fight them in the season file):

- A piece that turns over (`flip`) narrows to 15 percent of its width and back in a plain wave,
  so at any moment about one piece in five is a thin sliver.
- Nothing ever rises: the air only pushes sideways, apart from a little jitter.
- A heap is built from a grid of places, each holding one squashed picture or a gap. Single
  pieces in it cannot overlap freely or stick out at their own angle.
- Bits shaken off a heap are tiny in the engine; `shed.scale` (autumn: 4) makes them piece sized.

## Autumn in numbers

- Three leaves: oval, maple, oak. About 100 in the air over a bare 1440 x 900 screen at the
  middle setting, about 85 with a window and the Dock in the way.
- They fall at about 53 pixels a second (snow of the same size: 73), weave 90 to 230 pixels from
  side to side, and never rise.
- A full heap is 14 points on a window (after about ten minutes), 30 on the ground (about half
  an hour).
- Six pictures, 1,968 atlas pixels. Drawing them takes 8 thousandths of a second, once; every
  later call to `look` takes a ten-millionth.
- Pictures: `docs/seasons/autumn.png`, `autumn-light.png`, `autumn-heap.png`.
