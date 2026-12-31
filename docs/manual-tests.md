# Manual checks

Things the automated tests cannot see. Run after `zsh build.sh` (or open the bundled app).
Start with Snowstorm for a few minutes so the piles are worth moving.

## Seasons

The app is Clawd with a season around him. These need the running app and eyes; the automated
tests only cover the decisions (which season, which menu items, which tag).

### Winter is as it was

- [ ] With Winter showing, open the ❄︎ menu: the first item is "Season", then Pause Snow, Theme, the weather presets, Christmas Lights, Mute All Sound, Clear Snow, the Claude items, Preferences, Quit. Cursor Effect, Cursor Trail, Sleigh Bells, Fly Santa Now, Show an Event Now and Play Mode are not in the menu.
- [ ] Each of them still does what it did: change the weather, pick a theme, switch the lights, clear the snow. P, M, C, comma and Q still work while the menu is open.
- [ ] With any other season showing, the menu has three levels for it (for Rain: Drizzle, Rain, Downpour). Picking one changes how much falls and moves the tick; moving Amount in Preferences to a value between clears the tick.
- [ ] The pet wears the Santa cap and stands on the snow at the bottom of the screen.

### Switching season

- [ ] ❄︎ → Season: "Follow the Calendar", a line, None, Winter, Autumn, Spring, Summer (fireflies after dark), Rain, Confetti, a line, Halloween, Valentine's Day, New Year. The season showing has a tick.
- [ ] Pick Autumn: the snow in the air and every pile go at once and autumn starts. The menu now has "Pause Autumn", "Lights", "Mute All Sound" (and "Piles Up" and "Clear Piles" once autumn can pile), and none of winter's items.
- [ ] "Lights" on: a string of lights in the season's colours appears under the menu bar. Off: it goes. Wait ten seconds with the lights on and nothing falling: the lights are still there.
- [ ] "Piles Up" off: nothing builds up any more. "Clear Piles" (or C): the piles go.
- [ ] "Pause Autumn": everything of the season leaves the screen, the pet stays and drops to the screen's bottom edge. "Resume Autumn" brings it back, with no old picture flashing up first.
- [ ] Go through every season in turn, ending on Winter: each one starts clean, and winter is back exactly as it was, with its own settings untouched (weather, theme, lights, cursor effect).
- [ ] Preferences → Decorations → "Fly Santa Now" and "Show an Event" do nothing while another season shows.

### The hat on the live pet

- [ ] With the pet showing, pick each season: the hat changes at once (Santa cap, acorn cap, flower crown, straw hat, yellow rain hat, party cone, witch hat, heart headband, top hat), the pet does not jump or blink, and its feet stay where they were. Compare with `docs/seasons/hat-<season>.png`.
- [ ] A tall hat (party cone, witch hat) is not cut off at the top, also while the pet jumps on hover. The badge and the limits gauge keep their places beside the pet.
- [ ] Pick None: the pet has no hat. Pick Winter: the Santa cap is back.
- [ ] Change the pet's size in Preferences → Claude while a hat other than the Santa cap is on: the hat scales with the pet and stays on the head.
- [ ] The resting pet is still see-through and turns solid on hover, whatever the hat.

### No season

- [ ] Pick None: nothing falls and nothing is on the windows or the ground. The menu has Season, Mute All Sound, the Claude items, Preferences and Quit; no Pause, no Clear.
- [ ] The pet stands on the screen's bottom edge, with no hat. Its tray, the badge, the limits gauge and the numbers card work as before: click the pet to fold the tray, click the gauge.
- [ ] Start a Claude Code session and make it ask for a permission: the short strand of lights appears under the menu bar and breathes amber, the row appears above the pet, Allow works. Let a session finish: the strand blinks, then stays gently green and gold until the row is dismissed, then goes.
- [ ] With no session waiting there is nothing under the menu bar.
- [ ] In Activity Monitor the app uses less memory with None than with Winter, and next to no CPU.
- [ ] Pause Snow in Winter, then pick None: the status lights still work (the pause is lifted). Pick Winter again: it snows, not paused.
- [ ] Lock the screen and unlock it with None showing: the status lights still appear when a session waits.
- [ ] Pick Winter after a while on None: snow starts falling at once, the pet climbs back onto the snow as it builds up, and nothing is left over from before.
- [ ] Known limit: with "Pause on battery power" on and the Mac on battery, the status lights are hidden with None too.

