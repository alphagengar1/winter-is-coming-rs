# winter-seasons

The seasons: for each one, what falls, how it looks, and the hat the corner pet wears. The contract
is `docs/seasons-design.md`. So far only the hats are here; one file per season will follow.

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
- `hats::hat(season)` from the design page is not here yet: it needs `winter_core::Season`, which
  another piece adds. It is a lookup into `ALL`, with one thing to watch: the season list starts
  with "none", which has no hat, so winter is number 1 there and number 0 in `ALL`. The hat is at
  the season's number minus one (or write it as a match on the season). `Hat` can be copied, so
  `hat` can hand one back by value as the design says.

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
