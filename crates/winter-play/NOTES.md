# winter-play

Port of `Play/Snowball.swift` and `Play/SnowballController.swift` (Play Mode snowballs and snowmen).
Pure logic plus sprite output. No platform calls, no Metal.

## Public API

- `PlayController::new(display_id, display_rect, seed)`: one per display, like Swift.
- `set_display(id, rect)`: call when the display moves or changes size.
- `set_enabled(bool)` / `enabled()`: the Play Mode menu item. Turning it off drops a dragged ball.
- `step(dt, mouse, &mut SurfaceManager, &mut PowderSystem, time)`: once per frame, after the surfaces update. `mouse` is the global cursor point.
- `wants_mouse(mouse) -> bool`: each frame, set the overlay window's `ignoresMouseEvents = !wants_mouse(..)` (Swift `updateMouseCapture`).
- `mouse_down(p)`, `mouse_dragged(p)`, `mouse_up()`: forward the overlay view's mouse events, global points.
- `clear()`: the "clear snow" action. `balls()`, `is_active()` (true while Play is on or balls exist; the frame loop can skip `step` and `draw` otherwise).
- `PlayArt::register(&mut sink) -> PlayArt`: draws and registers 4 textures once (2 × 128 px ball body/specks, 2 × 160 px snowman head/body decor, about 330 KB). The pixel buffers are freed after registration.
- `draw(&PlayArt, &mut sink)`: pushes sprites. Resting balls use layer 3 (`FESTIVE_BEHIND`, Swift z 6.5), the dragged ball uses layer 5 (`FRONT`, Swift z 8). Stacks draw bottom to top.

## Differences from Swift

- Balls refer to their surface by surface id and to the ball below by ball id (Swift used weak references). A missing id reads as "gone", so a closed window or a trimmed ball makes the ball fall, as in Swift.
- Snowman face, scarf, buttons and arms are two pre-drawn textures scaled with the ball, not shape nodes. The Swift `max(1, ...)` minimum sizes for eyes and buttons are not applied, so on a very small snowman they scale down with the ball.
- Randomness uses `SeededRng` (Swift used `Double.random`).

## Memory

No allocation per frame after warm-up: the ball list (capacity 28) and one scratch list keep their capacity. Sorting uses `sort_unstable_by`.

## Status

- Done: rolling and growing (takes snow with `SnowField::take`), pushing chains, pushing off an edge, dragging and throwing, stacking, snowman decor, splat on landing (`add_height` mound plus `PowderSystem::burst`), knock loose on `shed_serial` change, drop when the surface or the ball below is gone, hidden behind windows in front, trimming to 20 balls.
- Tests: 17 unit tests run on Linux (`cargo test -p winter-play`). `cargo check --target aarch64-apple-darwin` and clippy are clean.
- Untested: real look on screen and the mouse-capture behaviour on a Mac (needs the integrator).