### The calendar

- [ ] ❄︎ → Season → Follow the Calendar: it gets a tick and the season becomes today's (December to February winter, March to May spring, June to August summer, September to November autumn; October 25 to 31 Halloween, February 14 Valentine's Day, December 31 and January 1 New Year).
- [ ] Pick any season by hand: the tick on "Follow the Calendar" goes and the season stays as picked.
- [ ] With the calendar followed, set the birthday on the Season tab to today: Confetti starts at once. Set it to another day: back to the date's season within a few seconds.
- [ ] With the calendar followed, quit, change the Mac's date to another season (System Settings → General → Date & Time), start the app: it comes up in that season. Change the date while it runs: the season follows within about ten seconds. Set the date back.
- [ ] With the calendar off, changing the Mac's date changes nothing.

### The Season tab

- [ ] Preferences opens on the Season tab. The popup shows the season showing; "Showing now: …" names it and says whether the calendar or you picked it.
- [ ] In Winter and with None the four sliders and two switches are greyed out, and the last line says "Winter's own settings are on the Snow, Cursor and Decorations tabs." (or that there is nothing to adjust).
- [ ] In another season the sliders change what falls at once: more or less of it, bigger, faster, windier. "Lights in the season's colours" and the menu's "Lights" are the same switch, and so are "Piles up" and "Piles Up".
- [ ] Tune Autumn, switch to Spring, tune it differently, switch back: each season kept its own numbers.
- [ ] Birthday: pick a month with the day on None: the day becomes 1. Pick None in either popup: both go to None.
- [ ] The Snow, Cursor, Audio, Decorations, Performance, Claude and General tabs look and work as before.
- [ ] "Restore Defaults" goes back to Winter, picked by hand, with no birthday.

### Surviving a restart

- [ ] Pick a season, tune it, set a birthday, quit and start again: the same season with the same tuning, the pet in the same hat, the birthday still set.
- [ ] Same with "Follow the Calendar" on: still on after a restart.
- [ ] Same with None: the app starts with nothing falling, the pet bare-headed on the bottom edge, status lights working.
- [ ] A settings file from before seasons (no `season` key) starts as Winter, picked by hand, exactly as before.

## Dragging a window

- [ ] Drag slowly (a few centimetres a second): the pile rides along, attached to the top edge. No powder.
- [ ] Drag at a brisk, steady pace: a thin trickle of powder trails off; most of the pile stays.
- [ ] Start a drag with a sharp flick: part of the pile slides back along the top and some breaks away.
- [ ] Drag fast and stop dead: snow carries on forward off the window.
- [ ] Drag straight up or down quickly: same behaviour as sideways.
- [ ] While dragging, the pile does not visibly lag behind the window at slow speeds.

## Shaking

- [ ] One quick back-and-forth: some snow comes off as fine powder.
- [ ] Keep shaking for a second: each reversal throws more; the pile is nearly gone.
- [ ] Wait a few seconds, let snow rebuild, then nudge once: back to losing only a little.
- [ ] Powder spreads, drifts down and fades. No large white balls.

## Resizing

- [ ] Resize from the right edge, narrower: the snow that lost its ledge falls; the rest stays put.
- [ ] Resize from the left edge: the snow on the right does not move on screen.
- [ ] Make the window wider: existing snow stays; the new part starts bare.
- [ ] Resize only the height from the top edge: the pile moves with the top edge.

## Minimizing, closing, hiding, Spaces

- [ ] Minimize a snowy window: after a brief pause its snow falls as powder.
- [ ] Close a window: its snow falls.
- [ ] Hide an app (⌘H): its windows' snow falls.
- [ ] Switch to another Space and back: piles are as you left them (see limitations in the README).
- [ ] Enter and leave full screen: nothing strange is left behind.

## Overlap and edges

