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

- `mac/corner.rs`: `Corner`, the borderless panels on the main display (pet, tray, and the limits
  gauge with its numbers card, see Limits below). The pet panel draws the animation frames, the Santa cap and the
  badge, runs the frame timer and reports hover and clicks.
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

### Keeping the Mac awake

Each row has an "Awake" switch at the right end of its title line (`rowlook.rs`, `CardAction::Awake`;
shown on hover, and always while it is on). `Claude` keeps the chosen session ids in `awake` (for
this run only; a session that ends drops out) and asks `winter_claude::awake::hold` on every
`refresh` and every `settle` whether to hold. `awake.rs` takes the hold with
`NSProcessInfo.beginActivity(.idleSystemSleepDisabled)`, the request `caffeinate -i` makes: the
display may turn off, a closed lid still sleeps. While it is held the pet shows a small cup
(`Corner::set_awake`). `pmset -g assertions` lists the hold under the app's name.

On the power adapter the app also keeps the Mac awake with the lid closed (`awake.rs`, `LidHold`):
it switches off the system's sleep on lid close with `kPMSetClamshellSleepState` on
`IOPMrootDomain`, the call Amphetamine uses. That is a setting for the whole Mac and it outlives
the app, so the app writes `~/Library/Application Support/WinterIsComing/lid-hold` while it has it
switched off and the next launch cleans up after a run that died (`Claude::recover_lid`). A kill
(`pkill`, as `bundle.sh --install` does) leaves it on until that next launch. `pmset -g` does not
show the setting; the kernel log does (`PMRD: setClamShellSleepDisable(0->2)`). The power source is
read by the app's 5-second check, so unplugging is noticed within about 5 seconds. The test that
flips the real setting is ignored by default: `cargo test -p winter-app lid_hold -- --ignored`.

### Limits

Left of the pet stands the limits gauge, in a panel of its own that is up whenever the pet is:
pixel-art bars drawn like the badge (same art pixel, same outline colour), one bar per limit that
is running, top to bottom: the 5-hour window, the week, and the week for one model (such as Fable)
when its number differs from the week's. With nothing running there is one empty bar, so the gauge
is always there to click. Each bar is 22 by 5 art pixels with ten cells, 10% each; lit cells are
green, amber from 75%, red from 90%. The gauge stands two art pixels left of the resting body (the
idle frame's), centred on its height, and does not move with the animation.

A click on the gauge opens or closes the numbers card to its left (`claude_limits_open` in the
settings, so the choice is kept): one line per bar with the percent and "resets in …"; a dim
footnote when numbers are old ("as of 3h ago", or "Fable as of 2h ago" when only the one-model
number is old), or alone when there is no line. The ❄︎ menu has the same numbers on one greyed
line. The gauge takes clicks on its whole box, like the pet; the card ignores the mouse and can
never become the key window. Hovering the pet shows nothing of this.

The numbers are read from disk, never asked for over the network (`winter_claude::limits`, see its
header): `~/Library/Application Support/WinterIsComing/limits.json`, which the user's Claude Code
status line script writes, and `cachedUsageUtilization` in `~/.claude.json`, which Claude Code
writes after `/usage`; the newer one wins, and the one-model week comes from the second file alone.
`Claude::poll_limits` runs on the 5-second tick and when the menu opens; a file is read again only
when it changed (`~/.claude.json` is looked at once a minute at most). The gauge is redrawn only
when a bar's lit cells or colour change; the card's text is brought up to date only while it is
open. `Corner` owns both panels and places them (`gauge_place`, `limits_place`);
`rowlook::limits_view` draws the card on the rows' card.

### Resting see-through

The pet, the gauge and the open numbers card share one opacity, owned by `Corner::update_alpha`:
`REST_ALPHA` (0.35) at rest, full when awake. The tray is never dimmed. They are held awake while
the pointer is over the pet or the gauge, and while any Permission row exists
(`set_needs_answer`, from `Claude::refresh`). Otherwise they stay awake for `AWAKE_FOR` (3 s) after
the latest `wake()`: the pointer leaving, a click on the pet or gauge, the pet appearing, and a row
becoming Permission, Question, Failed or Done (`wants_wake`). Waking fades in 0.25 s, resting in
0.8 s; under reduce motion the opacity is set at once.

Two modes, `claude_pet_hover` in the settings (default on). On: as above. Off: the pointer does
nothing; at rest the pet and gauge panels ignore the mouse, so clicks reach whatever is behind
them (`passes_through`, `Corner::update_pass_through`). When a row needs attention they turn solid
as above and take clicks and the pointer until they rest again. Control+Option+Command+Shift+W
(`hotkeys::TOGGLE_HOVER`, always registered) and the "Pet Wakes on Hover" item in the ❄︎ menu
switch modes; the corner turns solid once on a switch.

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
