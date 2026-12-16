# Manual checks

Things the automated tests cannot see. Run after `zsh build.sh` (or open the bundled app).
Start with Snowstorm for a few minutes so the piles are worth moving.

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

## Dock (needs Accessibility permission)

- [ ] Bottom Dock: snow builds along the top of the icon area.
- [ ] Move the Dock to the left, then the right (System Settings → Desktop & Dock): a small cap of snow builds on top of it.
- [ ] Turn on auto-hide: the snow disappears with the Dock and is back, unchanged, when the Dock reappears.
- [ ] Open and quit an app so the Dock grows and shrinks: the snow stays; only the trimmed ends fall.
- [ ] Change the Dock size slider: same.
- [ ] Turn on magnification and sweep the cursor along the Dock: the snow is not thrown off.

## Multiple displays

- [ ] Snow falls on every display, with a snowbank along the bottom of each.
- [ ] Arrange a second display to the left of, above, and diagonally from the main one: piles sit exactly on window tops on both.
- [ ] Displays with different scaling (Retina beside non-Retina): snow is sharp on both and positions are right.
- [ ] Drag a snowy window from one display to the other: its pile goes with it.
- [ ] Leave a window straddling two displays: its pile shows on both halves.
- [ ] Unplug the second display: the main one carries on. Plug it back in: snow starts there again.
- [ ] Change a display's resolution: snow continues without a restart.
- [ ] Dock on the second display: snow builds on it there.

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
- [ ] Apply each theme from the menu or the Preferences popup: Quiet Winter (light snow, no decorations), Christmas Eve (warm lights, frost, occasional Santa), Santa's Workshop (sleigh, festive trail, multicolored lights, frequent Santa, penguin), Winter Night (gentle drifting snow, heavy frost, golden trail), Winter Playground (thick snow that builds fast, hat, snow trail, penguin). Sound and performance choices stay as they were.
- [ ] After a theme, change any single setting: it sticks, and the rest of the theme stays.
- [ ] Restore Defaults: back to plain snow, no sound.
- [ ] Closing Preferences returns focus to the app you were in.
- [ ] General → Launch at login (app in /Applications): log out and in; the ❄︎ is back. Unticking removes it from System Settings → General → Login Items.
- [ ] Fresh install without Accessibility: no permission dialog at launch; General shows "needs Accessibility access" and Allow Dock Snow… opens the system prompt.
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

Run these first: they check what the Linux tests cannot.

- [ ] Preferences → Claude → Connect Claude Code: `~/.claude/settings.json` gets seven `winter-claude` hook entries, a `settings.json.winter-backup` appears next to it, and other hooks are still there. The status line says "Connected".
- [ ] In Ghostty, start `claude` in a project and ask for a command that needs permission. A card appears at the top right with the command, Allow, Deny, Answer in Terminal and Open. Its title ends with "Ghostty" (if it says "Claude Code", the `TERM_PROGRAM` header did not arrive: tell the thread).
- [ ] Does Ghostty show its own prompt while the card is up? Note yes or no. Allow on the card: the command runs. Answer in Terminal: the Ghostty prompt takes over and the card closes.
- [ ] Answer a request in Ghostty while the card is up: the card closes within a second.
- [ ] In the Claude desktop app's Code tab, trigger a permission request. The card title ends with "Claude app". Allow on the card: the app's own prompt goes away and the tool runs.
- [ ] Control-Shift-Y allows and Control-Shift-N denies the newest card, from any app. With no card on screen, the keys reach the front app as usual.
- [ ] When a session finishes: a "Done" card with Claude's first line, a short sound, and a green and gold wave of light runs along the lights under the menu bar for six seconds, then fades (also with Christmas Lights off). The card stays until Dismiss or Open, or until you type in that session again.
- [ ] While a permission request waits, the lights pulse amber with a bigger glow, and a number shows beside the ❄︎. While a question waits, they pulse blue. After an error, they throb red for six seconds.
- [ ] While a session works and Christmas Lights are on, a soft icy sheen runs along the lights. With the lights off, nothing shows.
- [ ] The cards look wintry: a dark night-sky card with a small strand of glowing bulbs along the top in the event colour (amber, blue, green and gold, or red), the snowman with a bubble on the left, snow specks and a snow drift along the bottom, and rounded frosted buttons. Allow is filled amber; on a done card, Open is filled green. Text is easy to read.
- [ ] Open on a Ghostty card: the right Ghostty tab comes forward (macOS asks once for Automation permission). With two tabs in different folders, the right one wins.
- [ ] Open on a Claude-app card: the Claude app comes forward.
- [ ] ❄︎ menu → Claude Sessions lists each session with its state; clicking one opens it.
- [ ] Pause Snow, then trigger a request: the card still appears.
- [ ] Quit WinterIsComing while Claude Code runs: Claude Code shows its normal prompts and no errors block it.
- [ ] Disconnect Claude Code: the app's hook entries are gone from `settings.json`, other entries unchanged.
- [ ] With Claude Code connected, a small snowman stands on the snow in the bottom-right corner of the main display. It breathes while idle, moves its arms with a "…" bubble while Claude works, waves with an amber "!" while a request or question waits, hops with a green tick when a session is done, and droops with a red "!" after an error. Preferences → Claude → the snowman toggle hides it.