- [ ] Click between two overlapping windows several times: no snow disappears; covered snow returns when uncovered.
- [ ] At a window's rounded corners the snow line curves down with the corner and does not float off the side.
- [ ] Push a window halfway off the left, right and bottom of the screen: snow only builds on the visible part.
- [ ] Maximize a window: almost nothing falls behind it and CPU use drops.

## Dock

- [ ] The Dock never gets snow, at the bottom or at a side, shown or hidden. Flakes fall past it to the bottom of the screen.
- [ ] The app never asks for Accessibility access.

## Multiple displays

- [ ] Snow falls on every display, with a snowbank along the bottom of each.
- [ ] Arrange a second display to the left of, above, and diagonally from the main one: piles sit exactly on window tops on both.
- [ ] Displays with different scaling (Retina beside non-Retina): snow is sharp on both and positions are right.
- [ ] Drag a snowy window from one display to the other: its pile goes with it.
- [ ] Leave a window straddling two displays: its pile shows on both halves.
- [ ] Unplug the second display: the main one carries on. Plug it back in: snow starts there again.
- [ ] Change a display's resolution: snow continues without a restart.

## Cursor

- [ ] Sweep the cursor quickly through falling snow: nearby flakes are pushed aside and dragged along a little.
- [ ] Move slowly: almost no effect.
- [ ] Stop: the flakes settle back into their normal drift within a second or two.
- [ ] Menu → Cursor Stirs Snow → Off, Subtle, Normal, Strong: the effect changes to match.
- [ ] Move back and forth over a pile: no snowball appears.
- [ ] Click title bar buttons, Dock icons and menu items under falling snow, on every display: every click lands.
- [ ] Play Mode on: rolling, pushing, carrying and stacking snowballs works on the display the cursor is on.

## Snowfall and system

- [ ] Light Snow, Gentle Snowfall and Snowstorm look different and ease into each other.
- [ ] Light and dark mode: snow is visible over white and dark windows.
- [ ] Reduce Motion on: sparser, nearly windless snow, and the cursor no longer stirs it.
- [ ] Low Power Mode on: snow thins and the frame rate halves within a few seconds.
- [ ] Sleep and wake, lock and unlock: snow resumes without a burst.

## Festive cursor (menu → Cursor Effect)

### Santa sleigh

- [ ] Choose Santa Sleigh: a small sleigh with two reindeer appears beside the cursor. The system cursor itself is unchanged.
- [ ] Move the cursor: the sleigh follows a moment later and settles without bouncing.
- [ ] Move faster: the reindeer gallop faster. Move slowly: they trot.
- [ ] Sweep up and down: the sleigh noses up into climbs and down into dives, slightly.
- [ ] Reverse direction: the team wheels round and ends up behind the cursor on the other side. Tiny wiggles do not flip it.
- [ ] Stop: within a second it hovers gently and the reindeer shift their feet.
- [ ] The lead reindeer's nose never covers the pointer's tip.
- [ ] Companion Size → Small, Medium, Large: the size changes at once.
- [ ] Start typing: the sleigh fades back; it returns when you stop.
- [ ] Press ⌘0 with the menu open, or choose Normal Cursor: it disappears immediately.

### Clicks and focus, with the sleigh on

- [ ] Click buttons and links in a browser window directly under the sleigh.
- [ ] Open a menu bar menu and choose an item; open a context menu.
- [ ] Click into a text field, select text by dragging, double-click a word.
- [ ] Drag a window by its title bar; drag a file in Finder.
- [ ] ⌘Tab between apps: the front app changes normally and the overlay never takes focus.
- [ ] Hover over links and text: the system cursor still changes shape (hand, I-beam) as usual.

### Trail

- [ ] Behind the sleigh: a thin mix of gold sparkles, tiny snowflakes and the odd soft glow.
- [ ] Particles drift with the wind (try Snowstorm) and are gone in about a second.
- [ ] A slow cursor leaves almost nothing; a fast sweep leaves a light trail, never a thick ribbon.
- [ ] Cursor Trail → Snowflakes / Golden Sparkles / Festive Mix with Cursor Effect → Normal Cursor: the trail leaves the cursor itself. With the sleigh, it leaves the back of the sleigh.
- [ ] Preferences → Cursor → Trail intensity: Faint leaves noticeably less than Rich.

### Santa hat

