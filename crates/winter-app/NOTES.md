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
  `--settings FILE` makes it read that settings file instead (the file is never written).
  `--cursor sleigh|hat|none` picks the cursor companion for it. A smoke run draws even behind a
  locked screen, so it can be measured unattended.
  `--season NAME` shows that season for the run, whatever the settings and the calendar say
  (`none`, `winter`, `autumn`, `spring`, `summer`, `rain`, `confetti`, `halloween`, `valentines`,
  `new-year`; any other word is refused and nothing starts). With it, three more lines are printed
  (four with `none`); without it a smoke run prints what it always did. See Seasons below.
- `--preferences-snapshot PREFIX` writes `PREFIX-<tab>.png` for every Preferences tab with the
  default settings, and `PREFIX-Season-other.png`: the Season tab as it looks in another season.
- `--make-icon DIR` writes an `.iconset` (used by the bundle script).
- `--audition [volume]` plays every bell variant, then the shimmer, and quits.
- `--snapshot DIR [name ...] [--settings FILE]` takes pictures without putting anything on screen
  (`snapshot.rs`). Each scene is a made-up desktop (1440 x 900, fixed windows, a Dock) that snows
  for a fixed time from a fixed seed; one frame is drawn with the real shaders into a texture, laid
  over a plain drawing of that desktop and written to `DIR/<name>.png`. One line is printed per
  picture: `snapshot <name> <width>x<height> fnv1a64=<hash of the pixels>`. The same build and scene
  give the same file byte for byte, so the pictures of two builds can be compared. Scenes:
  `winter-gentle`, `winter-storm`, `winter-light`, `winter-festive`, and `winter-saved` (the settings
  in FILE; only with `--settings`). Names pick scenes; none means all. It starts nothing of the app
  (no menu bar item, no windows, no Claude corner) and reads no stored settings except FILE. To add
  a scene, add an entry to `scenes` in `snapshot.rs`.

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
- `mac/calendar.rs`: today's date from the C library, and the season that date asks for.
- `mac/delegate.rs`: the Objective-C classes (app, menu and window delegate, action targets).
- `icon.rs`, `png.rs`: the app icon, drawn with `winter_festive::raster`, and a small PNG writer.
- `snapshot.rs`: the `--snapshot` mode: the scene list, a scripted `Host`, the made-up desktop and
  the off-screen drawing (the same calls in the same order as `App::frame`).

The test `winter_state_is_pinned` in `model.rs` (Apple silicon Macs only) runs a minute of Storm and
of Gentle from a fixed seed and compares a hash of every flake, powder grain and pile height with a
stored number. If snow is changed on purpose, the failure message gives the new numbers to store.

## Seasons

Clawd comes first: the corner pet, its tray, the limits gauge and the Claude Code hooks always
run. A season is a part switched on around him, one at a time, or none. The season is one setting
(`AppSettings::season`); everything below follows from it in `App::apply`, so the menu, the
Preferences window, the calendar and a settings file all switch season the same way. Winter is the
app as it always was: same menu, same behaviour, plus the Season submenu.

### Fireflies

