# winter-claude

Claude Code session status for WinterIsComing. Pure Rust, no platform calls; `cargo test -p winter-claude` runs on Linux.

## How it works

Connect (Preferences → Claude) adds one `type: "http"` hook per event to `~/.claude/settings.json`. There are ten events:

- `UserPromptSubmit`, `PermissionRequest`, `PostToolUse`, `Notification`, `Stop`, `StopFailure`, `SessionEnd`: a session shows up with its first prompt (`SessionStart` takes only command hooks).
- `PreToolUse`: a tool is about to run, so the row can say what is running while it runs. It never blocks or answers.
- `PostToolUseFailure`: a failed tool ends its "running" line, as `PostToolUse` does.
- `Interrupt`: the user pressed Escape. Claude Code sends no `Stop` then, so this is the only sign the session stopped.

At launch, if the app's entries are in the file but are not current, the app rewrites them with the same port and token, with the usual backup. Nobody has to press Connect again. `settings_file::is_current(text, port, token)` is true only when every event in `EVENTS` has exactly one app hook, each with this port, this token and the URL for its own event, and the file holds no app hook anywhere else (no stale port or token, no duplicate, no event outside the ten). Hooks that belong to someone else, even on the same event, do not matter. A failed rewrite is shown as a problem; the old entries stay.

Permission requests for `AskUserQuestion` and `ExitPlanMode` go straight back to Claude Code: a row cannot carry the answer they need. They show as a Question row instead.
Each hook posts to `http://127.0.0.1:47823/winter-claude/<Event>` with a random token header, and passes
`TERM_PROGRAM` and `CLAUDE_CODE_ENTRYPOINT` as headers so the app knows where the session runs.

## Quiet

A session is quiet when it was working and then went silent. `Interrupt` makes it quiet at once and clears its running tools and open requests. As a fallback, `Sessions::settle(now)` makes a working session quiet after 10 minutes with no event and no tool running (`QUIET_AFTER`), or after 30 minutes with a tool running (`TOOL_QUIET_AFTER`). A quiet session has no row and does not move the pet. A prompt, a tool event or a permission request brings it back to working; a `Stop` still finishes it; an `idle_prompt` notification is ignored.

## Keeping the Mac awake (`awake.rs`)

The user can choose sessions to keep the Mac awake for. `awake::hold(sessions, chosen, now)` says
whether the app should hold off idle sleep right now: true while a chosen session is Working, or
Quiet because it went silent (`Session::silent`: a long step with no hook events looks like that),
or has waited on the user for less than `WAIT_HOLD` (10 minutes). Done, Error and Quiet after an
interrupt let go. A session that died silently holds until it is pruned as stale (2 hours), which
also means a single step that stays silent for more than 2 hours loses the hold.

`awake::lid_hold(hold, on_battery)` says whether to keep the Mac awake with the lid closed too:
only while it is held awake anyway and it runs on the power adapter.

## Public API