- [ ] A small hat sits just above the pointer, swings back as you move and settles when you stop.

### Multiple displays

- [ ] Move the cursor to another display: the companion arrives there and is positioned correctly beside the cursor.
- [ ] Displays with different scaling: the companion is the same physical size relative to the cursor on both.

### Sleigh bells (menu → Sleigh Bells; off by default)

To hear every sound on its own first: `.build/release/WinterIsComing --audition 0.5`
plays the eight bell variants in turn, then the shimmer swelling and fading, and quits.

- [ ] With Sleigh Bells off (the default) there is no sound at all, whatever the cursor does.
- [ ] Turn it on with a cursor effect active. Move slowly: a very faint shimmer, no distinct bells.
- [ ] Sweep quickly: an occasional single bell over the shimmer. Bells differ slightly and come at irregular intervals.
- [ ] Scrub the cursor back and forth for 20 seconds: bells thin out; they never pile up or get loud.
- [ ] Stop moving: the shimmer fades over about half a second, with no click.
- [ ] Bells move left and right with the cursor's position.
- [ ] Volume slider: louder and quieter; at the top it is still quiet next to music.
- [ ] Mute (⌘M with the menu open): silence immediately. Unmute restores it.
- [ ] Choose Normal Cursor, or turn Sleigh Bells off, mid-sound: silence immediately.
- [ ] Play music in another app: it is not ducked, paused or rerouted.
- [ ] Typing produces no bells, even if the cursor is nudged.
- [ ] Reduce Motion on: no companion, no trail, no bells.

## Decorations and atmosphere (menu → Decorations)

Everything here is off by default. "Fly Santa Now" and "Show an Event Now" trigger things on demand
so you do not have to wait for them.

### Christmas lights

- [ ] Warm White and Multicolored: a string hangs just under the menu bar on every display (none on windows: a string on a window trailed behind it when dragged).
- [ ] Bulbs twinkle slowly and independently. Nothing blinks in unison or flashes.
- [ ] Each bulb has a soft glow that tints the snow piled next to it.
- [ ] The wire sags between pins and stirs slightly; more in a Snowstorm.
- [ ] Light Brightness (Dim, Normal, Bright) and Light Density (Sparse, Normal, Dense) change at once. Off removes them at once.

### Windows that move by themselves

- [ ] Swipe up with three fingers (Mission Control): the snow on every window comes off at once as loose powder and falls, as when a window is shaken. No snow is drawn on the small windows while Mission Control is up. Back out: the windows are bare and snow starts to settle on them again.
- [ ] Move a window with a tiling tool or a keyboard shortcut (no mouse button held): its snow moves with it during the animation, not after it has finished.

### Window frost

- [ ] Heavy: within about two minutes of Gentle Snowfall, frost with a pale core and a thin blue edge is clearly visible in the bottom corners of windows that are sitting still. Faster in a Snowstorm.
- [ ] Light: grows more slowly and stays smaller than Heavy.
- [ ] It stays within the corners, is fainter on the window you are using, and never covers the middle of a window.
- [ ] Shake a window hard: its frost is knocked back along with its snow.
- [ ] Gradual Melting on: frost thaws back to a thin rim.
- [ ] Frost in a corner covered by another window is not drawn on top of that window.
- [ ] Light mode: frost is visible on white windows.

### Santa flyovers

- [ ] Fly Santa Now: the flyover sleigh is clearly larger than the Medium cursor sleigh (which is unchanged), and crosses one display high up in a shallow arc, reindeer galloping, in about ten seconds.
- [ ] It leaves a thin trail of sparkles and flakes that drifts with the wind and fades.
- [ ] With Sleigh Bells on: a few faint, irregular bells, panned to where the sleigh is. With bells off: silent.
- [ ] You can keep typing and clicking while it passes; it never takes focus.
- [ ] With two displays, repeat a few times: it appears on either, correctly placed.
- [ ] Santa Flyovers → Often: one appears roughly every five minutes. Off: none.

### Atmospheric events

Use Show an Event Now repeatedly; it cycles through them in this order.

