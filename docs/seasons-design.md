# Seasons: design

The app becomes Clawd with seasons around him. The pet, the tray and the Claude Code hooks always
run. A season is a part that can be switched: one is on at a time, or none. Snow is the first season.

This page is the contract the code is built against. Names and signatures here are binding; numbers
are starting points.

## 1. What a season is

A season is four things, all data:

| Part | Where | What it is |
|---|---|---|
| Numbers | `winter-seasons/src/<season>.rs`, `pub static SPEC: SeasonSpec` | What falls (a `FallSpec`), the weather it falls in, how high it piles, which lights go with it |
| Pictures | same file, `pub fn look(sink) -> SeasonLook` | The pieces, drawn in code, and how they are drawn in the air and in a pile |
| Hat | `winter-seasons/src/hats.rs` | Pixel art for Clawd's head |
| Settings | `AppSettings::season_tuning` | Amount, size, speed, wind, piles on or off, lights on or off |

Winter is special in one way only: it keeps using the code it has today, untouched. Its `SeasonSpec`
has `fall: None` and `weather: None`, which means "the snow path". Every other season goes through
the new general path. This is how winter stays exactly the same.

Seasons, in menu order: None, Winter, Autumn, Spring, Summer (fireflies after dark), Rain,
Confetti, then the holiday looks Halloween, Valentine's Day, New Year. A holiday look is a season
like any other: it reuses another season's numbers and pictures with its own colours, lights and hat.

## 2. Settings (old files keep working)

New keys only. No old key changes meaning, and winter keeps every key it has today.

```rust
// winter-core/src/season.rs
#[serde(rename_all = "camelCase")]
pub enum Season { None, #[default] Winter, Autumn, Spring, Summer, Rain, Confetti, Halloween, Valentines, NewYear }
impl Season {
    pub const ALL: [Season; 10];
    pub fn display_name(self) -> &'static str;
    pub fn index(self) -> usize;                       // position in ALL
    /// The season the calendar gives for a date (northern half of the world). `birthday` is (month, day).
    pub fn for_date(month: u32, day: u32, birthday: Option<(u32, u32)>) -> Season;
}

#[serde(default, rename_all = "camelCase")]
pub struct SeasonTuning { pub amount: f64, pub size: f64, pub speed: f64, pub wind: f64, pub piles: bool, pub lights: bool }
// Default: 1.0, 1.0, 1.0, 1.0, true, false. clamped(): amount 0.3..2, size 0.6..1.6, speed 0.5..1.8, wind 0..2.

#[serde(default, rename_all = "camelCase")]
pub struct SeasonTunings { pub autumn, pub spring, pub summer, pub rain, pub confetti, pub halloween, pub valentines, pub new_year: SeasonTuning }
impl SeasonTunings { pub fn get(&self, s: Season) -> SeasonTuning; pub fn get_mut(&mut self, s: Season) -> Option<&mut SeasonTuning>; }
// get(Winter) and get(None) return the default; get_mut gives None for them.
```

`AppSettings` gains (all with defaults, so an old file reads as before):

- `season: Season` — the season showing now. Default `Winter`.
- `season_follows_calendar: bool` — default `false`. When on, the app sets `season` from the date
  (at launch and when the day changes). Picking a season by hand turns it off.
- `season_tuning: SeasonTunings`
- `birthday_month: i64`, `birthday_day: i64` — 0 means not set. On that day the calendar gives Confetti.

An old file has none of these keys, so it loads as Winter, picked by hand: exactly today's behaviour.
An older copy of the app reading a new file ignores the new keys.

Calendar (`Season::for_date`): birthday → Confetti. Dec 31 and Jan 1 → New Year. Feb 14 →
Valentine's Day. Oct 25–31 → Halloween. Otherwise Dec–Feb → Winter, Mar–May → Spring, Jun–Aug →
Summer, Sep–Nov → Autumn. Rain is never picked by the calendar.

## 3. The engine: what changes in winter-core

Rule: the snow path is not edited. New behaviour sits in branches that winter never enters, and
nothing new draws from a random-number generator on the snow path.

