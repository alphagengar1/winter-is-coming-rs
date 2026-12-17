# Claude Session Status Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** WinterIsComing shows Claude Code session status, answers permission requests from cards, and jumps to the session.

**Architecture:** A new pure-Rust crate `winter-claude` holds the hook payload types, the session state machine, the `~/.claude/settings.json` merge, and a blocking HTTP/1.1 server on `127.0.0.1`. `winter-app` owns the AppKit side: card panels, the menu section, a Preferences tab, the jump to Ghostty or the Claude app, and the system sounds. `winter-festive` draws the status glow on the light strand through a new `StatusGlow` field on `DisplayView`.

**Tech Stack:** Rust 2021, `serde`/`serde_json`, std `TcpListener` and threads, `objc2` 0.6 / `objc2-app-kit` 0.3, `dispatch2` 0.3 for main-queue hops.

**Spec:** `docs/superpowers/specs/2026-12-16-claude-status-design.md`

## Global Constraints

- macOS 14+, `objc2` crates only; no async runtime, no web views.
- Whole app under 30 MB RSS; no polling timers while nothing happens (server thread wakes the main queue).
- Server binds `127.0.0.1` only, default port `47823`, needs header `x-winter-token`; refuses any request with an `Origin` header.
- Hook URL prefix: `http://127.0.0.1:<port>/winter-claude/`; only entries with that prefix are touched in settings.json.
- PermissionRequest hook `timeout`: 600 s; server gives up at 540 s with an empty `200`.
- Status keeps working while snow is paused or auto-paused.
- No Clawd on Desk code or art.

## Review Focus

1. Malformed or partial `~/.claude/settings.json` (missing, empty, comments, not an object): Connect must refuse and report, never overwrite. Test in Task 2.
2. A second Connect (port or token changed) must replace the app's entries, not duplicate them. Test in Task 2.
3. Two permission requests from one session at once: two cards, each answered on its own connection. Test in Task 3 (server) and Task 1 (sessions keep both ids).
4. The app closed while Claude Code runs: hooks get connection refused; nothing in the app to test, covered by Claude Code's non-blocking error. Server must also never hang on a client that sends no body: read timeout 5 s. Test in Task 3.
5. Very long commands or messages on a card: truncate to 300 chars for the card text. Test in Task 1 (`summary`).

---

### Task 1: `winter-claude` crate: payloads and session state

**Files:**
- Create: `crates/winter-claude/Cargo.toml`, `src/lib.rs`, `src/hooks.rs`, `src/sessions.rs`, `NOTES.md`
- Modify: root `Cargo.toml` (member + workspace dependency)

**Interfaces — Produces:**
- `pub enum Host { Ghostty, ClaudeApp, Terminal(String), Unknown }`, `Host::from_headers(term: Option<&str>, entry: Option<&str>) -> Host` (`TERM_PROGRAM` `ghostty` → Ghostty; entry containing `desktop` → ClaudeApp; other non-empty term → Terminal).
- `pub struct HookInput` (serde, all optional except `hook_event_name`, `session_id`): `cwd`, `tool_name`, `tool_input: Value`, `permission_suggestions: Vec<Value>`, `notification_type`, `message`, `last_assistant_message`, `source`.
- `pub fn tool_summary(tool: &str, input: &Value) -> String` — Bash → `command`, Edit/Write/Read/NotebookEdit → `file_path`, WebFetch → `url`, else tool name; max 300 chars with `…`.
- `pub enum SessionState { Working, NeedsPermission, WaitingInput, Done, Error }`
- `pub struct Session { id, cwd, host, state, last_message: String, updated: f64, pending: Vec<u64> }`, `Session::folder_name()`.
- `pub struct Sessions` with `apply(&mut self, ev: &HookInput, host: Host, now: f64) -> Option<Change>`, `add_pending(session, id, now)`, `remove_pending(id)`, `prune(now)` (2 h idle), `list() -> &[Session]`, `summary() -> Summary { needs_permission, waiting_input, working, done_since: Option<f64> }`.
- `pub enum Change { Done(String), Error(String), Ended(String), Waiting(String) }` (session id) for the look and for closing cards.

- [ ] Tests (in `src/sessions.rs`): `start_then_stop_is_done`, `permission_then_post_tool_use_is_working_but_pending_kept`, `idle_prompt_notification_is_waiting`, `session_end_removes`, `prune_after_two_hours`, `summary_counts`, `host_from_headers`, `tool_summary_bash_and_truncation`.
- [ ] Run `cargo test -p winter-claude` → fail, implement, pass. Commit.

### Task 2: settings.json connect and disconnect

**Files:** Create `crates/winter-claude/src/settings_file.rs`.

**Interfaces — Produces:**
- `pub const EVENTS: [&str; 8]`
- `pub fn connect(existing: Option<&str>, port: u16, token: &str) -> Result<String, ConnectError>` — `None`/empty → new object; not a JSON object → `ConnectError::NotAnObject`; parse error → `ConnectError::Parse`. Removes old app entries (any port) first, then appends one matcher group per event: `{"hooks":[{"type":"http","url":…,"timeout":T,"headers":{"x-winter-token":token,"x-winter-term":"$TERM_PROGRAM","x-winter-entry":"$CLAUDE_CODE_ENTRYPOINT"},"allowedEnvVars":["TERM_PROGRAM","CLAUDE_CODE_ENTRYPOINT"]}]}`. T = 600 for PermissionRequest, 5 otherwise.
- `pub fn disconnect(existing: &str) -> Result<String, ConnectError>` — drops app hooks, then empty groups, then empty event arrays, then an empty `hooks` object.
- `pub fn connected_port(existing: &str) -> Option<u16>`
- `pub fn write_with_backup(path: &Path, new: &str) -> io::Result<()>` — copies the old file to `settings.json.winter-backup` once per write, writes via temp + rename.

