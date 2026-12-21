# The corner pet: a Codex-style pet with the notifications attached

Status: draft for the user's approval (2026-12-19). Follows
`2026-12-16-claude-status-design.md`; the status core from that design stays.

## Intent

The Claude pet in the bottom-right corner becomes an animated pet that works like the pet in the
Codex desktop app, and the notification cards join it: one thing in one corner that shows what
every Claude Code session is doing and lets the user answer it. It is for the user's own use on
his own Mac. Nothing is distributed.

Why: today the pet is one still picture per pose and the cards live in the opposite corner. The
user wants the character and the notifications to be one thing, as in Codex.

## What the user asked for and decided

- "More like the pet that comes with Codex" (2026-12-19).
- The character and the notification system unified, as Codex does it (2026-12-19).
- The pet stays in the corner. It is not dragged or thrown around the screen (2026-12-19).
- It replaces the current Clawd (2026-12-19).
- Personal use only; studying and reusing the Codex app's pet art and behaviour on his own
  machine is fine with him (2026-12-19).
- Standing from 2026-12-16: the look stays calm; later seasons get their own look.

## What it looks like

```
                                   ┌──────────────────────────────┐
                                   │ ● api-server            ✕  ⌄ │
                                   │ Claude wants to run:         │
                                   │ cargo test --workspace       │
                                   │ [Allow] [Always Allow] [Deny]│
                                   ├──────────────────────────────┤
                                   │ ✓ kb dashboard               │
                                   │ Done. The widget now reads…  │
                                   ├──────────────────────────────┤
                                   │ ◌ winter-is-coming-rs        │
                                   │ Editing draw.rs              │
                                   └──────────────────────────────┘
                                                          (2)
                                                         ┌────┐
                                                         │ pet│
      ~~~~~~~~~~~~~~~~~~ snow on the ground ~~~~~~~~~~~~~│    │~~~
```

The pet stands in the bottom-right corner of the main display, where Clawd stands now. The tray
of rows sits right above it, its right edge near the screen edge, growing upward.

## Goals

1. An animated pet in the Codex pet format, in Clawd's place.
2. The tray: one row per session, attached to the pet, replacing the top-right cards.
3. Everything the cards do today still works from a row: Allow, Always Allow, Deny, Answer in
   Terminal, Open, Dismiss, the reply box, a question's choices, the full message.
4. Any pet in the Codex format works when its folder is dropped into the app's pets folder.
5. The pet and the tray keep working while snow is paused (today the pet vanishes then).

## Non-goals

- Dragging, throwing, resizing by a handle, wandering, or remembering a position.
- The "look toward the pointer" poses of newer pets (the two extra rows are read past, not used).
- Quick chat, voice, or anything else Codex added to its pet after May 2026.
- Making new pet art. Hatching pets.
- Changing the server, the lights, the sounds, the hotkeys or the menu. They stay as they are.
  The hooks and session rules change only as "Working rows need two more signals" below says.

## Anti-goals

- A pet that nags: no bouncing or flashing that goes on while nothing needs the user.
- A request that can be missed: a row that needs an answer must never be hidden by folding,
  by other rows, or by scrolling.
- Anyone else's art or code committed to this repository.

## Constraints