```rust
// winter-core/src/fall.rs  (new)
pub struct PieceSpec {
    pub weight: f64,         // share of the mix
    pub radius: [f64; 2],    // nominal radius in px, far to near
    pub alpha: [f64; 2],     // far to near
    pub terminal: [f64; 2],  // fall speed px/s, far to near
    pub response: f64,       // how quickly it takes up the air's speed, per second
    pub sway: [f64; 2],      // side-to-side speed in px/s (lowest, highest)
    pub sway_freq: [f64; 2], // radians per second (lowest, highest)
    pub lift: f64,           // 0..1: how much the fall slows while it glides sideways (leaf zigzag)
    pub spin: [f64; 2],      // steady turning, radians per second (lowest, highest; sign is random)
    pub rock: f64,           // radians: it also rocks back and forth in time with the sway
    pub variants: u8,        // how many pictures
    pub tints: u8,           // how many colours
}
pub enum Landing { Pile, Splash, Vanish }
pub struct FallSpec {
    pub pieces: &'static [PieceSpec],   // at most 4; index = Flake::kind
    pub landing: Landing,
    pub area: f64,       // pile area per landing = weather.accumulation * area * size (snow uses 2.0)
    pub front: f64,      // share of far pieces that fall in front of windows (snow uses 0.25)
}
```

- `Flake` gains `pub tint: u8` (0 for snow; fits in the padding, size unchanged).
- `FlakeSystem::set_fall(&mut self, spec: Option<&'static FallSpec>)` clears the flakes and switches
  path. `spawn` starts with `if let Some(spec) = self.fall { return self.spawn_piece(spec, ..) }`;
  the snow code below it is untouched. `step` keeps its loop; the extra per-piece work (lift, rock,
  recording splashes) is inside `if let Some(spec)`.
- Depth works as for snow: `z` in 0..1, far pieces are smaller, fainter, slower, and `band`/`front`
  are chosen the same way, so layers and "in front of windows" keep working.
- `FlakeSystem::drain_landings(&mut self) -> impl Iterator<Item = (f64, f64)>`: where pieces landed
  this step, only filled for `Landing::Splash` (fixed capacity, 64 a step).
- `SurfaceManager::last_landing_y(&self) -> f64`: the height of the surface the last `Landed`
  contact hit (a stored number; contact itself does not change).
- `Weather::set_override(&mut self, p: Option<WeatherParams>, immediate: bool)`: a season's own
  base weather in place of a snow preset. `None` is the snow path.
- `PowderSystem::emit_splash(&mut self, x, y)` and `SPLASH_KIND = 5`: two or three droplets that
  jump up and out, fall under gravity, and are gone in about a third of a second. They never land.
- Pile height per season: `surfaces.set_height_scale(user_max_height * spec.pile_height)`.
  Piles are the same height data as snow; only the drawing differs.

## 4. Drawing: what changes in winter-render

```rust
// winter-render/src/looks.rs  (new)
#[derive(Clone, Copy)]
pub struct PieceLook {
    pub first: u16,     // atlas slot of picture 0; the other variants follow it
    pub variants: u8,
    pub scale: f32,     // sprite width = size * 2 * scale
    pub aspect: f32,    // height / width
    pub flip: f32,      // above 0: width is multiplied by cos(phase * flip), so the piece turns over as it falls
    pub align: bool,    // point the picture along the velocity (rain streaks)
    pub stretch: f32,   // with align: extra length per px/s of speed
    pub additive: bool,
    pub tints: u8,                 // colours used, at most 8
    pub dark: [[u8; 3]; 8],        // colour by Flake::tint over a dark desktop; [255; 3] = as drawn
    pub light: [[u8; 3]; 8],       // over a light desktop
}
#[derive(Clone, Copy)]
pub struct PileLook {
    pub slots: [u16; 4],  // pictures of single pieces
    pub variants: u8,
    pub piece: f32,       // length of a lying piece, points
    pub squash: f32,      // 0..1: how flat pieces lie (1 = as drawn)
    pub cover: f32,       // 0..1: share of places that hold a piece
    pub tints: u8,
    pub dark: [[u8; 3]; 8],
    pub light: [[u8; 3]; 8],
    pub bed_dark: [u8; 4],   // the shadowed litter between pieces (alpha = how solid)
    pub bed_light: [u8; 4],
}
#[derive(Clone, Copy)]
pub struct SeasonLook {
    pub pieces: [PieceLook; 4],   // by Flake::kind
    pub shed: PieceLook,          // loose bits knocked off a pile (powder kinds 0 and 1)
    pub splash: PieceLook,        // powder kind 5
    pub pile: Option<PileLook>,   // None: this season never draws a pile
}
```

- `particles.rs`: `push_pieces(sink, flakes, view, &SeasonLook, light)` and
  `push_loose(sink, grains, view, &SeasonLook, light)`. `push_flakes` and `push_powder` are untouched.
- `Frame::pieces(&[Flake], &SeasonLook, light)`, `Frame::loose(&[Grain], &SeasonLook, light)`,
  `Frame::piles_as(&SurfaceManager, light, &PileLook)`. The three winter calls are untouched.

### The pile, solved once