- [ ] Shooting star: a short golden streak high in the sky, gone in about a second.
- [ ] Wind gust: the snow visibly leans and speeds up for a few seconds, then settles.
- [ ] Snowflake formation: a small six-armed figure of flakes and sparkles that drifts apart.
- [ ] Snow intensity: the snowfall thickens or thins over the next minute.
- [ ] Wind-blown powder: a puff of powder lifts off a snowy window top or the ground and blows downwind.
- [ ] With Atmospheric Events on and left alone, something happens only every few minutes, never two at once.
- [ ] Reduce Motion on: no flyovers and no events.

### All together

- [ ] Snowstorm, Multicolored lights, Heavy frost, Santa Sleigh cursor, bells on: it reads as one scene, not competing effects. Nothing is so bright or busy that you would turn it off to work.

## Characters (Preferences → Decorations → Animated characters)

- [ ] A penguin with a red scarf appears on the snow along the bottom of each display.
- [ ] It waddles, stops for a few seconds, turns round now and then, and sometimes flops on its belly and slides.
- [ ] It stands on the snow surface, rising as the ground pile grows.
- [ ] A window covering the bottom of the screen hides it; it reappears when uncovered.
- [ ] Animation slider at Calm: it moves slowly; Reduce Motion on: it is gone.

## Preferences, themes and app lifecycle

- [ ] ❄︎ menu → Preferences… (⌘,) opens the window; every slider, checkbox and popup changes the scene at once.
- [ ] Quit and reopen: every choice is as you left it.
- [ ] Apply each theme from the menu or the Preferences popup: Quiet Winter (light snow, no decorations), Christmas Eve (warm lights, occasional Santa), Santa's Workshop (sleigh, festive trail, multicolored lights, frequent Santa, penguin), Winter Night (gentle drifting snow, golden trail), Winter Playground (thick snow that builds fast, hat, snow trail, penguin). No theme turns window frost on; it is only set by hand. Sound and performance choices stay as they were.
- [ ] After a theme, change any single setting: it sticks, and the rest of the theme stays.
- [ ] Restore Defaults: back to plain snow, no sound.
- [ ] Closing Preferences returns focus to the app you were in.
- [ ] General → Launch at login (app in /Applications): log out and in; the ❄︎ is back. Unticking removes it from System Settings → General → Login Items.
- [ ] Fresh install: no permission dialog at launch, and General has no Dock row.
- [ ] Finder shows the snowflake app icon on WinterIsComing.app.

## Sound

- [ ] Fresh settings: no sound at all, whatever you do.
- [ ] Wind ambience on: a soft rush fades in over a second or two, stronger in a Snowstorm, with no click when it starts or loops.
- [ ] Mute all sound, or switching both sound options off: silence at once.
- [ ] Pause Snow while the wind is playing: silence at once. Lock the screen: silence.

## Power and pausing

- [ ] On battery with Battery saver on (default): 30 fps, slightly thinner snow.
- [ ] Pause on battery power: unplug, and the snow disappears within about five seconds; plug in, and it returns.
- [ ] Pause in Low Power Mode: same, with Low Power Mode.
- [ ] Frame rate 30 fps on AC power: motion is still smooth.
- [ ] Particle budget at Light: visibly fewer flakes.
- [ ] Display sleep and wake, lock and unlock: snow resumes where it was, no stutter or burst.
- [ ] Connect or disconnect a display while running: overlays appear on and leave the right screens.

## Claude Code status

Run these first: they check what the automated tests cannot. Pet art must be installed (the build script fetches it).

### Connecting

- [ ] Preferences → Claude → Connect Claude Code: `~/.claude/settings.json` gets ten `winter-claude` hook entries (`grep -c winter-claude ~/.claude/settings.json` prints 10), a `settings.json.winter-backup` appears next to it, and other hooks are still there. The status line says "Connected".
- [ ] With an older install's seven hook entries in `settings.json`, launch the app: it rewrites its own entries to the ten and leaves other hooks alone.
- [ ] Disconnect Claude Code: the app's hook entries are gone from `settings.json`, other entries unchanged.
- [ ] Quit WinterIsComing while Claude Code runs: Claude Code shows its normal prompts and no errors block it.

### The pet