- macOS 14+, `objc2` crates only, no async runtime, no web views (as before).
- No new image-decoding crate: the sprite sheet (WebP or PNG) is decoded by macOS itself.
- Memory: at most about 8 MB more than today with one pet loaded. A full sheet is 11.5 MB
  decoded, so scale it down to the size it is drawn at (times the screen's scale) when loading.
- Nothing wakes the app while the pet is idle and the tray is empty beyond what the idle
  animation itself needs. Reduce Motion shows a still frame and no timers.
- The repository stays free of third-party art: pet sheets live in the git-ignored `assets/`
  folder and in the built app, the same way the Clawd art does today (`Scripts/bundle.sh`).
- The app stays MIT. Ideas may come from the open-source pets; no code from claudepet (no
  license) or Clawd on Desk (AGPL-3.0).

## Approaches

Considered on 2026-12-19, after the user said the pet stays in the corner.

**A. Keep the pet in the snow drawing; add an unseen click window over it and a separate tray
window.** The pet stays part of the snow scene. But the snow drawing stops when snow is paused
or on battery, so the pet would still vanish then while its tray stayed; and three pieces have
to be kept lined up.

**B. One small window in the corner that holds the pet and the tray. (Chosen.)** The pet no
longer depends on the snow drawing, so it stays when snow is paused. Clicks and hover are
ordinary window events. The cost: the pet is drawn above the snow, not in it; it follows the
height of the snow on the ground so it still looks like it stands on it.

**C. Keep the pet in the snow drawing with no clicks on it; the tray stands alone above it.**
Least work, but no folding by clicking the pet, no hover hop, and it vanishes when paused.

The user handed over how it gets built; B is Claude's pick, because it is the only one that
meets goal 5 and it removes the lining-up problem.

## Design

Marked (user) where the user decided it; everything else is Claude's call and open to change.

### The pet

- **Character: Clawd** (user, 2026-12-19: the animated Clawd replaces the still Clawd he has).
  The art is the community pet "Clawd" with the id `clawd-svg` on codex-pets.net (by
  godxxy1229, github.com/godxxy1229/clawd-codex-pet): the plain Clawd, the same shape as today's,
  with a blink for idle, typing at a keyboard for working, a head tilt for waiting, a magnifier
  for review, a slump for failed, a wave and a hop. Which Clawd pet is Claude's pick out of six
  found there; the others (`clawd`, `clawd-chef`, `clawd-laptop`, `clawd-music`, `clawd-crab`)
  work the same way if he prefers one.
- **The Santa cap stays** on Clawd. The app finds the top of the head in each frame the way it
  does for each pose today (the highest row of Clawd's body colour near the middle) and sets the
  cap there. The cheeks and the bubble icons go: the tray now says what the bubbles said. A pet
  whose head cannot be found gets no cap.
- **Where the art comes from.** `Scripts/bundle.sh` fetches the pet's zip from codex-pets.net
  once into git-ignored `assets/pets/clawd/` (`pet.json` and `spritesheet.webp`) and copies it
  into the built app, as it does for the Clawd SVGs today. At run time the app also reads pet
  folders from `~/Library/Application Support/WinterIsComing/pets/<name>/`; when there is more
  than one pet, Preferences shows a picker. With no pet art at all there is no pet; the tray
  still works, anchored to the corner. The Clawd SVG code, its bundling and the `resvg`
  dependency are removed.
- **Place.** Bottom-right of the main display (user: stays in the corner), feet on the ground
  snow where Clawd's are. While snow is paused it stands on the bottom of the screen (above the
  Dock if the Dock is there).
- **Size.** Clawd fills only about half of each cell of this sheet, so the default is a cell
  96 pt wide, which draws Clawd about as big as today (45 pt). A size setting in Preferences,
  64 to 160 pt per cell.
- **Animation by state.** The state is the most urgent session: needs you, then failed, then
  done, then working (Codex's order).

  | State | Row played | How |
  |---|---|---|
  | Nothing happening | idle | slow loop |
  | A session is working | running (the laptop) | loops while it holds |
  | A session needs you | waiting | loops while it holds |
  | A session finished, row not yet read | review | 3 times, then idle |
  | A session failed, row not yet read | failed | 3 times, then idle |
  | Pointer over the pet | jumping | while hovered |
  | The pet first appears, or a new pet is picked | waving | 3 times, then the state |

  Codex itself plays every row 3 times and then idles; looping "working" and "needs you" is a
  deliberate difference so a glance at the pet is enough.
- **Click the pet:** fold or unfold the tray. Folded is remembered across launches.
- **Badge.** When the tray is folded and rows exist, a small round badge on the pet shows how
  many, in the colour of the most urgent one.
- **Preferences.** "Show the Claude pet" stays (the setting keeps its stored name
  `claude_snowman`); the size, and the picker when there are several pets, sit beside it.

### The tray

- **Replaces the cards.** The top-right cards are gone. "Show cards" in Preferences becomes
  "Show the tray"; off still hands permission requests straight back to Claude Code.
- **One row per session**, not one per event. A session with two open permission requests shows
  both requests in its row, one under the other, each with its own buttons.
- **Which sessions get a row:** working, needs permission, asked a question, done (until read),
  failed (until read). Working rows are new; cards never showed them.
- **Order:** needs you first, then failed, done, working; newest first inside each.
- **A row shows:** a status mark (spinner, clock, check, warning) in the event's colour, the
  chat's name on one line, and two lines of text:
  - working: what Claude is doing now, from the last tool event ("Running `cargo test`",
    "Editing draw.rs", "Reading NOTES.md"), else "Thinking";
  - needs permission: "Claude wants to run:" and the command, as on the card today, with Allow,
    Always Allow (when Claude Code suggests a rule), Deny, and Answer in Terminal (not for the
    Claude app);
  - question: the question and its choices, as on the card today;
  - done / failed: what Claude last said.
- **On hover a row shows:** ✕ to dismiss, a chevron to expand to the full message (only when
  there is more), and Reply, which opens the one-line reply box the cards have today (Enter
  sends, Escape closes).
- **Click a row:** open that chat (the existing jump: the exact chat in the Claude app, the
  Ghostty terminal, tmux).
- **When a row goes away:** the same rules as the cards. Needs-you rows go when answered, when
  the connection closes or times out, or when the session stops. Done and failed rows stay until
  dismissed, opened, or the session goes back to work or ends. Working rows go when the session
  stops (they turn into done or failed rows) or ends. Dismissing a working row hides it until
  that session's state changes.
- **Folding.** Folded hides working, done and failed rows. Rows that need you always show, even
  folded.
- **Room.** About 320 pt wide. At most four rows are fully visible; past that the list scrolls,
  with a small "+N more" pill at the far end. Rows that need you are first, so they are never
  the ones scrolled away.
- **Look.** The dark winter card look and its event colours, as rows with rounded corners.
  Rows slide in and out calmly (about 0.18 s); none of it moves under Reduce Motion.
- **Which screen.** The main display, with the pet. (The cards followed the pointer's screen;
  the tray does not, because the pet does not move.)

### Working rows need two more signals

Working sessions had no card, so two gaps did not show before. Both are Claude's calls.

- **What is running now.** The app only hears about a tool after it ends (`PostToolUse`), so a
  five-minute `cargo test` would show the step before it. Add a `PreToolUse` hook (same local
  call, 5 s timeout, never blocks or answers): the row then says what is running while it runs.
- **Interrupted sessions.** Pressing Escape in Claude Code sends no `Stop`, so the session would
  stay "working", with a spinner row and the laptop animation, until the 2-hour prune. Claude
  Code has an `Interrupt` hook for this (checked against its hook documentation, 2026-12-19; it
  takes HTTP hooks): install it and treat it as the session going quiet. `PostToolUseFailure` is
  installed too, so a failed tool ends its "running" line. As the fallback when no signal comes:
  a working session with no tool mid-run and no event for 10 minutes turns quiet, and one with a
  tool mid-run after 30 minutes. A quiet session has no row and does not count for the pet; its
  next event brings it back.
- **Existing installs.** The hooks already in `~/.claude/settings.json` lack the new entries.
  At launch, if the app's entries are there but not the current set, it rewrites its own entries
  (with the usual backup), so the user does not have to press Connect again.

### What stays exactly as it is

Connect/Disconnect and the other hooks, the local server and its token, the other session states and pruning, the
light strand's colours, the sounds, the hotkeys (Control-Shift-Y / N act on the newest request),
the menu's Claude Sessions section and the count beside the menu-bar icon, reply delivery to the
Claude app, Ghostty and tmux.

## Reference: the Codex pet format

Read from the user's installed Codex app (version 26.519) and confirmed against OpenAI's public
`hatch-pet` skill and the Codex CLI source.

- One image per pet, PNG or WebP, 1536 x 1872: 8 columns by 9 rows of 192 x 208 cells,
  transparent background, unused cells empty. Newer pets are 1536 x 2288 (11 rows); rows 9 and 10
  are pointer-look poses and are ignored here (the chosen Clawd sheet is this taller kind).
  Accept both sizes; reject anything else.
- A custom pet is a folder with `pet.json` (`id`, `displayName`, `description`,
  `spritesheetPath`, all optional; the sheet defaults to `spritesheet.webp` and must be inside
  the folder) and the sheet.
- Rows, frames used, and frame times in ms (the last frame of a row is held longer):

  | Row | Name | Frames | Each | Last |
  |---|---|---|---|---|
  | 0 | idle | 6 | 280, 110, 110, 140, 140 | 320 |
  | 1 | running-right | 8 | 120 | 220 |
  | 2 | running-left | 8 | 120 | 220 |
  | 3 | waving | 4 | 140 | 280 |
  | 4 | jumping | 5 | 140 | 280 |
  | 5 | failed | 8 | 140 | 240 |
  | 6 | waiting | 6 | 150 | 260 |
  | 7 | running | 6 | 120 | 220 |
  | 8 | review | 6 | 150 | 280 |

- The idle loop is played six times slower than the table (1680, 660, 660, 840, 840, 1920 ms).
- Rows 1 and 2 are for dragging and are not used here.
- Codex's own tray, for comparison: 276 wide, rows with an 18 pt corner, a one-line title and a
  two-line body, hover controls for dismiss / expand / reply, a count badge on the pet.

## Left to the builder

- How the window is built (one panel or a panel with layers), how the sheet is decoded and
  scaled, and how frames are stepped, within the constraints above.
- Exact paddings, fonts, corner sizes and animation curves of the rows, keeping today's card
  look.
- How the pet's window learns the height of the ground snow.
- How `bundle.sh` fetches and unpacks the pet (the site's download address for a pet is
  `https://codex-pets.net/api/pets/<id>/download`; the sheet alone is at the `spritesheetUrl` its
  `/api/pets/<id>/share-data` gives), and what it does when the fetch fails (the pet is then
  simply missing, with a line printed, as for Clawd today).
- Where the Clawd code and bundling are removed, and which tests replace the Clawd ones.

## To test on the Mac

1. The pet and tray stay visible and answer clicks while snow is paused and on battery.
2. A permission request arriving while the tray is folded shows its row at once.
3. Typing in a row's reply box does not take focus away from the app in front for good.
4. The pet's feet meet the snow line as snow piles up and melts.
5. Memory with a pet loaded stays within about 8 MB of today.
6. Five or more sessions at once: the rows that need you are on top and reachable.
7. The Santa cap sits on Clawd's head in every animation, including the tilted frames.
