# Seasons: decisions made for you

Every place where I would have asked. Newest at the bottom.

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
