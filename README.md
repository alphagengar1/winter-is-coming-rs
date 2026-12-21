# WinterIsComing

Snow for your Mac, written in Rust.

Snow falls over your desktop, drifts on the wind and piles up on your windows and the Dock. The app
lives in the menu bar, and clicks always pass through the snow.

## What it does

- **Snow.** Flakes of different sizes, wind with gusts, and drifts that build up on windows, the
  Dock and the bottom of the screen. Drag a window slowly and its snow comes along. Shake it and
  the snow breaks off.
- **Festive extras.** Santa's sleigh beside the cursor, Christmas lights under the menu bar, frost
  in window corners, Santa flyovers, a penguin, and a Play Mode where you roll snowballs and build
  a snowman. All of it is off until you turn it on.
- **Themes.** Five presets, from Quiet Winter to Winter Playground, set everything up in one go.
- **A Claude Code pet.** A small pixel pet sits in the bottom-right corner and shows what your
  Claude Code sessions are doing. Click it to open a tray with one row per session, so you can
  allow a permission request or type a reply without switching windows.

## Install

You need macOS 14 or later and Rust 1.82 or later.

```bash
git clone https://github.com/alphagengar1/winter-is-coming-rs.git
cd winter-is-coming-rs
zsh Scripts/bundle.sh --install
open /Applications/WinterIsComing.app
```

Look for the snowflake in the menu bar. Everything is set from there. Snow on the Dock needs the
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
[MIT](LICENSE) licensed.