- [ ] Tests: `connect_into_empty`, `connect_keeps_other_hooks_and_keys`, `reconnect_replaces_not_duplicates`, `disconnect_restores_original_shape`, `refuses_non_object`, `connected_port_reads_back`. Fail → implement → pass. Commit.

### Task 3: the local server

**Files:** Create `crates/winter-claude/src/server.rs`, `src/permission.rs`.

**Interfaces — Produces:**
- `pub enum Decision { Allow, AllowAlways, Deny, Release }`; `pub fn permission_body(d: Decision, suggestion: Option<&Value>) -> Vec<u8>` (Release → empty).
- `pub struct PendingRequest { id: u64, session_id, cwd, host: Host, tool: String, summary: String, suggestion: Option<Value> }`
- `pub enum ServerMsg { Event(HookInput, Host), Permission(PendingRequest), PermissionGone(u64) }`
- `pub struct Server` — `Server::start(port: u16, token: String, notify: Arc<dyn Fn(ServerMsg) + Send + Sync>) -> io::Result<Server>`; `answer(&self, id: u64, d: Decision)`; `set_cards_enabled(bool)`; `stop()` (drop closes the listener by connecting to itself).
- One accept thread. Each connection: 5 s read timeout, `Content-Length` body ≤ 1 MB, path `/winter-claude/<Event>`, token check (401), `Origin` → 403. Non-permission: `200` empty, `notify(Event)`. Permission with cards on: register a `mpsc::Sender<Decision>` under a new id, `notify(Permission)`, then loop `recv_timeout(500 ms)` and check peer close with a non-blocking `peek` (Ok(0) or error ≠ WouldBlock → gone); stop at 540 s; send body; `notify(PermissionGone(id))` in every end case.

- [ ] Tests (Linux, real sockets on port 0 via `Server::start_on(addr)`): `rejects_without_token`, `rejects_origin`, `event_is_forwarded`, `permission_allow_round_trip`, `two_permissions_one_session_answered_separately`, `client_close_sends_gone`, `cards_off_answers_empty_at_once`, `silent_client_times_out`. Fail → implement → pass. Commit.

### Task 4: status glow on the lights (`winter-festive`)

**Files:** Modify `crates/winter-festive/src/draw.rs`, `src/lib.rs`; `crates/winter-app/src/mac/app.rs` (pass the field).

**Interfaces — Produces:** `pub enum StatusGlow { None, Waiting, Done { since: f64 } }` exported from `winter-festive`; `DisplayView.status: StatusGlow`. `draw_lights`: Waiting → bulbs amber `[1.0, 0.62, 0.1]`, slow pulse; Done → white blink 3 Hz for 4 s after `since`; when `lights == Off` and status ≠ None, draw a strand 320 px wide centred under the menu bar.

- [ ] Test in `crates/winter-festive/tests/festive.rs`: `status_glow_draws_when_lights_off` (sprite count > 0 for Waiting, 0 for None with lights Off). Fail → implement → pass. Commit.

### Task 5: app integration (macOS)

**Files:** Create `crates/winter-app/src/mac/claude.rs` (controller), `crates/winter-app/src/mac/cards.rs` (panels), `crates/winter-app/src/mac/jump.rs`. Modify `app.rs`, `prefs.rs`, `delegate.rs`, `mod.rs`, `Cargo.toml` (`winter-claude`, `dispatch2`). Modify `winter-core/src/settings.rs`: `claude_cards: bool` (true), `claude_sounds: bool` (true), `claude_hotkeys: bool` (true), `claude_port: i64` (47823, clamp 1024..65535), `claude_token: String` (generated on first connect).

- `ClaudeController { server: Option<Server>, sessions: Sessions, cards: Cards }` in `App`. Server starts at launch when settings.json has the app's entries. Server `notify` → `dispatch2::DispatchQueue::main().exec_async` → `with_app(|a| a.claude_msg(msg))`.
- Cards: borderless non-activating `NSPanel` (`NSWindowStyleMaskNonactivatingPanel`, level status bar, all Spaces), top-right of the screen with the mouse, 360 px wide, stack of 4; buttons send `claudeCard:` to the delegate with tag `id * 8 + action`.
- Done card auto-closes after 10 s (one `NSTimer`, non-repeating).
- Hotkeys: `NSEvent addGlobalMonitorForEventsMatchingMask` is not enough without Accessibility; use Carbon `RegisterEventHotKey` (Control-Shift-Y / N) through a small `extern "C"` block, registered only while a permission card is visible.
- Jump: Ghostty → `NSAppleScript` source `tell application "Ghostty" … focus (first terminal whose working directory is "<cwd>") … activate`; failure or other host → `NSRunningApplication` activate by bundle id `com.mitchellh.ghostty` / `com.anthropic.claudefordesktop`.
- Sounds: `NSSound soundNamed:` "Glass" for a request, "Tink" for done; skipped when muted or `claude_sounds` off.
- Menu: "Claude Sessions" section above Preferences (one item per session: `folder — state`), and a dot on the status item title (`❄︎•`) while anything waits.
- Preferences: "Claude" tab with Connect/Disconnect button, status line, and the three toggles.

- [ ] `cargo check --target aarch64-apple-darwin -p winter-app` and `cargo clippy --target aarch64-apple-darwin -p winter-app` clean. Commit.

### Task 6: docs and PR

- [ ] `crates/winter-claude/NOTES.md`, a README section, and `docs/manual-tests.md` steps for the five Mac risks.
- [ ] `cargo test --workspace` on Linux; push; draft PR.
