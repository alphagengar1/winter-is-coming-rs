# winter-core

Rust port of `Sources/WinterCore` from the Swift app. No platform code; builds and tests on Linux.

- **Status:** done. All 89 Swift tests are ported (`tests/*.rs`, one file per Swift test file), plus one test that checks the settings JSON keys match the Swift app. 90 pass in debug and release.
- **Speed:** a full step (wind, flakes, powder) with 40 windows takes about 0.03 ms in release on this container. The Swift app measured about 0.04 ms on an M4.
- **Memory:** every particle system has a fixed capacity and allocates nothing per frame. `SnowField::slide` reuses a scratch buffer.

## Differences from Swift

- `SurfaceManager` stores window surfaces in a slab. Use `surface(id)` / `surface_mut(id)`, `window(i)`, `windows()`, `limbo()`.
- Flakes and powder are arrays of structs (`FlakeSystem::flakes() -> &[Flake]`, `PowderSystem::grains() -> &[Grain]`) instead of parallel arrays. The step order and random-number order match Swift.
- `contact(..., display: Option<usize>)`: `None` replaces Swift's `-1`. `ignore: i64::MIN` replaces `Int.min`.
- Settings persist as a JSON file (`AppSettings::save/load`) with the same keys as the Swift `UserDefaults` value.
- Setters replace Swift `didSet`: `set_height_scale`, `EventDirector::set_flyover_gap`.

## Seasons

Winter is still the snow described above. The other seasons (leaves, petals, rain, confetti) reuse the same parts with a few additions. Nothing here changes the snow: with no season set, the flake and powder code makes the same random numbers in the same order as before, and the pinned-state test in winter-app checks that.

- **`season.rs`**: `Season` (the list, display names, `for_date` for the calendar), `SeasonTuning` (amount, size, speed, wind, piles, lights) and `SeasonTunings` (one tuning for each season except Winter and None).
- **Settings**: five new keys (`season`, `seasonFollowsCalendar`, `seasonTuning`, `birthdayMonth`, `birthdayDay`). A file saved before seasons has none of them and loads as Winter, picked by hand. A season name this version does not know reads as Winter and the rest of the file is kept. `clamped()` also clamps the tunings and turns an impossible birthday into "not set" (0 and 0). `AppSettings::birthday()` gives the birthday in the form `Season::for_date` takes. Themes keep all five.
- **`LightMode`**: four more palettes (`Harvest`, `Hearts`, `Gala`, `Blossom`) in `LightMode::SEASONAL`. `LightMode::ALL` is still only winter's three choices.
- **`fall.rs`**: `FallSpec` and `PieceSpec` are plain numbers for what falls; they can sit in a `static`. `Landing` says what a piece does when it reaches a surface: `Pile`, `Splash` or `Vanish`.
- **`FlakeSystem::set_fall(Some(&SPEC))`** switches a flake system from snow to those pieces and clears what is in the air; `set_fall(None)` goes back to snow. Pieces are stored as `Flake`s: `kind` is the position in `FallSpec::pieces` (only the first four are used), `tint` is the colour number, `flutter_amp` is the side-to-side speed and `flutter_freq` how fast it swings.
  - A piece with `lift` sinks at `terminal * (1 - lift * sin(phase)^2)`: slowest while it glides sideways fastest. Over a whole swing that is `terminal * (1 - lift / 2)`, and `FallSpec::mean_inverse_speed` allows for it, so the number in the air still matches the weather's density.
  - A piece with `rock` turns by `rock * sin(phase)` on top of its steady spin.
  - The share of pieces in front of windows is read from `FlakeEnvironment::foreground_fraction`, as for snow. `FallSpec::front` is only the number to put there.
  - With `Landing::Splash`, each landing is recorded as (x, height). Read them with `drain_landings()` after each step; at most 64 are kept from one step, and the next step empties the list.
- **`SurfaceManager::last_landing_y()`**: the height of the last landing: the surface line (a window's top, the Dock's top or the bottom of a display) plus the pile at that spot as it was just before the landing. `contact` itself does what it did.
- **`Weather::set_override(Some(params), immediate)`**: a season's own base weather in place of the snow preset. It eases in and out like a preset change, and slow variation, calm mode and the user's tuning apply on top. `WeatherParams::new(density, fall_speed, wind_mean, turbulence, gust, accumulation)` writes one out as numbers (usable in a `static`).
- **`PowderSystem::emit_splash(x, y)`**: two or three droplets (`SPLASH_KIND`, 5) that jump up and out and fall back; they live 0.25 to 0.4 seconds, ignore the wind and never land or pile. They are not trail particles, although their kind number is above `SPARKLE_KIND`. A droplet keeps falling past the line it jumped from until its life runs out (up to about 35 px below), fading as it goes.
- **Tests**: `tests/seasons.rs`.