- [ ] Clawd stands in the bottom-right corner in a Santa cap; the cap sits on its head in every animation, including the tilted frames.
- [ ] The pet's feet meet the snow line as snow piles up and melts.
- [ ] Preferences → Claude → Pet size: the pet grows and shrinks at once, and the tray moves with it.
- [ ] Untick "Show the Claude pet": the pet goes; the tray stays, sitting on the bottom-right corner of the screen.
- [ ] Reduce Motion on: the pet shows a still frame and nothing animates.
- [ ] The pet and tray stay visible and answer clicks while snow is paused and on battery.
- [ ] Memory with a pet loaded stays within about 8 MB of what it was without one (`footprint -p WinterIsComing | grep -i "phys_footprint"`, one working session, a minute).

### The tray

Live check with the installed app (`Scripts/bundle.sh --install`), in a terminal Claude Code session in a scratch folder:

- [ ] Send a prompt that runs `sleep 20`: a working row appears above the pet reading "Running `sleep 20`"; Clawd types. The row's title is the chat or folder name only.
- [ ] Let it finish: the row turns to a done row with Claude's last words; Clawd shows the magnifier three times, then idles; the lights flash green as before.
- [ ] Click the pet: the tray folds. Working, done and failed rows hide, question and permission rows stay, and a badge on the pet counts all rows. Click the pet again: the tray unfolds and the badge goes.
- [ ] With the tray folded, ask for something that needs permission: its row appears at once; Allow from the row works.
- [ ] Start a long command and press Escape: the row goes away within a second.
- [ ] Hover a done or question row: a ✕ takes the place of the status mark, "Reply" appears at the right of the title line (the title gets shorter to make room), and a chevron at the far right when there is more text. The row does not change height and nothing below it moves. Move away: they go.
- [ ] Chevron: the row opens a box with everything Claude said, starting at the top; scroll it to the end. Chevron again closes it.
- [ ] ✕: the row hides until that session's state changes. A permission row has no ✕.
- [ ] Click a row's background: its session comes forward (Ghostty: the right tab, after macOS asks once for Automation permission; Claude app: the app).
- [ ] Five or more sessions at once: the tray shows four rows and a "+N more" pill; clicking the pill scrolls one row. The rows that need you are on top and reachable.
- [ ] Two sessions working at once, both printing tool steps for a minute: the rows hold their places; neither jumps above the other while only their working lines change.
- [ ] Untick "Show the tray of sessions above the pet": the tray goes, the badge goes, and the pet still follows the sessions (types while one works). Tick it again: the rows come back without a sound for old rows.
- [ ] Pause Snow from the menu: the pet and tray stay.

### The limits gauge

- [ ] Left of the pet, pixel bars show whenever the pet does, with blocks the size of the Santa cap's: one bar per limit that is running (5-hour, week, then the week for one model such as Fable when it differs from the week). Each bar's fill matches `/usage` in Claude Code to about 10%. With no limit running there is one empty bar. The gauge stays put while the pet animates, follows it when the pet size changes or snow lifts it, and goes when the pet is hidden.
- [ ] Click the gauge: a card with the numbers fades in to its left ("Week 36% resets in …"); click again: it fades out. Quit and relaunch with it open: it is open again. With a terminal in front, the click does not take the keyboard from it.
- [ ] Maximise a window under the corner. Click just outside the gauge's box, and on the open numbers card: each click reaches the window below.
- [ ] Hover the pet: it jumps as before and nothing else appears.
- [ ] ❄︎ menu: the greyed "Claude limits: …" line above Claude Sessions shows the same percents as the numbers card.

### Resting see-through

- [ ] Leave the corner alone for ten seconds: the pet, the gauge and the open numbers card turn see-through (about a third solid). The tray rows stay solid.
- [ ] Move the pointer onto the pet or the gauge: they turn solid at once and stay solid while the pointer is there, then for about 3 seconds after it leaves.
- [ ] Trigger a permission request: they turn solid and stay solid until it is answered, then rest again after about 3 seconds. A question from Claude does not hold them solid: it turns them solid for about 3 seconds.
- [ ] Let a session finish while they are resting: they turn solid for about 3 seconds.
- [ ] Press Control+Option+Command+Shift+W (or pick "Pet Wakes on Hover" in the ❄︎ menu): the pet turns solid for about 3 seconds and the menu item's check flips. With it off, move the pointer over the resting pet and gauge: they stay see-through and do not jump, and a click there reaches the window behind. Tray rows still take clicks.
- [ ] With it off, let a session finish or ask for a permission: the pet and gauge turn solid and take clicks until they rest again. Press the keys again: hovering turns them solid as before. The choice survives a relaunch.