- `settings_file::{connect, disconnect, connected_port, connected_token, is_current, write_with_backup, default_path}`: merge the app's hooks into the file and take them out. Other keys and hooks keep their order. Invalid JSON or a non-object is refused, never overwritten.
- `Server::start(port, token, notify)`: one accept thread plus one short thread per connection, no async runtime. `notify` gets `ServerMsg::{Event, Permission, PermissionGone}` on a server thread. `answer(id, Decision)` answers an open permission request; `set_cards_enabled(false)` hands requests straight back to Claude Code. A request waits at most 540 s (the hook timeout is 600 s). The server refuses requests without the token (401) and any request with an `Origin` header (403).
- `Sessions`: one entry per `session_id`, moved by `apply(event, host, now)`; `add_pending` / `remove_pending` track open permission requests; `settle(now)` turns silent working sessions quiet; `summary()` feeds the menu and the lights; `prune(now)` drops sessions with no event for 2 hours, unless a request is still open. A `Session` keeps `tools`, the running-tools list (oldest first): `PreToolUse` pushes a line, `PostToolUse` and `PostToolUseFailure` remove the tool with the same `tool_use_id` (the oldest one when the id is empty or unknown), and `UserPromptSubmit`, `Stop`, `StopFailure`, `Interrupt` and going quiet clear it. `doing()` returns the newest running tool's line, or "Thinking" when none runs. `seq` starts at 1 and goes up by one each time `state()` changes, by an event, `add_pending`, `remove_pending` or `settle`; an event that leaves the state as it was does not move it. `SessionEnd` removes the session.
- `present`: the text of rows and the menu, and the Ghostty AppleScript.
- `pet`: the pet's sprite sheet and its clock. A sheet is 8 frames across, 192 x 208 pixels each, with 9 or 11 rows (`sheet_rows`; any other size is refused). The RunRight and RunLeft rows exist in the format but no animation uses them. `Anim` (Idle, Working, Waiting, Review, Failed, Greeting, Hover) picks a row (Working is Running, Greeting is Waving, Hover is Jumping). `Player::frame(now_ms)` is a pure function of the animation, its start time and the time, and says when the frame next changes. Idle frames last 6 times longer. Review, Failed and Greeting play three times, then rest in idle (`Player::anim` still reports the animation). `set` with the animation already playing does not restart it. With Reduce Motion it shows frame 0 of the row and never wakes. The module also reads a pet's `pet.json` (`parse_manifest`, `sheet_file`, which refuses a sheet path that is absolute or climbs out with `..`) and finds the head of the body in a frame (`head_top`).
- `tray`: which rows the corner shows. One row per session that needs attention or is working, with kinds in order of urgency: Permission, Question, Failed, Done, Working; newest first inside a kind. A Done session whose last message is a question shows as a Question row. A quiet session has no row. A Working row's body is `doing()`. Folded shows only Permission and Question rows; Failed, Done and Working rows are hidden. `dismiss(session, sessions)` hides a Question, Failed, Done or Working row until that session's `seq` changes, which is when its state changes; it does nothing for a Permission row, and a new Permission row always shows. `count` is the badge number (rows unfolded, minus dismissed), `top` is the most urgent kind (badge colour, pet animation, lights; also ignores the fold), `has(kind, ..)` says whether a row of that kind exists (ignores the fold, honours dismissals), and `anim(top)` maps a kind to the pet's animation (Permission and Question: Waiting; Failed: Failed; Done: Review; Working: Working; none: Idle). `forget(sessions)` drops dismissals of sessions that are gone; the app must call it after anything that removes a session (`SessionEnd`, `prune`), or the dismissals pile up. The tray keeps no other state. Only the first four rows are fully visible; the app scrolls the rest.
- `permission_body(Decision, suggestion)`: the JSON answer. `Release` is an empty body, which Claude Code reads as "ask the user yourself".

## Untested here (needs the Mac)

See `docs/manual-tests.md` → Claude Code status. The open questions are whether the env-var headers arrive in both hosts, whether a terminal session waits for the hook before it shows its prompt, and whether Ghostty's `working directory` matches the hook's `cwd`.

## Limits (`limits.rs`)

The Claude plan's limits (the 5-hour window and the weekly window: percent used and reset time) are
read from two files, never over the network, and the newer reading wins:

- `~/Library/Application Support/WinterIsComing/limits.json`, written by the user's own Claude Code
  status line script. Claude Code hands that script a `rate_limits` object after every reply in a
  terminal session (documented on the status line page). These lines in the script, after it has
  read stdin into `$input`, write the file:

  ```bash
  lim=$(printf '%s' "$input" | jq -c 'select(.rate_limits != null) | {at: (now | floor), rate_limits}' 2>/dev/null)
  if [ -n "$lim" ]; then
    wd="$HOME/Library/Application Support/WinterIsComing"
    printf '%s' "$lim" > "$wd/limits.json.$$" 2>/dev/null && mv -f "$wd/limits.json.$$" "$wd/limits.json" 2>/dev/null
  fi
  ```

- `~/.claude.json`, key `cachedUsageUtilization`: Claude Code's saved answer to `/usage`. Not
  documented, and only as fresh as the last time `/usage` was opened.

Known gaps (checked 2026-12-20): chats in the Claude desktop app do not run the status line, so
they do not refresh the numbers; only terminal sessions do. The weekly limit for one model (shown by
`/usage`) is not in the status line's data, so it is not shown. A window that is not running is
left out (some plans report no 5-hour window at all).
