# Seasons: report

Branch `claude/seasons-fe6d6a`, cut from `main` at `d45790f`. Nothing is pushed, nothing is installed, and your running copy was not touched.

## What was built

- **Clawd is the core.** The pet, the tray and the hooks run in every season and with no season. Snow is now one season among ten choices.
- **A season is a switchable part.** One at a time, or none. Each has what falls, how it piles, its light colours, its own settings (amount, size, speed, wind, piles, lights) and its own hat for Clawd.
- **Picking a season.** A Season submenu at the top of the menu and a Season tab first in Preferences. "Follow the Calendar" picks by date; a birthday setting gives Confetti on that day. Picking by hand turns the calendar off.
- **The pile, solved once.** The pile shader lays single pieces (leaves, petals, confetti) on the pile's shape, from the same pictures that fall. Snow keeps its own code, word for word.
- **The seasons:** Winter (as before), Autumn, Spring, Summer (fireflies after dark), Rain, Confetti, and the holiday looks Halloween, Valentine's Day and New Year.
- **A new crate, `winter-seasons`** (inside the workspace, nothing from outside): one file per season with its numbers and its pictures. `crates/winter-seasons/NOTES.md` has "How to add a season".
- **Tools:** `--snapshot DIR [names]` draws whole scenes off screen with the real shaders; `--smoke N --season NAME [--night]` starts a timed test copy in a season.

All art is drawn in code. No picture or code files were copied in. Where a season was taken from an open-source project, its numbers were converted and its shapes redrawn; the sources are in the README credits.

## Pictures

| Season | Picture |
|---|---|
| Winter (before the change, unchanged after) | ![](seasons/before/winter-gentle.png) |
| Autumn | ![](seasons/autumn.png) |
| Autumn, full heaps | ![](seasons/autumn-heap.png) |
| Spring | ![](seasons/spring.png) |
| Summer at night | ![](seasons/summer.png) |
| Rain | ![](seasons/rain.png) |
| Confetti | ![](seasons/confetti.png) |
| Halloween | ![](seasons/halloween.png) |
| Valentine's Day | ![](seasons/valentines.png) |
| New Year | ![](seasons/new-year.png) |
| The hats | ![](seasons/hats.png) |

Each hat on the real pet is in `docs/seasons/hat-<season>.png`. Light-desktop and heap pictures of each season are in `docs/seasons/` too.

## What must not change: how each was checked

| Promise | Check | Result |
|---|---|---|
| Winter looks and behaves the same | Five winter scenes drawn before any change and again at the end, compared by a hash of every pixel (`docs/seasons/winter-hashes.txt`). A test also pins the snow's whole state after a fixed run. | All five hashes equal. The pinned test passes. |
| Saved settings keep working | One of the five scenes (`winter-saved`) is drawn from a copy of your real `settings.v3.json`; tests load old files with none of the new keys. Your real file was only read once, to copy it. | Same picture as before. An old file loads as Winter, picked by hand, every old value kept. Only new keys were added. |
| Memory and CPU | See the numbers below. | No change that the measurement can see. |
| Pet, tray and hooks | Corner pictures of the pet (34 of them) compared before and after with the Santa cap. The end review read the change for anything touching them. | Pictures identical byte for byte. Only the hat was touched. |

`cargo test --workspace`: 588 tests pass, none fail. The bundled app builds with `zsh Scripts/bundle.sh` (not installed); it is `WinterIsComing.app` in this worktree.

## Memory and CPU

Measured once at the end on this Mac (M2 Air, built-in display) with your settings copy (storm, lights on), each run a timed test copy with a scratch home folder. The "before" build is the commit right after the picture tool went in. Test copies have no Claude sessions and no pet showing, so the memory figure is lower than the README's 76 MB; what counts is before against after under the same conditions. Your installed copy was running the whole time.

| Run | CPU, mean | Memory footprint |
|---|---|---|
| Winter before, 60 s | 5.7% | 61 MB |
| Winter after, 60 s | 5.5% | 65 MB |
| Winter before, two 20 s repeats | 6.3%, 5.7% | 65 MB, 65 MB |
| Winter after, two 20 s repeats | 6.3%, 5.8% | 60 MB, 58 MB |
| Autumn after, 25 s | 5.0% | 50 MB |
| No season after, 25 s | 0.8% | 22 MB |

