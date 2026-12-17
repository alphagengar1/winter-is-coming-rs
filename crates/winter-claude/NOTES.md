# winter-claude

Claude Code session status for WinterIsComing. Pure Rust, no platform calls; `cargo test -p winter-claude` runs on Linux.

## How it works

Connect (Preferences → Claude) adds one `type: "http"` hook per event to `~/.claude/settings.json`:
`UserPromptSubmit`, `PermissionRequest`, `PostToolUse`, `Notification`, `Stop`, `StopFailure`, `SessionEnd` (`SessionStart` takes only command hooks, so a session shows up with its first prompt). Permission requests for `AskUserQuestion` and `ExitPlanMode` go straight back to Claude Code: a card cannot carry the answer they need.
Each posts to `http://127.0.0.1:47823/winter-claude/<Event>` with a random token header, and passes
`TERM_PROGRAM` and `CLAUDE_CODE_ENTRYPOINT` as headers so the app knows where the session runs.

## Public API

- `settings_file::{connect, disconnect, connected_port, connected_token, write_with_backup, default_path}`: merge the app's hooks into the file and take them out. Other keys and hooks keep their order. Invalid JSON or a non-object is refused, never overwritten.
- `Server::start(port, token, notify)`: one accept thread plus one short thread per connection, no async runtime. `notify` gets `ServerMsg::{Event, Permission, PermissionGone}` on a server thread. `answer(id, Decision)` answers an open permission request; `set_cards_enabled(false)` hands requests straight back to Claude Code. A request waits at most 540 s (the hook timeout is 600 s). The server refuses requests without the token (401) and any request with an `Origin` header (403).
- `Sessions`: one entry per `session_id`, moved by `apply(event, host, now)`; `add_pending` / `remove_pending` track open permission requests; `summary()` feeds the look; `prune(now)` drops sessions quiet for 2 hours.
- `present`: card and menu text, and the Ghostty AppleScript.
- `permission_body(Decision, suggestion)`: the JSON answer. `Release` is an empty body, which Claude Code reads as "ask the user yourself".

## Untested here (needs the Mac)

See `docs/manual-tests.md` → Claude Code status. The open questions are whether the env-var headers arrive in both hosts, whether a terminal session waits for the hook before it shows its prompt, and whether Ghostty's `working directory` matches the hook's `cwd`.
