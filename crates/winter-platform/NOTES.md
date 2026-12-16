# winter-platform

macOS platform tracking: displays, window list, Dock, cursor, power state, Spaces, suspend events.
Ports `WindowSource.swift`, `DockTracker.swift`, `Power.swift`, `Festive/CursorTracker.swift`, and the
display, Space and suspend logic of `AppDelegate.swift` / `OverlayController.swift`.

All coordinates are winter-core global coordinates (origin bottom-left of the primary display, y up).

## Public API

Pure logic (builds and tests on any OS):

| Item | Purpose |
|---|---|
| `PollScheduler` | Adaptive poll rate: `tick(dt, mouse_down) -> Option<elapsed>`; call `note_change()` after a poll when `SurfaceManager::layout_version()` moved or `limbo_count() > 0`. 60 Hz while a button is down, 30 Hz for 1 s after a change, 10 Hz until 6 s, then 5 Hz. |
| `WindowSource` trait | `poll() -> changed`, `windows() -> &[WindowInfo]`, `classify(id, elapsed) -> VanishDecision`, `still_exists(id)`. A scripted source for the snapshot tool can implement it. |
| `WindowList`, `RawWindow` | Filter (layer 0, not our PID, alpha >= 0.05, at least 80 x 40) and double buffer. An unchanged poll allocates nothing and returns `changed = false`. |
| `classify_vanish` | Closed: drop. Space change < 1.5 s ago: keep. Else wait 0.6 s, then drop. |
| `dock_snow_rect`, `DockPlacement`, `DockEdge` | Dock AX frame to snow rect: bottom, left or right edge, any display, auto-hide gives `Hidden`. |
| `CursorMotion` | Position and smoothed velocity (time constant 1/20 s). |
| `PowerState`, `ThermalState`, `SuspendReasons` | `constrained(battery_saver)`, `auto_pause(on_battery, on_low_power)`, `thermal_pressure()`. |
| `flip_top_left` | Window-server rect to global rect. |

macOS wrappers (`winter_platform::mac`, re-exported at the root):

| Item | Purpose |
|---|---|
| `displays(mtm)`, `displays_into(mtm, &mut Vec)` | `NSScreen.screens` as `DisplayInfo` (id = CGDirectDisplayID). |
| `primary_display_height()` | `CGDisplayBounds(CGMainDisplayID()).height`. |
| `SystemEvents::new(mtm)` | Observers for active Space, screen parameters, display sleep/wake, session resign/activate, screen lock/unlock (distributed), accessibility options. `set_handler(Fn(SystemEvent))`, `suspended()`, `since_space_change()`, `displays_generation()`. Delivered on the main queue. Reads the lock state at launch too (Swift did not). Drop removes all observers. |
| `SystemWindowSource::new(&events)` | `CGWindowListCopyWindowInfo` reader implementing `WindowSource`. |
| `DockTracker::new(prompt)` | `snow_rect(mtm, &displays) -> Option<Rect>` via Accessibility; `has_access()`, `request_access()`, `placement()`, `last_error()`. Logs status changes only. Messaging timeout 0.25 s. |
| `CursorTracker` | `update(dt)` reads `NSEvent.mouseLocation`; `motion()`, `speed()`, `typing()` (key press < 1.2 s ago, checked every 0.1 s), `mouse_down()`, `update_scripted()`. |
| `read_power(events.suspended())` | Battery (IOKit `IOPSGetProvidingPowerSourceType`, declared by hand), Low Power Mode, thermal state, Reduce Motion. |

## How the app uses it (SnowModel step order)

```rust
if let Some(elapsed) = sched.tick(dt, CursorTracker::mouse_down()) {
    let layout = surfaces.layout_version();
    source.poll();
    surfaces.update(source.windows(), elapsed, time, &mut powder, |id, e| source.classify(id, e));
    if surfaces.layout_version() != layout || surfaces.limbo_count() > 0 { sched.note_change(); }
    // every 0.5 s: surfaces.set_dock(dock.snow_rect(mtm, surfaces.displays()), &mut powder, time)
    // every 5 s:   surfaces.prune_hidden(|id| source.still_exists(id))
}
// every 2 s: let p = read_power(events.suspended()); constrained = p.constrained(battery_saver); ...
```


## Status

- Done: all of the above. `cargo check` and `cargo clippy --all-targets` are clean for
  `aarch64-apple-darwin` and `x86_64-apple-darwin`. 20 unit tests pass on Linux.
- Untested: every macOS wrapper. Nothing has run on a Mac yet. `examples/probe.rs` prints displays,
  windows, Dock, cursor, power and events for 20 s: `cargo run -p winter-platform --example probe`.
- Window-poll cost: same system call as Swift (about 1.7 ms); the probe prints the average.
- Root `Cargo.lock` gains the objc2 crates on the next build.
