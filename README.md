# WinterIsComing

A Claude Code pet for your Mac with a season around it, written in Rust.

Clawd, a small pixel pet, sits in the bottom-right corner and shows what your Claude Code sessions
are doing. Around him the desktop has a season: snow in winter, leaves in autumn, petals in spring.
The app lives in the menu bar, and clicks always pass through whatever is falling.

## What it does

- **A Claude Code pet.** Clawd shows what your sessions are doing. Click him to open a tray with one
  row per session, so you can allow a permission request or type a reply without switching windows.
  He always runs, with or without a season.
- **Seasons.** One season is on at a time, or none. Pick it from the menu, or let it follow the
  calendar. Each season has its own falling pieces, its own piles, its own light colours, its own
  settings and its own hat for Clawd.

  | Season | What falls |
  |---|---|
  | Winter | Snow that drifts on the wind and piles up on windows and along the bottom of the screen |
  | Autumn | Leaves that weave and turn over, and heaps of leaves |
  | Spring | Cherry blossom petals, light and slow, in thin piles |
  | Summer | Nothing falls. Fireflies come out after dark |
  | Rain | Fast streaks with small splashes where they land |
  | Confetti | Paper pieces and streamers, for New Year and birthdays |
  | Halloween, Valentine's Day, New Year | Holiday looks built from the seasons above |

  ![Autumn](docs/seasons/autumn.png)

- **Winter extras.** Santa's sleigh beside the cursor, Christmas lights under the menu bar, frost
  in window corners, Santa flyovers, a penguin, and a Play Mode where you roll snowballs and build
  a snowman. All of it is off until you turn it on. Drag a window slowly and its snow comes along.
  Shake it and the snow breaks off.
- **Themes.** Five winter presets, from Quiet Winter to Winter Playground, set everything up in one go.

## Install

You need macOS 14 or later and Rust 1.82 or later.

```bash
git clone https://github.com/alphagengar1/winter-is-coming-rs.git
cd winter-is-coming-rs
zsh Scripts/bundle.sh --install
open /Applications/WinterIsComing.app
```

Look for the snowflake in the menu bar. Everything is set from there. Piles on the Dock need the
Accessibility permission, and the app asks for it the first time.

## Memory

About 76 MB, and it stays there: the number was the same after 18 hours of running a snowstorm at
60 frames a second with lights and the pet on (M2 MacBook Air, built-in display).

```mermaid
pie showData
    title Where the 76 MB goes
    "Screen surfaces" : 31
    "App data" : 14
    "Graphics card" : 11
    "Drawing" : 10
    "System libraries" : 10
```

## Credits

A Rust rewrite of the Swift app [winter-is-coming](https://github.com/risshhabh/winter-is-coming),
which is based on [WINTER_IS_COMING](https://github.com/yike-shi/WINTER_IS_COMING) by Shi Yike.

The other seasons take their motion numbers, shapes and colours from these projects. No code or
picture files were copied in; the numbers were converted and the shapes redrawn in Rust.

- Petals and rain: the Desktop Weather mod for
  [Windhawk](https://github.com/ramensoftware/windhawk-mods) by mikybuilds (MIT, by that
  repository's rule for mods with no licence line).
- Petal shape and pinks: [sakura-canvas](https://github.com/599316527/sakura-canvas), MIT,
  Copyright (c) 2014 Kyle He.
- Confetti: [canvas-confetti](https://github.com/catdad/canvas-confetti), ISC,
  Copyright (c) 2020, Kiril Vatev.
- Rain splashes: [js-rain](https://github.com/auranym/js-rain), MIT, Copyright (c) 2024 auranym.
- Heart outline: [tsparticles](https://github.com/tsparticles/tsparticles), MIT,
  Copyright (c) 2020 Matteo Bruni.

[MIT](LICENSE) licensed.