CPU and memory are the same before and after, inside the spread between runs. One thing I could not settle: the drawing time per frame and the quality the app picked for itself jumped around from run to run for both builds (before: 0.7 to 1.7 ms, quality 0.57 to 1.0; after: 1.4 to 3.6 ms, quality 0.5 to 1.0). The Mac was in use, so I cannot say whether the new build draws a little slower or the runs were just uneven. Worth a look in normal use: if snow looks thinner than you are used to, that is the sign.

## What you need to check by hand

Nobody has watched any of this move. Everything was judged from still pictures, tests and reading the code. `docs/manual-tests.md` has a "Seasons" section with the full list; the main ones:

1. The Season menu on screen: the submenu, the ticks, winter's items in their old order, and the items other seasons get (Lights, Piles Up, Pause, Clear Piles).
2. Switching season live: the sky and the piles clear at once, the new pieces start, and Clawd's hat changes.
3. No season: nothing stays frozen on screen, Clawd and the tray work, and the status lights still show under the menu bar while a session waits.
4. Follow the Calendar: turn it on today and it should stay Winter. The rule is in `Season::for_date` in `crates/winter-core/src/season.rs`.
5. The Season tab in a real window, and that the new settings survive a restart.
6. Summer after 8 in the evening: fireflies come out. By day the desktop is empty on purpose.
7. How each season moves: leaves weaving, petals turning, confetti flashing, rain speed. Still pictures cannot show it.
8. Rain at a high Amount: watch CPU. It is about 320 drops at the middle setting.

Known weak spots, for your eye:

- Leaves, petals, hearts and bats turn edge-on now and then and show as thin slivers. Hearts and bats can fall sideways.
- Thin piles (Spring, Confetti, holidays) read as a dotted line one piece deep.
- Halloween's dark leaves are dim on a dark desktop.
- Every hat is about two thirds the width of Clawd's head, as the Santa cap always was.
- In Summer the top half of the Amount slider does nothing (the count stops at the middle-of-slider maximum).
- A Santa already crossing the screen finishes his flight after you switch away from Winter.
- Winter's wind sound keeps playing in other seasons if it is on.
- With "Pause on battery power" on, the status lights hide on battery in no-season mode too.
- The licence of the Windhawk mod (source for petals and rain numbers) is MIT only by that repository's general rule; the file itself has no licence line. Nothing was copied from it, only numbers and outlines.

Not from this work, found on the way and left alone: applying a Theme resets the Claude settings (`claude*` keys) to their defaults.

To try it: quit your running copy, then from this worktree run `zsh Scripts/bundle.sh --install`. I did not do this.

## Every decision made for you

Also in `docs/seasons-ledger.md`. Rows 18 to 20 are your own instructions from the evening.