Summer drops nothing; after dark fireflies come out. Each `DisplayState` holds one
`FireflySystem` (48, seeded from the model seed and the display id), made once. `SnowModel::step`
touches it only when the season's spec has `fireflies`: the target is `target_for(summer amount,
width, height)` at night and 0 by day (they leave gently). Leaving summer clears them at once.
Winter never steps them. `set_night`/`night` hold day or night; the app sets it from the clock
(`FireflySystem::dark_hour`, 8 PM to 5 AM) at launch and every 5 seconds. `--smoke N --season
summer --night` forces night for that run, and the smoke report prints how many are out.
`scene::draw_fireflies` draws them after what falls, with the `FireflyLook` the app makes the first
time summer shows. The snapshot's summer scenes are pictured at night (`docs/seasons/summer.png`).

### The menu

`fill_menu` builds the ❄︎ menu from `season_items(season)`, which says what a season has besides
the items every season has:

- First comes the **Season** submenu: "Follow the Calendar" (checked when on), then the seasons in
  the order of `Season::ALL` with a tick on the one showing, the three holiday looks under a line of
  their own. Summer is written "Summer (fireflies after dark)" (`season_menu_name`).
- **Winter**: Pause Snow, Theme, the weather presets, Christmas Lights, Mute, Clear Snow. The
  cursor effect, its trail, the bells, Santa and the events are in Preferences only. Play Mode has
  no switch any more (`MenuAction::TogglePlay` is still handled, but no item sends it).
- **Three levels** for every other season, least first (`season_level_names`, for example Drizzle,
  Rain, Downpour). Picking one sets that season's amount (`season_level_amounts`); the tick shows
  only while the amount is exactly a level's.
- **Another season**: "Pause Autumn" / "Resume Autumn" (the season's name), the name of its own string under the menu bar
  ("Leaf Garland", "Paper Lanterns", ... from `winter_festive::garland_for`; the `lights` switch of
  its tuning, on to begin with), "Piles Up" (the `piles` switch), Mute, and
  "Clear Piles". "Piles Up" and "Clear Piles" are left out for a season whose `pile_height` is 0.
- **No season**: only the Season submenu, Mute, and what every season has. There is nothing to
  pause, so a pause left over from a season is lifted when the season becomes None (otherwise the
  overlays would stay hidden with no item to bring them back).
- Mute, the Claude items, Preferences and Quit are the same everywhere.

Picking a season by hand sets it and switches "Follow the Calendar" off (`calendar::pick`).
Switching "Follow the Calendar" on sets the season from today's date at once (`calendar::follow`).
`season_action` is the whole of that as a plain function, so it is tested without a menu. The new
menu tags: 700 + the season's place in `Season::ALL`, 11 the calendar switch, 12 "Lights", 13
"Piles Up". The old tags are unchanged.

"Fly Santa Now" and "Show an Event" on the Decorations tab do nothing outside winter.

### The Season tab

The first tab of Preferences: the season (same names as the menu; picking one switches the
calendar off), "Follow the calendar", the birthday as two popups ("None", then the months; "None",
then 1 to 31), a line that says which season is showing and who picked it, and the controls of the
season showing: Amount, Size, Speed, Wind, "Piles up", "Lights in the season's colours". They read
and write `settings.season_tuning` for `settings.season`. In winter and with no season they are
greyed out and change nothing, and the last line says where winter's settings are. "Piles up" is
also greyed for a season that cannot pile.

A birthday needs both halves, and the settings throw away half a birthday when they are saved. So
a month picked with no day takes the 1st, a day picked with no month takes January, and "None" in
either popup clears both (`set_birthday_month`, `set_birthday_day`). While the calendar is
followed, a birthday set to today brings Confetti at once.

The other tabs are as they were. Their controls kept their order; only the numbers in their tags
moved up, because tags count from the first control of the first tab.

### The calendar

`calendar::today()` reads the month, day and hour on this Mac's clock with the C library's `time`
and `localtime_r`, declared by hand in `calendar.rs` with a copy of macOS's `struct tm` (a test
checks its size). `calendar::season_change(settings, today)` is the whole decision: the season to
switch to, or nothing. It answers only while the calendar is followed and the date's season
(`Season::for_date`, with the birthday) is not the one showing.

The app asks at launch, before the first `apply`, so it comes up in the right season, and then on
the 5-second `periodic` timer, where a change goes through `set_settings` like any other change:
saved, then applied. With the calendar not followed the clock is not read at all.

### No season

With `Season::None` the frame takes another road (`App::frame_idle`):

- The model is not stepped. `SnowModel::advance_idle` only keeps its clock running, because the
  Claude status lights are timed by it. Sound is stopped.
- The big layer of each overlay is drawn empty once, and three ticks later its buffers and
  drawables are given back, once per display, not every frame (`idle_big` remembers how far each
  display is). It is done again after a pause or a locked screen, because those also give
  everything back.
- Only the thin band under the menu bar is drawn, and with no season the lights are Off in the
  model's settings, so the band draws only while Claude's status has something to show
  (`StatusGlow::shows`, or a card that just popped up). With nothing to show it draws one empty
  frame and then nothing.
- The display link is asked for 30 ticks a second (`IDLE_FPS`).
- The pet stands on the screen's bottom edge, and Play Mode is off (the model switches it off for
  every season but winter).
- Pausing by the power settings still hides the overlays, and with them the status lights.

Going back to a season needs nothing special: the next frame takes the usual road, the big layer
gets its drawables back when there is something to draw, and the pet is placed on the ground again.
The corner, the tray, the gauge and the hooks server are not told about any of this; only the
pet's ground and hat change.

**Easy to break: the lights band hangs under the big layer.** The band's layer is a part of the
big layer (`overlay.rs`), and the big layer hides itself when its memory is given back
(`DisplayRenderer::release`) and after two seconds with nothing to show. A hidden layer hides its
parts, so the band, with the Claude status lights on it, would go too. Winter never meets this:
snow is always in the air. So with no season, and in every season but winter, `App::frame` shows
the big layer again (`keep_band_on_screen`). Before that the layer must hold an empty picture, not
its last one: one frame holding a sprite nobody can see (`unseen_sprite`) is drawn first, which
makes the renderer draw even though the frame is empty. `wipe` lists the displays that still need
that frame after a pause. A cleaner fix would be in `overlay.rs` or winter-render (the two layers
side by side under a plain parent); this piece was not allowed to edit those.

### The hat

`App::wear_hat` runs in every `apply`: when the season differs from the one whose hat the pet
wears (`hat_for`), the pet gets the new season's hat, `corner::season_hat(season)`, which is
`winter_seasons::hat(season)` turned into a picture with `petart::hat_image` (a hat's `sit` and
`dx` are in art pixels; the corner takes points, three to a pixel). No season, no hat. The corner
starts with the Santa cap and `hat_for` starts as Winter, so in winter at launch nothing is done
and the picture is the one the app always had. Coming back to winter builds the cap from
`hats::SANTA`; a test compares its pixels with the corner's own Santa cap. The hat is put on
before the pet's art is loaded, so the panel is laid out once.

Pictures of the resting pet in each hat: `docs/seasons/hat-<season>.png`.

### Checking from the command line

- `--smoke N --season NAME` prints, after the usual two lines: the season asked for and the one
  the model shows, that season's hat and the hat the corner really wears (size, and how far it
  reaches into the head); today's date as the calendar read it and the season it would give; and
  what the menu holds for the season. With `none` a fourth line: ticks (about 30 a second), on how
  many displays the big layer was given back, how many frames of the lights band were drawn, the
  pet's ground and Play Mode.
- `--smoke N --settings FILE` with a file that says `"seasonFollowsCalendar": true` comes up in
  the calendar's season, whatever season the file names. The file is not written.
- `--corner-snapshot PREFIX --hat <season>` and `--preferences-snapshot PREFIX`: see The hat (in
  the corner's part below) and Build and run.

## The Claude corner (pet and tray)

Three files draw the corner; the decisions about what to show come from `winter_claude::tray` and
the controller in `mac/claude.rs`.

- `mac/corner.rs`: `Corner`, the borderless panels on the main display (pet, tray, and the limits
  gauge with its numbers card, see Limits below). The pet panel draws the animation frames, the hat and the
  badge, runs the frame timer and reports hover and clicks.
  The tray panel stacks the row views, scrolls past four rows with a "+N more" pill, and places
  itself above the pet (or the screen's corner with no pet).
- `mac/rowlook.rs`: one row's view (`row_view`, `row_height`): status mark, title, body or detail
  box, permission requests with their buttons, the hover controls and the reply field.
- `mac/petart.rs`: finds pet folders, decodes a sheet with macOS's own image code and cuts it into
  frame images, plus hat images (`HatImage`, `hat_image`, `santa_hat`).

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

### The hat

The pet wears one hat, or none. It starts with the Santa cap, and the app then gives it the hat
of the season showing (see Seasons above). `Corner::set_hat` puts on another
(`Some(petart::HatImage)`) or takes it off (`None`), at any time, pet showing or not. A hat is a
picture plus three numbers, all in points at pet size 96 and scaled with the pet: its size, `sit`
(how far its bottom reaches below the top of the head) and `dx` (how far it is moved right of the
head's centre). The Santa cap is 39 x 21 points (13 x 7 art pixels), sits 3 points (one art pixel)
into the head and is not moved.

On every animation frame the hat is placed on that frame's head top (`cap_rect`); a frame with no
head found hides it. The pet panel is made big enough for the hat on every frame's head and for the
badge (`content_rect`), and the badge keeps clear of the hat on the resting frame (`badge_rect`).
So when the hat changes, the panel, the badge and the gauge are laid out again at once: a taller hat
grows the panel upward, no hat shrinks it to the bare pet, and the feet stay where they were.

`--corner-snapshot PREFIX --hat none` draws the corner pictures with no hat, and `--hat tall` with a
made-up top hat of 9 x 12 art pixels, 2 pixels into the head and 1 pixel to the right, to check the
layout with a hat that is not the Santa cap. `--hat swap` puts on the test hat, then no hat, then
the Santa cap again, so its pictures must be the same files as a run without `--hat`. In all three
the hats are put on while the pet shows, the way the app swaps them. Without `--hat` the pictures
are the Santa cap's, as before hats could change. `--hat <season>` (`winter`, `autumn`, `spring`,
`summer`, `rain`, `confetti`, `halloween`, `valentines`, `new-year`) puts on that season's hat,
made by `season_hat` as in the app; `--hat winter` gives the same pictures as no `--hat`.

The corner pictures need the pet's art, which is not in git. `petart::list` looks in
`Resources/pets/` two folders above the binary (the app bundle's place; for a build in
`target/debug` that is `target/Resources/pets/`) and in
`~/Library/Application Support/WinterIsComing/pets/`. A link from one of those to `assets/pets`
is enough.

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
