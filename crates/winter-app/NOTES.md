# winter-app

The macOS app for the WinterIsComing Rust port (Part 6). Ports `main.swift`, `AppDelegate.swift`,
`OverlayController.swift`, `SnowModel.swift`, `Preferences.swift`, `AppIcon.swift`,
`Scripts/bundle.sh` and `build.sh`. Builds the `winter-is-coming` binary.

## Build and run

```sh
zsh build.sh                 # cargo build --release, then run from the terminal
zsh Scripts/bundle.sh        # WinterIsComing.app: menu bar only, icon drawn in code, ad-hoc signed
open WinterIsComing.app
```

Command-line modes, as in the Swift app:

- `--smoke N` runs N seconds with default settings (stored settings untouched), prints timings, quits.
  `--cursor sleigh|hat|none` picks the cursor companion for it. A smoke run draws even behind a
  locked screen, so it can be measured unattended.
- `--preferences-snapshot PREFIX` writes `PREFIX-<tab>.png` for every Preferences tab.
- `--make-icon DIR` writes an `.iconset` (used by the bundle script).
- `--audition [volume]` plays every bell variant, then the shimmer, and quits.
- `--snapshot` is not available yet: the renderer only draws to on-screen layers.

## Layout

- `model.rs`: `SnowModel`, the shared simulation (any OS, unit-tested). Talks to the system only through
  the `Host` and `AudioOut` traits, so tests drive it with a scripted host.
- `mac/app.rs`: `App`, the state behind the menu, overlays and timers; menu building and actions;
  settings file (`~/Library/Application Support/WinterIsComing/settings.v3.json`, same as Swift);
  launch at login (`SMAppService`, only from an `.app` bundle).
- `mac/overlay.rs`: one borderless, click-through, all-Spaces panel per display with a
  `CADisplayLink` that calls `App::frame`.
- `mac/host.rs`: the real `Host`: window list, Dock, cursor, typing, power, appearance.
- `mac/prefs.rs`: Preferences window, one table row per control.
- `mac/delegate.rs`: the Objective-C classes (app, menu and window delegate, action targets).
- `icon.rs`, `png.rs`: the app icon, drawn with `winter_festive::raster`, and a small PNG writer.

## The Claude corner (pet and tray)

Three files draw the corner; the decisions about what to show come from `winter_claude::tray` and
the controller in `mac/claude.rs`.

- `mac/corner.rs`: `Corner`, the two borderless panels on the main display. The pet panel draws the
  animation frames, the Santa cap and the badge, runs the frame timer and reports hover and clicks.
  The tray panel stacks the row views, scrolls past four rows with a "+N more" pill, and places
  itself above the pet (or the screen's corner with no pet).
- `mac/rowlook.rs`: one row's view (`row_view`, `row_height`): status mark, title, body or detail
  box, permission requests with their buttons, the hover controls and the reply field.
- `mac/petart.rs`: finds pet folders, decodes a sheet with macOS's own image code and cuts it into
  frame images, plus the cap image.

Who owns which state:

- The controller (`Claude`): whether the tray is folded, which sessions are expanded, which one is
  replying. It hands them to the corner as a `RowState` per row on every update.
- The row view: hover (it shows and hides its own ✕, chevron and "Reply") and the text typed in its
  reply field. `RowState.hovered` is only the starting look.
- The corner: the tray's scroll position and the pet's animation timer.

Two rules that are easy to break:

- A row's view is kept unless what it draws changed (row content and `expanded`/`replying`, not
  hover and not the row's timestamp). Rebuilding a row loses the reply being typed, the detail box's
  scroll and any selection; when a rebuild cannot be avoided, the corner carries the typed text and
  the keyboard over.
- The tray panel may become the key window only through a reply field, and gives the keyboard back
  when the reply box closes, so typing never stays captured away from the app in front.

## Differences from the Swift app

- The window list is read on its own thread. `CGWindowListCopyWindowInfo` took 5-13 ms on the main
  thread here (0.5-1 ms in the Swift app, for reasons not found), which made the quality governor thin
  the snow. Each poll now hands back the list read at the previous poll (one poll interval old, one
  frame while dragging) and starts the next read. Window-exists checks stay synchronous (rare).
- Overlays draw at 1x (`render_scale`), not the display's 2x: snow is soft sprites, and each
  screen-sized drawable is a quarter of the memory. `WINTER_RETINA=1` draws at full scale.
- The screen-locked state is read at launch (Swift only learned of it from the next notification).
- Freed heap pages from launch work are returned once, 5 s after launch.

## Measurements (MacBook, 1710x1112 points, Gentle Snowfall, `--smoke`)

| | Swift | Rust |
|---|---|---|
| Memory (Activity Monitor, footprint) | 184 MB | 44 MB |
| Resident memory | 59 MB | 42 MB |
| CPU | ~8% | ~5% |
| Model frames per second | 60 | 60 |
| Window poll | 0.9 ms | 0.01 ms (main thread) |
| Draw per frame | 0.09 ms (sprite sync) | 0.2 ms (whole frame) |

Of the 44 MB, 23 MB is the three screen-sized drawables (7.6 MB each). Two would save 7.6 MB but
halve the frame rate (see `winter-render`).