The pile stays one quad per surface fed by one row of heights (`piles.rs` only gains a seed per
pile, taken from the surface, so two piles are not arranged alike). The pile
shader gets a second way to fill that shape:

- **Smooth** (snow): the code that is there today, behind `if (look.mode == 0)`, not edited.
- **Pieces** (everything else): the shader lays single pieces on the surface. It divides the pile
  into columns about half a piece wide, in three shifted sets, each holding two stacked places (so
  at most six pieces cover one pixel). Each place has, from a hash of its position and of the
  pile's own seed: whether a piece is there (`cover`), a small shift, a turn, a picture and a
  colour. A piece is drawn only where the pile, at the middle of its column, is at least as high as
  the piece, so the outline of the heap is made of whole pieces that stick up, not a smooth line. The lowest row
  appears as soon as anything has landed, so a thin pile is a scatter of single pieces. Pieces are
  squashed (`squash`) so they read as lying down. Under and between them is the `bed`: a darker
  fill up to a little below the top. Pieces further back are mixed toward the bed colour. Pictures come from the same
  atlas the falling pieces use, so the heap is made of what fell.

The pattern is fixed to the pile, costs nothing on the CPU, and is redrawn only when the heights
change, as today. One more uniform block (`PileU`, fragment buffer 3) carries the `PileLook`.

## 5. winter-seasons (new crate inside the workspace)

Depends on winter-core, winter-render and winter-festive (for its rasterizer). No outside crates.

```rust
pub struct SeasonSpec {
    pub season: Season,
    pub fall: Option<&'static FallSpec>,     // None: the snow path (Winter), or nothing falls
    pub weather: Option<WeatherParams>,      // None: snow presets
    pub pile_height: f64,                    // times the snow maximum; 0 = never piles
    pub lights: LightMode,                   // the palette this season's lights use
    pub fireflies: bool,
}
pub fn spec(s: Season) -> &'static SeasonSpec;
pub fn look(s: Season, sink: &mut dyn SpriteSink) -> Option<SeasonLook>;   // None for Winter and None
pub fn effective_settings(user: &AppSettings) -> AppSettings;
pub mod hats { pub struct Hat { .. } pub fn hat(s: Season) -> Option<Hat>; }
```

- `look` registers a season's pictures in the atlas the first time it is asked for, so winter's
  atlas (and memory) is the same as today until another season is shown.
- `effective_settings`: what the model and the festive code are given. For Winter it is the user's
  settings, unchanged. For other seasons: density, flake size, fall speed and wind come from that
  season's tuning; accumulation follows `tuning.piles`; frost, flyovers, events, the penguin, the
  cursor companion, the trail and Play Mode are off (they are winter's); `lights` is the season's
  palette when `tuning.lights` is on, otherwise Off.
- `LightMode` gains palettes that are never offered for winter and never saved in the old `lights`
  key: `Harvest` (orange, purple, green), `Hearts` (pink, red, white), `Gala` (gold, white),
  `Blossom` (soft pink, white, pale green).
- Hats are pixel art in the Santa cap's format (rows of characters and a palette, one art pixel =
  3 points at pet size 96). Each hat says how many of its rows overlap the head and a sideways shift.

## 6. The app

- **Clawd first.** The corner, the tray and the hooks server do not depend on a season. With
  `Season::None` the model does not step, the big renderer is released, and nothing falls. The
  overlay windows stay so the thin strip under the menu bar can still show Claude's status lights.
- **Switching.** `SnowModel::set_season(spec)`: flakes, powder and piles are cleared, every
  `FlakeSystem` gets the season's `FallSpec`, the weather gets its override, pile heights are
  rescaled. The app then swaps the look and Clawd's hat.
- **Menu.** A "Season" submenu at the top: Follow the Calendar, then the list. Winter's own items
  (themes, weather, cursor, Christmas lights, bells, Santa, Play Mode) show only in Winter. Other
  seasons get "Lights" and the shared items.
- **Preferences.** A new Season tab: the season, Follow the calendar, birthday, and the tuning of
  the season showing. The Snow tab and the others stay as they are.
- **Calendar.** Local date read with the C library's `localtime_r` (declared by hand, no crate),
  checked at launch and on the existing 5-second timer.
- **Pictures.** `--snapshot` (built before any of this) renders scripted scenes with the real
  shaders off screen. One scene per season is made from its spec.

## 7. How winter is proved unchanged

1. Before any season code: the picture tool and a pinned-state test are added, and winter pictures
   are saved (gentle, storm, light desktop, festive, the owner's saved settings).
2. After every stage, and at the end: the same scenes are rendered again and compared byte for byte
   with the saved ones, and the pinned-state test must still pass without re-pinning.
