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