### Keeping the Mac awake

- [ ] Hover a row: "Awake" shows at the right end of its title line. Click it: it stays, filled yellow, and a small cup shows beside the pet's head while that session works.
- [ ] While the cup shows, `pmset -g assertions | grep WinterIsComing` lists a `PreventUserIdleSystemSleep` line. Leave the Mac alone past its sleep time: the screen may turn off, the Mac does not sleep, and the session keeps going.
- [ ] When the session finishes, the cup goes and the `pmset` line goes within a few seconds. "Awake" stays on its row; send another prompt and the cup comes back.
- [ ] Interrupt a chosen session (Esc): the cup goes at once.
- [ ] A chosen session that waits on a permission request keeps the cup for 10 minutes, then lets go; answering brings it back.
- [ ] Click "Awake" again: it turns off and the cup goes. Quit the app while it holds: the `pmset` line is gone.
- [ ] Plugged in, with the cup showing: close the lid for a minute. The session keeps going (a command that prints the time every second shows no gap), and `log show --last 5m --predicate 'eventMessage CONTAINS "setClamShellSleepDisable"'` shows `(0->2)` when the hold began.
- [ ] Still closed, the session finishes: the Mac goes to sleep on its own.
- [ ] On battery, with the cup showing: closing the lid sleeps as usual. Unplug while the lid hold is on: within about 5 seconds a closed lid sleeps again.
- [ ] Force-quit the app while it holds the lid (`kill -9`), then start it again: `~/Library/Application Support/WinterIsComing/lid-hold` is gone and the kernel log shows `(2->0)`.

### Replying and the keyboard

- [ ] With a terminal in front, hover a done row, click Reply, type a sentence, press Enter, and keep typing: the reply is sent, and the keys after Enter land in the terminal without a click. Repeat, but press Escape instead of Enter: the reply box closes and the next keys land in the terminal.
- [ ] Click in the rounded box around the reply field (not on the text): the field gets the cursor; the session does not open.
- [ ] Reply on a row whose session is running tools, and type slowly for half a minute while its working line changes: the sentence stays whole and the cursor stays in the box.
- [ ] Scroll the tray down (five or more rows), Reply on a lower row and type; meanwhile trigger a permission request in another session: the tray does not jump while you type. When the reply box closes (Enter or Escape), the permission row comes into view at the top.
- [ ] Typing in a row's reply box never takes focus away from the app in front for good.

### Clicks pass through

- [ ] Hover the pet so it jumps, then click where its body was a moment ago (now empty): the tray still folds or unfolds. Every click inside the pet's small box counts, because the pet moves under the pointer.
- [ ] Maximise a window under the corner. Click just outside the pet's box and just beside the "+N more" pill: each click reaches the window below.

### Hosts and keys

- [ ] In Ghostty, start `claude` in a project and ask for a command that needs permission. A row appears above the pet with the command, Allow, Deny and Answer in Terminal.
- [ ] Allow on the row: the command runs. Answer in Terminal: the Ghostty prompt takes over and the row goes. Answer a request in Ghostty while the row is up: the row goes within a second.
- [ ] In the Claude desktop app's Code tab, trigger a permission request: a row appears without Answer in Terminal. Allow on the row: the app's own prompt goes away and the tool runs.
- [ ] Two requests open in one session: the row shows both, each with its own buttons, apart by a thin line. Answer one: the other stays with its buttons.
- [ ] Control-Shift-Y allows and Control-Shift-N denies the newest request, from any app. With no request open, the keys reach the front app as usual.
- [ ] While a permission request waits, the lights breathe amber slowly, and a number shows beside the ❄︎. While a question waits, they breathe blue. After an error, they turn red for a moment, then fade.
- [ ] ❄︎ menu → Claude Sessions lists each session with its state; clicking one opens it.