| # | Decision | Why |
|---|---|---|
| 1 | No questions up front; I skipped the usual "ask before designing" step. | You said not to wait for approval at any step. |
| 2 | Old settings files load as Winter, picked by hand. "Follow the calendar" is off until you turn it on. | Nothing about your current setup should change by itself. With it on, your snow would turn into confetti on Dec 31 without you asking. |
| 3 | The app keeps its name, bundle id and settings folder. | Renaming would lose your Accessibility permission, your login item and your saved settings. The README now leads with Clawd. |
| 4 | Winter's code is not rewritten onto the new general path. It keeps the code it has; other seasons use a new branch beside it. | It is the only way to promise "exactly the same" and prove it byte for byte. The cost is two paths in the flake code. |
| 5 | A real picture tool first (`--snapshot`, real shaders, off screen), before any season code. | The existing snapshot test only drew the light strand. Proof needs pictures of the whole scene from before the change. |
| 6 | The pile is solved in the shader: pieces are laid on the pile's shape from the same pictures that fall. Not a tint, and not hundreds of extra sprites. | A tinted smooth mound looks like sand. Sprites would cost CPU every frame. The shader costs nothing on the CPU and works for every season. |
| 7 | New internal crate `winter-seasons` (inside the workspace, nothing from outside). | One file per season holding its numbers and its pictures, so a new season really is "pictures and numbers". |
| 8 | Each season has its own small set of settings (amount, size, speed, wind, piles, lights). Winter keeps all its existing settings where they are. | "Each season has its settings", without touching winter's saved keys. |
| 9 | Santa, the penguin, frost, the sleigh cursor, the trail, bells and Play Mode belong to Winter only. Lights work in every season with that season's colours. | They are winter things. You asked for holiday looks built from "the above plus the lights". |
| 10 | With no season, the overlay windows stay (empty) so the strip under the menu bar can still show Claude's status lights. | That strip is part of the Claude feedback, which must keep working. The model does not run and the big renderer is released. |
| 11 | Switching season clears what is in the air and on the ground at once. | Old snow drawn as leaves for a few seconds would look wrong; mixing two materials in one pile is not supported. |
| 12 | Calendar is for the northern half of the world, and Rain is never chosen by it. A birthday setting gives Confetti on that day. | You are in California. Rain by date makes no sense. "Confetti, for New Year and birthdays." |
| 13 | The "before" build for the speed and memory comparison is the commit right after the picture tool was added, not `main` itself. | Only that build can be started for a timed run with a copy of your settings and a scratch home folder. It differs from `main` only by the test tools; the app's own drawing and stepping code is the same. |
| 14 | An unknown season name in a settings file reads as Winter instead of failing. | If you ever open a newer settings file with an older copy of the app, your other settings must still load. |
| 15 | Each pile gets its own fixed pattern of pieces (a number stored with the pile), and up to six pieces can overlap at one spot. | Without it every window's heap showed the same leaves in the same places. Six is what it took for heaps to look full instead of dotted. |
| 16 | The rain hat is a bell-shaped fisherman's hat with a back flap. | The first drawing read as a helmet in review. Its fit on the real pet is on the list of things for you to check. |
| 17 | The Season controls go first in the menu and on the first tab of Preferences; Winter's own items only show while Winter is the season. | "Clawd is the core" and seasons are a part you switch: the switch should be the first thing you see, and a menu full of snow items makes no sense under falling leaves. |
| 18 | You said mid-way (Dec 20, evening): take from work online where possible, as the app itself was taken from winter-is-coming. From there on each season's motion numbers, shapes and colours are ported from an open-source project, and only from ones whose licence allows it (MIT, ISC, BSD, Apache, CC0). Each is named in the README credits. No picture files are copied in: shapes are redrawn in code from the source's paths. Autumn was already built before you said this and is kept. | The repo is public, so anything copied needs a licence that allows copying, and a credit. Projects with no licence are read for ideas only. |
| 19 | You said: use Opus and Sonnet for most agents and keep 20% of the week's usage. I stopped the agents running on the top model, restarted the unfinished one on Opus, and every agent after that is Opus or Sonnet. | Your instruction. At that point the week stood at 51% used overall and 76% for the top model. |
| 20 | You said: no review after every piece, one small review at the end, by light reasoning against how the snow already works; you are the tester. I stopped the per-piece reviews that were running (Autumn and the app piece were merged unreviewed, on their builders' own checks), and the remaining seasons are built with one look at one picture each, not rounds of tuning. | Your instruction. The cost is that more is left for you to judge by eye; the report lists it. |
| 21 | In a season where nothing falls yet, and with no season, the app un-hides the strip under the menu bar by hand each frame. | The strip hangs under the big drawing layer, which hides itself when it has nothing to draw; winter never meets this. A cleaner fix means changing how the layers are stacked, which touches winter's drawing, so I left it. |
| 22 | Spring, Confetti and Rain were built side by side, not one after another; the holiday looks came after them. | Each is its own file, so they cannot collide, and it saved about an hour. |
| 23 | Summer: nothing falls. Fireflies come out between 8 in the evening and 5 in the morning by the Mac's clock, and leave over about ten seconds when the hour passes. By day a Summer desktop is empty (the lights can still be on). | "Summer fireflies at night". A fixed pair of hours is simple and needs no location. The menu says "Summer (fireflies after dark)" so an empty daytime desktop is not a surprise. |
| 24 | Fireflies and Autumn are written for this app, not ported. | Both were built before you asked for online sources. The search found nothing clearly better for leaves that the engine did not already do; the firefly sources it found use the same idea (wander, blink). |
| 25 | Winter's wind sound keeps playing in other seasons if you have it on. | Wind fits leaves and rain. Bells and Santa stay winter-only. Say if you want other seasons silent; it is a one-line change. |
| 26 | The end review was one reader on Opus, reading the whole change against how the snow works, with nothing run. It found nothing that had to be fixed. | Your instruction to keep the review small. Its four notes are in the report. |
