# Corner Pet Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The still Clawd in the bottom-right corner becomes an animated Clawd in the Codex pet format, with a tray of session rows above it that replaces the top-right cards.

**Architecture:** The pure parts (sheet format, animation clock, tray rows, the new session signals) go into `winter-claude`, tested with `cargo test`. `winter-app` gets a `Corner` that owns two tight borderless panels on the main display, one for the pet and one for the tray, and the `Claude` controller feeds it instead of making cards. The pet leaves the Metal snow drawing, so it stays while snow is paused; the old Clawd SVG path and `resvg` are removed last.

**Tech Stack:** Rust 2021, `serde`/`serde_json`, `objc2` 0.6 / `objc2-app-kit` 0.3 / `objc2-quartz-core` 0.3 / `objc2-core-graphics` 0.3, AppKit `NSPanel` + `CALayer`, `NSImage` for decoding.

**Spec:** `docs/superpowers/specs/2026-12-19-corner-pet-design.md`

## Global Constraints

- macOS 14+, `objc2` crates only; no async runtime, no web views, no new image-decoding crate (macOS decodes the WebP).
- Memory: at most about 8 MB more than today with one pet loaded. Never keep the full decoded sheet; keep only the frames used, at no more than their native 192 x 208 px.
- No timers while the pet is still: Reduce Motion shows frame 0 of the row and schedules nothing.
- No third-party art or code in the repository. Pet art lives in git-ignored `assets/pets/` and in the built app. No code from claudepet or Clawd on Desk.
- A row that needs an answer is never hidden: not by folding, not by other rows, not by scrolling.
- Unchanged: the server and its token, Connect/Disconnect, the light strand, the sounds ("Glass" on a request, "Tink" on done/waiting), the hotkeys, the menu section, the count beside the menu-bar icon, reply delivery (Claude app, Ghostty, tmux), the jump.
- Stored setting names are kept: `claude_snowman` (show the pet) and `claude_cards` (show the tray).
- Commits: only if the user has said commits are fine for this run; never push; no Claude attribution lines. Otherwise skip each Commit step and leave the changes in the working tree.
- Checks after every task: `cargo test --workspace` and `cargo clippy --all-targets` clean.

## Review Focus

1. A pet folder with a missing, corrupt or wrong-size sheet: no pet, no crash, the tray still works anchored to the corner. Tests in Task 1 (`sheet_rows`) and Task 4 (`load` returns `None`).
2. A tool that never reports its end (Escape during a long command, or Claude Code killed): the session must not stay "working" for ever. Tests in Task 2 (`interrupt_clears_running_tools_and_goes_quiet`, `tool_mid_run_goes_quiet_after_thirty_minutes`).
3. A permission request that arrives while the tray is folded, or while its session's row was dismissed: the row shows at once. Tests in Task 3.
4. Two permission requests open in one session, one answered: the other stays in the row with its own buttons, and the row stays a "needs you" row. Test in Task 3.
5. `~/.claude/settings.json` holding the app's old seven hooks: the app adds the new ones at launch without touching other hooks, and refuses (does nothing) when the file is not a JSON object. Tests in Task 2 (`is_current_*`).

---

## File map

| File | Responsibility |
|---|---|
| `crates/winter-claude/src/pet.rs` (new) | Sheet layout, row timings, the animation clock, pet folder manifest, head-top finder |
| `crates/winter-claude/src/tray.rs` (new) | Which rows show, in what order; fold and dismiss; badge; pet animation from rows |
| `crates/winter-claude/src/sessions.rs`, `hooks.rs`, `present.rs`, `settings_file.rs` | New signals: running tools, quiet, `seq`; "doing" wording; the three new hooks |
| `crates/winter-app/src/mac/petart.rs` (new) | Find pet folders, decode and cut the sheet into frame images, cap anchors |
| `crates/winter-app/src/mac/corner.rs` (new) | The two panels: pet (frames, cap, badge, hover, click) and tray (rows, scroll, pill); placement |
| `crates/winter-app/src/mac/rowlook.rs` (new) | One row's view, built from a `tray::Row` (takes over from `cardlook.rs`) |
| `crates/winter-app/src/mac/claude.rs` | Controller: feeds `Corner` instead of making cards |
| `Scripts/bundle.sh`, `.gitignore` | Fetch the Clawd pet into `assets/pets/clawd`, copy into the app |

---

### Task 1: Pet sheet format and animation clock

**Files:**
- Create: `crates/winter-claude/src/pet.rs`
- Modify: `crates/winter-claude/src/lib.rs` (`pub mod pet;`)

**Interfaces — Produces:**

```rust
pub const COLS: u32 = 8;
pub const CELL_W: u32 = 192;
pub const CELL_H: u32 = 208;
/// Rows in a sheet of this pixel size: (1536, 1872) -> 9, (1536, 2288) -> 11, anything else None
pub fn sheet_rows(w: u32, h: u32) -> Option<u32>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Row { Idle = 0, RunRight = 1, RunLeft = 2, Waving = 3, Jumping = 4, Failed = 5, Waiting = 6, Running = 7, Review = 8 }
impl Row {
    pub const ALL: [Row; 9];
    /// Frame times in ms; the length is the number of frames used
    pub fn durations_ms(self) -> &'static [u32];
}
pub const IDLE_SLOWDOWN: u32 = 6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Anim { Idle, Working, Waiting, Review, Failed, Greeting, Hover }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Frame { pub row: Row, pub col: u32, /// when the picture next changes; None = never
                   pub wake_ms: Option<u64> }

pub struct Player { /* anim, start_ms, reduce_motion */ }
impl Player {
    pub fn new(reduce_motion: bool) -> Self;          // starts in Anim::Idle at 0
    pub fn set(&mut self, a: Anim, now_ms: u64);      // same anim again: no restart
    pub fn anim(&self) -> Anim;
    pub fn set_reduce_motion(&mut self, on: bool);
    pub fn frame(&self, now_ms: u64) -> Frame;        // pure
}

pub struct Manifest { pub id: String, pub display_name: String, pub sheet: String }
/// Missing keys, or text that is not JSON: id and display_name = `folder`, sheet = "spritesheet.webp"
pub fn parse_manifest(json: &str, folder: &str) -> Manifest;
/// `dir/sheet`, or None when `sheet` is absolute or has a `..` part
pub fn sheet_file(dir: &std::path::Path, m: &Manifest) -> Option<std::path::PathBuf>;

/// The top of Clawd's head in one frame: (x centre in px, y in px from the top), from
/// premultiplied RGBA8 with row 0 at the top. None when the frame has no body colour.
pub fn head_top(rgba: &[u8], w: u32, h: u32) -> Option<(f32, u32)>;
```

Values the spec pins:
- `durations_ms`: Idle `[280,110,110,140,140,320]`; RunRight and RunLeft `[120;7] + [220]`; Waving `[140,140,140,280]`; Jumping `[140,140,140,140,280]`; Failed `[140;7] + [240]`; Waiting `[150;5] + [260]`; Running `[120;5] + [220]`; Review `[150;5] + [280]`.
- `Anim` to row and policy: Idle → `Row::Idle`, every time multiplied by `IDLE_SLOWDOWN`, loops. Working → `Row::Running`, loops. Waiting → `Row::Waiting`, loops. Hover → `Row::Jumping`, loops. Review → `Row::Review`, Failed → `Row::Failed`, Greeting → `Row::Waving`: the row plays 3 times, then the slow idle loop starting at that moment.
- Reduce motion: column 0 of the anim's row, `wake_ms: None`.
- `head_top` body colour (the test `draw.rs`'s Clawd uses today): alpha ≥ 200 and, un-premultiplied, `r > 170 && (90..170).contains(g) && (60..140).contains(b) && r - g > 50`. The row is the highest one with at least 8 such pixels; x is the mean x of the body-colour pixels in that row and the 3 below it.

- [ ] **Step 1: Write the failing tests** (in `pet.rs`, `#[cfg(test)] mod tests`)

```rust
#[test] fn sheet_sizes() {
    assert_eq!(sheet_rows(1536, 1872), Some(9));
    assert_eq!(sheet_rows(1536, 2288), Some(11));
    assert_eq!(sheet_rows(1536, 1871), None);
    assert_eq!(sheet_rows(768, 936), None);
    assert_eq!(sheet_rows(0, 0), None);
}
#[test] fn row_tables_match_codex() {
    assert_eq!(Row::Idle.durations_ms(), &[280, 110, 110, 140, 140, 320]);
    assert_eq!(Row::Running.durations_ms(), &[120, 120, 120, 120, 120, 220]);
    assert_eq!(Row::Waiting.durations_ms(), &[150, 150, 150, 150, 150, 260]);
    assert_eq!(Row::Failed.durations_ms().len(), 8);
    assert_eq!(Row::Waving.durations_ms(), &[140, 140, 140, 280]);
}
#[test] fn idle_is_six_times_slower_and_loops() {
    let p = Player::new(false);
    assert_eq!(p.frame(0), Frame { row: Row::Idle, col: 0, wake_ms: Some(1680) });
    assert_eq!(p.frame(1680).col, 1);
    assert_eq!(p.frame(6599).col, 5);
    assert_eq!(p.frame(6600), Frame { row: Row::Idle, col: 0, wake_ms: Some(6600 + 1680) });
}
#[test] fn working_loops_its_row() {
    let mut p = Player::new(false);
    p.set(Anim::Working, 1000);
    assert_eq!(p.frame(1000), Frame { row: Row::Running, col: 0, wake_ms: Some(1120) });
    assert_eq!(p.frame(1000 + 820).col, 0); // one lap is 5 * 120 + 220
    assert_eq!(p.frame(1000 + 820 * 7 + 130).col, 1);
}
#[test] fn review_plays_three_times_then_idles() {
    let mut p = Player::new(false);
    p.set(Anim::Review, 0);
    let lap = 5 * 150 + 280;
    assert_eq!(p.frame(3 * lap - 1).row, Row::Review);
    assert_eq!(p.frame(3 * lap), Frame { row: Row::Idle, col: 0, wake_ms: Some(3 * lap + 1680) });
    assert_eq!(p.anim(), Anim::Review); // the state holds; only the picture idles
}
#[test] fn same_anim_does_not_restart() {
    let mut p = Player::new(false);
    p.set(Anim::Waiting, 0);
    p.set(Anim::Waiting, 400);
    assert_eq!(p.frame(400).col, 2);
}
#[test] fn reduce_motion_is_one_still_frame() {
    let mut p = Player::new(true);
    p.set(Anim::Failed, 50);
    assert_eq!(p.frame(9999), Frame { row: Row::Failed, col: 0, wake_ms: None });
}
#[test] fn manifest_defaults_and_escape() {
    let m = parse_manifest(r#"{"displayName":"Clawd"}"#, "clawd");
    assert_eq!((m.id.as_str(), m.display_name.as_str(), m.sheet.as_str()), ("clawd", "Clawd", "spritesheet.webp"));
    assert_eq!(parse_manifest("not json", "x").sheet, "spritesheet.webp");
    let dir = std::path::Path::new("/pets/clawd");
    let with = |s: &str| Manifest { id: "a".into(), display_name: "a".into(), sheet: s.into() };
    assert_eq!(sheet_file(dir, &with("s.png")), Some(dir.join("s.png")));
    assert_eq!(sheet_file(dir, &with("../s.png")), None);
    assert_eq!(sheet_file(dir, &with("/etc/s.png")), None);
}
#[test] fn head_top_finds_the_body() {
    // 40 x 40, a clay block from x 10..30, y 12..30, with one stray clay pixel above it
    let (w, h) = (40u32, 40u32);
    let mut px = vec![0u8; (w * h * 4) as usize];
    let mut put = |x: u32, y: u32| { let i = ((y * w + x) * 4) as usize; px[i..i + 4].copy_from_slice(&[222, 136, 109, 255]); };
    for y in 12..30 { for x in 10..30 { put(x, y); } }
    put(20, 5);
    let (cx, top) = head_top(&px, w, h).unwrap();
    assert_eq!(top, 12);
    assert!((cx - 19.5).abs() < 0.01);
    assert!(head_top(&vec![0u8; (w * h * 4) as usize], w, h).is_none());
}
```

- [ ] **Step 2:** Run `cargo test -p winter-claude pet::` → fails to compile (`pet` not found).
- [ ] **Step 3:** Implement `pet.rs` to the interfaces above. `Player::frame` is a pure function of `(anim, start_ms, reduce_motion, now_ms)`: reduce the elapsed time modulo the lap for loops; for the play-3-times anims, past `3 * lap` behave as idle started at `start_ms + 3 * lap`.
- [ ] **Step 4:** Run `cargo test -p winter-claude pet::` → all pass.
- [ ] **Step 5: Commit** — `git add crates/winter-claude/src/pet.rs crates/winter-claude/src/lib.rs && git commit -m "Pet sheet format and animation clock"`

---

### Task 2: Session signals for working rows

**Files:**
- Modify: `crates/winter-claude/src/hooks.rs`, `sessions.rs`, `present.rs`, `settings_file.rs`
- Modify: `crates/winter-app/src/mac/claude.rs` (`start_if_connected`), `crates/winter-app/src/mac/app.rs` (`periodic`)

**Interfaces — Produces:**

```rust
// hooks.rs — HookInput gains (serde default):
pub tool_use_id: String,

// present.rs
/// What a running tool is doing, for a working row
pub fn doing_line(tool: &str, input: &serde_json::Value) -> String;

// sessions.rs
pub const QUIET_AFTER: f64 = 180.0;          // working, no tool mid-run, no event
pub const TOOL_QUIET_AFTER: f64 = 1800.0;    // working with a tool mid-run, no event
pub enum SessionState { Working, NeedsPermission, WaitingInput, Done, Error, Quiet }  // Quiet is new; display_name "quiet"
pub struct RunningTool { pub id: String, pub line: String }
// Session gains:
pub tools: Vec<RunningTool>,   // tools mid-run, oldest first
pub seq: u64,                  // goes up every time state() changes
impl Session { /// The newest running tool's line, else "Thinking"
               pub fn doing(&self) -> &str; }
impl Sessions { /// Turn working sessions that went silent into Quiet. True when any changed.
                pub fn settle(&mut self, now: f64) -> bool; }

// settings_file.rs
pub const EVENTS: [&str; 10] = ["UserPromptSubmit", "PermissionRequest", "PreToolUse", "PostToolUse",
    "PostToolUseFailure", "Interrupt", "Notification", "Stop", "StopFailure", "SessionEnd"];
/// The app's hooks are in `existing` for every event in EVENTS, with this port and token
pub fn is_current(existing: &str, port: u16, token: &str) -> bool;
```

Rules:
- `PreToolUse`: activity `Working`; push `RunningTool { id: tool_use_id, line: doing_line(..) }`. `PostToolUse` and `PostToolUseFailure`: activity `Working`; remove the tool with that id (when the id is empty or unknown, remove the oldest). `Interrupt`: clear `tools`, clear `pending`, activity `Quiet`, returns `None`. `Stop`, `StopFailure`, `UserPromptSubmit`: clear `tools`. `Sessions::summary`: `Quiet` counts nowhere. `Notification` `idle_prompt` on a `Quiet` session is ignored like on `Done`.
- `settle`: a session whose `state()` is `Working` turns `Quiet` when `now - updated >= QUIET_AFTER` and `tools` is empty, or `now - updated >= TOOL_QUIET_AFTER` whatever `tools` holds (then `tools` is cleared).
- `seq`: every public method that can change `state()` (`apply`, `add_pending`, `remove_pending`, `settle`) compares `state()` before and after and adds 1 on a change. A new session starts at 1.
- `doing_line` wording: Bash/PowerShell/Monitor → ``Running `<first line of command>` `` ; Edit/MultiEdit/Write/NotebookEdit → `Editing <file name>`; Read → `Reading <file name>`; Grep/Glob → `Searching files`; WebSearch → `Searching "<query>"`; WebFetch → `Fetching <url>`; Task/Agent → `Running a subagent`; `mcp__server__tool_name` → `Calling tool name`; anything else → `Using <tool>`. File name = last path part. The whole line is cut to 120 chars with `truncate`.
- The server needs no change: any non-permission event already gets an empty `200`.
- App: `Claude::start_if_connected` — when the settings file holds the app's port and token but `!is_current(..)`, write `connect(Some(existing), port, token)` with `write_with_backup` before starting the server; on any error leave the file alone and set `problem`. `App::periodic` calls `self.claude.settle()` (new, wraps `sessions.settle(now)`) next to `prune()`.

- [ ] **Step 1: Write the failing tests**

In `sessions.rs` tests. The file already has `fn ev(name: &str, id: &str) -> HookInput`; add beside it
`fn tool(name: &str, id: &str, tool: &str, input: serde_json::Value, use_id: &str) -> HookInput` (an `ev` with
`tool_name`, `tool_input`, `tool_use_id` set). Each comment below is the events to apply, in order, with
`s.apply(&.., Host::Ghostty, t)`; `s` is a `Sessions`, the session is `"s1"`, and `t` is 0.0 unless given:

```rust
#[test] fn pre_tool_use_shows_what_is_running() {
    // UserPromptSubmit, then PreToolUse Bash {"command":"cargo test"} id "t1"
    assert_eq!(s.get("s1").unwrap().doing(), "Running `cargo test`");
    // PostToolUse id "t1"
    assert_eq!(s.get("s1").unwrap().doing(), "Thinking");
}
#[test] fn parallel_tools_pair_by_id() {
    // PreToolUse Read a.rs "t1", PreToolUse Read b.rs "t2", PostToolUse "t2"
    assert_eq!(s.get("s1").unwrap().doing(), "Reading a.rs");
}
#[test] fn interrupt_clears_running_tools_and_goes_quiet() {
    // UserPromptSubmit, PreToolUse "t1", Interrupt
    let x = s.get("s1").unwrap();
    assert_eq!(x.state(), SessionState::Quiet);
    assert!(x.tools.is_empty());
    assert_eq!(s.summary().working, 0);
    // the next prompt brings it back
    // UserPromptSubmit
    assert_eq!(s.get("s1").unwrap().state(), SessionState::Working);
}
#[test] fn silent_working_session_goes_quiet_after_three_minutes() {
    // UserPromptSubmit at t = 0
    assert!(!s.settle(179.0));
    assert!(s.settle(180.0));
    assert_eq!(s.get("s1").unwrap().state(), SessionState::Quiet);
}
#[test] fn tool_mid_run_goes_quiet_after_thirty_minutes() {
    // UserPromptSubmit at 0, PreToolUse "t1" at 1
    assert!(!s.settle(1700.0));
    assert!(s.settle(1801.0));
    assert!(s.get("s1").unwrap().tools.is_empty());
}
#[test] fn seq_moves_only_when_the_state_changes() {
    // UserPromptSubmit -> seq a; PostToolUse -> still a; Stop -> a + 1; add_pending -> a + 2; remove_pending -> a + 3
}
#[test] fn post_tool_use_failure_ends_the_tool() { /* PreToolUse "t1", PostToolUseFailure "t1" -> doing() == "Thinking", state Working */ }
```

In `present.rs` tests:

```rust
#[test] fn doing_lines() {
    assert_eq!(doing_line("Bash", &json!({"command": "cargo test\necho hi"})), "Running `cargo test`");
    assert_eq!(doing_line("Edit", &json!({"file_path": "/a/b/draw.rs"})), "Editing draw.rs");
    assert_eq!(doing_line("Read", &json!({"file_path": "NOTES.md"})), "Reading NOTES.md");
    assert_eq!(doing_line("WebSearch", &json!({"query": "codex pet"})), "Searching \"codex pet\"");
    assert_eq!(doing_line("mcp__kb__read_page", &json!({})), "Calling read page");
    assert_eq!(doing_line("Frobnicate", &json!({})), "Using Frobnicate");
    assert!(doing_line("Bash", &json!({"command": "x".repeat(500)})).chars().count() <= 120);
}
```

In `settings_file.rs` tests:

```rust
#[test] fn is_current_after_connect() {
    let t = connect(None, 47823, "tok").unwrap();
    assert!(is_current(&t, 47823, "tok"));
    assert!(!is_current(&t, 47823, "other"));
}
#[test] fn is_current_false_for_the_old_seven_hooks_and_reconnect_fixes_it() {
    // build `old` by connecting, then deleting the PreToolUse, PostToolUseFailure and Interrupt keys with serde_json
    assert!(!is_current(&old, 47823, "tok"));
    let new = connect(Some(&old), 47823, "tok").unwrap();
    assert!(is_current(&new, 47823, "tok"));
    // a foreign hook under PreToolUse survives, in place
}
#[test] fn is_current_false_for_junk() { assert!(!is_current("[]", 47823, "tok")); assert!(!is_current("not json", 47823, "tok")); }
```

Update the existing assertions that count `EVENTS.len()` only if they hard-code 7.

- [ ] **Step 2:** Run `cargo test -p winter-claude` → the new tests fail.
- [ ] **Step 3:** Implement the rules above; fix every `match` on `SessionState` the compiler flags (`Quiet` gets no card, no menu attention, menu line "quiet").
- [ ] **Step 4:** Run `cargo test --workspace` and `cargo clippy --all-targets` → clean.
- [ ] **Step 5: Commit** — `git commit -am "Sessions: running tools, interrupt and quiet, three more hooks"`

---

### Task 3: The tray model

**Files:**
- Create: `crates/winter-claude/src/tray.rs`
- Modify: `crates/winter-claude/src/lib.rs` (`pub mod tray;`)

**Interfaces:**
- Consumes: `Sessions`, `Session::{state, doing, name, seq, asks, host}`, `PendingRequest`, `present::{permission_card, session_card}`, `pet::Anim`.
- Produces:

```rust
/// In order of urgency, most urgent first
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum RowKind { Permission, Question, Failed, Done, Working }

#[derive(Clone, Debug, PartialEq)]
pub struct RowRequest { pub id: u64, /// "Claude wants to run:\ncargo test"
                        pub text: String, pub always: bool, pub in_terminal: bool }

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub session: String,
    pub kind: RowKind,
    pub title: String,          // Session::name()
    pub body: String,           // empty for a Permission row
    pub detail: String,         // everything Claude said; empty when there is no more than the body
    pub requests: Vec<RowRequest>,   // oldest first; only for Permission
    pub can_reply: bool,        // every kind but Permission
    pub can_dismiss: bool,      // every kind but Permission
    pub updated: f64,
}

#[derive(Debug, Default)]
pub struct Tray { pub folded: bool, /* dismissed: session id -> seq */ }
impl Tray {
    /// The rows to draw, most urgent first, newest first inside a kind
    pub fn rows(&self, sessions: &Sessions, requests: &[PendingRequest]) -> Vec<Row>;
    /// How many rows there would be unfolded (the badge number)
    pub fn count(&self, sessions: &Sessions, requests: &[PendingRequest]) -> usize;
    /// The most urgent kind among them, ignoring the fold (badge colour, pet animation, lights)
    pub fn top(&self, sessions: &Sessions, requests: &[PendingRequest]) -> Option<RowKind>;
    /// Hide `session`'s row until its state changes. No effect on a Permission row.
    pub fn dismiss(&mut self, session: &str, sessions: &Sessions);
    /// Drop dismissals of sessions that are gone
    pub fn forget(&mut self, sessions: &Sessions);
}
pub fn anim(top: Option<RowKind>) -> crate::pet::Anim;
```

Rules:
- Kind from `Session::state()`: `NeedsPermission` → Permission; `WaitingInput` → Question; `Error` → Failed; `Done` → Question when `asks`, else Done; `Working` → Working; `Quiet` → no row.
- A row is hidden while its session's `seq` equals the dismissed one, unless its kind is Permission.
- Folded hides Working, Done and Failed rows. Permission and Question rows always show.
- Body: Working → `doing()`; Question/Done/Failed → the `body` of `present::session_card`; `detail` from the same card. Permission → one `RowRequest` per id in `Session::pending` that is found in `requests`, `text` = `permission_card(..).body`, `always` = `suggestion.is_some()`, `in_terminal` = host is not `Host::ClaudeApp`.
- `anim`: Permission or Question → `Anim::Waiting`; Failed → `Anim::Failed`; Done → `Anim::Review`; Working → `Anim::Working`; None → `Anim::Idle`.

- [ ] **Step 1: Write the failing tests** (in `tray.rs`; build sessions with real hook events as `sessions.rs` tests do)

```rust
#[test] fn order_is_needs_you_failed_done_working_newest_first() {
    // s1 working (t=1), s2 done (t=2), s3 error (t=3), s4 question (t=4), s5 permission (t=5), s6 done (t=6)
    let kinds: Vec<_> = tray.rows(&s, &reqs).iter().map(|r| (r.session.as_str(), r.kind)).collect();
    assert_eq!(kinds, [("s5", Permission), ("s4", Question), ("s3", Failed), ("s6", Done), ("s2", Done), ("s1", Working)]);
}
#[test] fn folded_keeps_only_rows_that_need_you() {
    tray.folded = true;
    assert_eq!(tray.rows(&s, &reqs).len(), 2);
    assert_eq!(tray.count(&s, &reqs), 6);
    assert_eq!(tray.top(&s, &reqs), Some(RowKind::Permission));
}
#[test] fn permission_arriving_while_folded_or_dismissed_shows() {
    // s1 working, dismissed, tray folded; then add_pending(s1, id 7)
    let rows = tray.rows(&s, &reqs);
    assert_eq!((rows.len(), rows[0].kind, rows[0].requests.len()), (1, RowKind::Permission, 1));
}
#[test] fn two_requests_one_answered_keeps_the_row() {
    // add_pending 7 and 8 for s1; rows[0].requests ids == [7, 8], oldest first
    // remove_pending(7): rows[0].kind == Permission, requests ids == [8]
}
#[test] fn dismissed_row_returns_when_the_state_changes() {
    // s1 done; dismiss; rows empty and top() == None; then UserPromptSubmit: one Working row
}
#[test] fn permission_rows_cannot_be_dismissed() { /* dismiss on a Permission row: still there, can_dismiss false */ }
#[test] fn quiet_sessions_have_no_row() { /* Interrupt: rows empty, anim(top) == Anim::Idle */ }
#[test] fn working_row_says_what_is_running() { /* PreToolUse Bash cargo test: rows[0].body == "Running `cargo test`" */ }
#[test] fn pet_follows_the_most_urgent_row() {
    assert_eq!(anim(Some(RowKind::Question)), Anim::Waiting);
    assert_eq!(anim(Some(RowKind::Done)), Anim::Review);
    assert_eq!(anim(None), Anim::Idle);
}
```

- [ ] **Step 2:** Run `cargo test -p winter-claude tray::` → fails to compile.
- [ ] **Step 3:** Implement `tray.rs`.
- [ ] **Step 4:** Run `cargo test -p winter-claude` → all pass.
- [ ] **Step 5: Commit** — `git commit -am "Tray model: rows, order, fold, dismiss"` (after `git add crates/winter-claude/src/tray.rs`)

---

### Task 4: Pet art: fetch, bundle, load

**Files:**
- Modify: `Scripts/bundle.sh`, `.gitignore` (add `/assets/pets`)
- Create: `crates/winter-app/src/mac/petart.rs`; modify `crates/winter-app/src/mac/mod.rs` (`mod petart;`), `crates/winter-app/Cargo.toml` (only `objc2-core-graphics` / `objc2-app-kit` features if the compiler asks for them)

**Interfaces:**
- Consumes: `winter_claude::pet::{sheet_rows, parse_manifest, sheet_file, head_top, Row, COLS, CELL_W, CELL_H}`; `winter_festive::art::santa_cap()` (keep it; Task 8 leaves it in place).
- Produces:

```rust
pub struct PetInfo { pub id: String, pub name: String, pub dir: PathBuf }
/// Pets in the app bundle (`Contents/Resources/pets/*`) then in
/// `~/Library/Application Support/WinterIsComing/pets/*`; a later id replaces an earlier one
pub fn list() -> Vec<PetInfo>;

pub struct PetArt {
    pub info: PetInfo,
    /// frames[row][col] for the 9 rows of `Row::ALL`, `Row::durations_ms().len()` frames each
    pub frames: Vec<Vec<objc2_core_foundation::CFRetained<objc2_core_graphics::CGImage>>>,
    /// The part of a cell anything is ever drawn in, over all frames, as fractions of the cell:
    /// (x, y from the top, w, h)
    pub bbox: (f32, f32, f32, f32),
    /// Per frame: the head top as fractions of the cell (x centre, y from the top); None = no cap
    pub head: Vec<Vec<Option<(f32, f32)>>>,
}
/// None when the folder has no readable sheet of a size `sheet_rows` accepts
pub fn load(info: &PetInfo) -> Option<PetArt>;
/// The Santa cap as an image, and its size in points
pub fn cap_image() -> (CFRetained<CGImage>, (f64, f64));
```

- [ ] **Step 1: bundle.sh.** Replace nothing yet (the Clawd block goes in Task 8); add after it:

```bash
# The animated Claude pet (a community Clawd in the Codex pet format). Not in the repo: fetched once
# into the git-ignored assets/pets/clawd.
PET=assets/pets/clawd
PET_ID=clawd-svg
mkdir -p "$PET"
if [[ ! -s "$PET/spritesheet.webp" ]]; then
    SHEET_URL=$(curl -fsSL -A "Mozilla/5.0" "https://codex-pets.net/api/pets/$PET_ID/share-data" | plutil -extract pet.spritesheetUrl raw - 2>/dev/null)
    [[ "$SHEET_URL" == https://codex-pets.net/* ]] && curl -fsSL -A "Mozilla/5.0" "$SHEET_URL" -o "$PET/spritesheet.webp" \
        || { rm -f "$PET/spritesheet.webp"; echo "Could not fetch the pet art"; }
fi
[[ -s "$PET/spritesheet.webp" ]] && printf '{"id":"clawd","displayName":"Clawd","spritesheetPath":"spritesheet.webp"}\n' > "$PET/pet.json"
mkdir -p "$APP/Contents/Resources/pets/clawd"
cp "$PET"/pet.json "$PET"/spritesheet.webp "$APP/Contents/Resources/pets/clawd/" 2>/dev/null || echo "No pet art: the Claude pet stays hidden"
```

- [ ] **Step 2:** Run `Scripts/bundle.sh`; expect `assets/pets/clawd/spritesheet.webp` to exist, `sips -g pixelWidth -g pixelHeight` on it to print 1536 and 2288, and `git status --short` to show nothing under `assets/`.
- [ ] **Step 3: Implement `petart.rs`.** `load`: read `pet.json` (absent is fine) → `sheet_file` → `NSImage::initWithContentsOfFile` → its `CGImage` → check `sheet_rows(width, height)` → for each used frame, draw that 192 x 208 region into its own premultiplied RGBA8 `CGBitmapContext` (this also gives the bytes for `head_top` and the bbox) and keep the context's image. Drop the full sheet before returning. `bbox` = union of every frame's opaque bounds (alpha > 0), padded by 2 px, clamped to the cell. `cap_image`: `santa_cap()`'s pixels through the same bitmap-context path; look at how `FestiveArt::register` reads a `Canvas` to hand it to the renderer.
- [ ] **Step 4: Write the tests** (in `petart.rs`, they run on this Mac):

```rust
#[test] fn loads_the_fetched_clawd() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/pets/clawd");
    if !dir.join("spritesheet.webp").exists() { eprintln!("no pet art fetched; skipped"); return; }
    let art = load(&PetInfo { id: "clawd".into(), name: "Clawd".into(), dir }).unwrap();
    assert_eq!(art.frames.len(), 9);
    assert_eq!(art.frames[0].len(), 6);
    assert_eq!(art.frames[5].len(), 8);
    assert!(art.head[0][0].is_some(), "idle frame 0 has a head");
    let (x, y, w, h) = art.bbox;
    assert!(w < 0.9 && h < 0.9 && x >= 0.0 && y >= 0.0, "Clawd fills only part of the cell: {:?}", art.bbox);
}
#[test] fn bad_folders_give_no_pet() {
    let dir = std::env::temp_dir().join(format!("winter-petart-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let info = |d: &std::path::Path| PetInfo { id: "x".into(), name: "x".into(), dir: d.to_path_buf() };
    assert!(load(&info(&dir)).is_none(), "no sheet");
    std::fs::write(dir.join("spritesheet.webp"), b"not an image").unwrap();
    assert!(load(&info(&dir)).is_none(), "corrupt sheet");
    std::fs::write(dir.join("pet.json"), br#"{"spritesheetPath":"../../etc/passwd"}"#).unwrap();
    assert!(load(&info(&dir)).is_none(), "path escapes the folder");
    std::fs::remove_dir_all(&dir).ok();
}
```

- [ ] **Step 5:** Run `cargo test -p winter-app petart` → pass. Run `cargo clippy --all-targets` → clean.
- [ ] **Step 6: Commit** — `git add Scripts/bundle.sh .gitignore crates/winter-app && git commit -m "Fetch and load the animated Clawd pet"`

---

### Task 5: The corner, pet half

**Files:**
- Create: `crates/winter-app/src/mac/corner.rs`; modify `mod.rs`
- Modify: `crates/winter-core/src/settings.rs` (three settings), `crates/winter-app/src/mac/delegate.rs` (the timer action), `crates/winter-app/src/mac/claude.rs` (owns the `Corner`), `crates/winter-app/src/mac/app.rs` (ground height, visibility, `claude_pet_clicked`)

**Interfaces:**
- Consumes: `petart::{PetArt, cap_image}`, `pet::{Player, Anim, Frame}`, `tray::RowKind`, the `CardPanel` class in `claude.rs` (move it to `corner.rs`).
- Produces:

```rust
// winter-core settings.rs (serde default, camelCase like the rest)
pub claude_pet: String,          // pet id; default "clawd"
pub claude_pet_size: f64,        // width of one cell in points; default 96.0; clamped() keeps 64.0..=160.0
pub claude_tray_folded: bool,    // default false

// corner.rs
pub struct Corner { /* pet panel, tray panel, layers, Player, timer, art */ }
impl Corner {
    pub fn new(mtm: MainThreadMarker, delegate: Retained<Delegate>) -> Self;
    pub fn set_art(&mut self, art: Option<PetArt>, cell_pt: f64);
    pub fn set_pet_visible(&mut self, on: bool);
    pub fn set_reduce_motion(&mut self, on: bool);
    pub fn set_anim(&mut self, a: Anim);                 // what the sessions say; hover and greeting sit on top of it
    pub fn greet(&mut self);                             // play the wave, then return to the set anim
    pub fn set_ground(&mut self, y: Option<f64>);        // global y of the snow under the pet; None = the screen's bottom edge
    pub fn set_badge(&mut self, n: usize, top: Option<RowKind>);   // n == 0 hides it
    pub fn tick(&mut self);                              // the frame timer fired
    pub fn hover(&mut self, inside: bool);
    pub fn reposition(&mut self);                        // screens changed
    /// Top edge and right edge (global points) the tray should sit against
    pub fn tray_anchor(&self) -> (f64, f64);
}
// claude.rs: `Claude` gains `pub corner: Corner` (made in `Claude::new`, pet hidden until Task 7 shows it),
//            `pub fn corner_tick(&mut self)` and `pub fn corner_hover(&mut self, inside: bool)`, both forwarding.
// delegate.rs: `cornerTick:` (NSTimer target) -> with_app(|a| a.claude.corner_tick());
//              the pet view's enter/exit -> with_app(|a| a.claude.corner_hover(inside));
//              the pet view's mouseUp -> with_app(|a| a.claude_pet_clicked()), an empty method on `App`
//              in this task; Task 7 fills it.
```

Decisions:
- Two panels, not one: each is exactly as big as what it draws, so empty space never swallows clicks. Both are built like today's card panels (`Borderless | NonactivatingPanel`, `NSStatusWindowLevel`, clear, `CanJoinAllSpaces | Stationary | FullScreenAuxiliary | IgnoresCycle`), without a window shadow for the pet.
- Pet panel size = `bbox` of the cell at `cell_pt` (cell height = `cell_pt * 208 / 192`), plus room above for the cap. Its bottom edge is the feet. X: the panel's centre is `PET_INSET` (56 pt, the constant `draw.rs` uses today) from the main display's right edge, moved left if the panel would cross the edge. Main display = the one at the global origin, as today.
- Y: `set_ground(Some(y))` puts the feet at `y - 1`, like `draw_pet`; `None` uses the main screen's `frame().origin.y`. `App` calls `set_ground` from `frame()` with the same ground lookup `draw_pet` does (`surfaces.surface(SurfaceManager::ground_id(id))`, column at the pet's x, clamped to `min_y ..= min_y + 120`) when the value moved by 1 pt or more, and with `None` from `update_running()` when the overlays are hidden.
- Frames: a `CALayer` with `contentsGravity` resize and `magnificationFilter` nearest; `tick` sets `contents` to `frames[row][col]` and moves the cap layer to `head[row][col]` (hidden when `None`). One non-repeating `NSTimer` is scheduled for `Frame::wake_ms`; none when it is `None` or the pet is hidden. Times come from a monotonic clock in ms.
- Cap: bottom-centre of the cap at the head top, one cap pixel (3 pt) below it, scaled by `cell_pt / 96`.
- Hover: an `NSTrackingArea` (`MouseEnteredAndExited | ActiveAlways`) on the pet view; while inside, the player runs `Anim::Hover`; on exit it returns to the set anim. Greeting: `greet()` runs `Anim::Greeting` until its three laps end (3 x 700 ms), then the set anim. `set_anim` during a greeting or hover is stored and applied after.
- Badge: a small round layer at the pet's top-right, number in 10 pt medium, background = `CardKind::accent` colour of `top` (Working uses the grey the status mark uses). Shown only when `n > 0`.
- The pet shows when `claude_snowman` is on, the server is listening and art loaded: the rule `Claude::pet` has today.

- [ ] **Step 1: Settings test** in `crates/winter-core/tests/settings_and_tuning.rs`:

```rust
#[test] fn pet_settings_default_and_clamp() {
    let s = AppSettings::default();
    assert_eq!((s.claude_pet.as_str(), s.claude_pet_size, s.claude_tray_folded), ("clawd", 96.0, false));
    let mut t = s.clone(); t.claude_pet_size = 500.0;
    assert_eq!(t.clamped().claude_pet_size, 160.0);
    t.claude_pet_size = 1.0;
    assert_eq!(t.clamped().claude_pet_size, 64.0);
}
```

- [ ] **Step 2:** Run `cargo test -p winter-core pet_settings` → fails; add the settings; passes.
- [ ] **Step 3:** Implement `corner.rs` (pet half) and the two delegate actions. Add a look check to `mod.rs`: `--corner-snapshot <prefix>` (next to `--cards-snapshot`) that loads the pet, and for each of `Idle, Working, Waiting, Review, Failed, Greeting, Hover` writes the pet panel's content at lap time 0 and at the third frame to `<prefix>-pet-<anim>-<n>.png`, using the PNG writer `snapshot_cards` uses.
- [ ] **Step 4: Verify.** `cargo build --release && Scripts/bundle.sh`, then `WinterIsComing.app/Contents/MacOS/winter-is-coming --corner-snapshot /tmp/corner`. Open the PNGs: Clawd is whole in every one, the cap sits on the head (also on the tilted waiting frames), nothing is cut off at the panel edge.
- [ ] **Step 5:** `cargo test --workspace`, `cargo clippy --all-targets` → clean.
- [ ] **Step 6: Commit** — `git commit -am "Corner: the animated pet in its own panel"` (after adding the new file)

---

### Task 6: The corner, tray half

**Files:**
- Create: `crates/winter-app/src/mac/rowlook.rs`; modify `mod.rs`
- Modify: `crates/winter-app/src/mac/corner.rs`, `crates/winter-app/src/mac/claude.rs` (`CardAction`), `delegate.rs`

**Interfaces:**
- Consumes: `tray::{Row, RowKind, RowRequest}`, `cardlook::{button, reply_field, close_button}` and its colours (move what is reused into `rowlook.rs`), `Corner::tray_anchor`.
- Produces:

```rust
// claude.rs
pub enum CardAction { Allow, AlwaysAllow, Deny, InTerminal, Open, Dismiss, Expand, Reply }   // 8 values: tags stay 3 bits
// Tags: request buttons use the request id (as today); row actions use the row's number,
// `SESSION_CARD_BASE + n`, which `Claude` assigns per session id (Task 7).

// rowlook.rs
pub const TRAY_W: f64 = 320.0;
pub const ROW_GAP: f64 = 6.0;
pub struct RowState { pub expanded: bool, pub replying: bool, pub hovered: bool }
/// Height of the row's view for this content
pub fn row_height(row: &Row, st: &RowState) -> f64;
/// The row's view, TRAY_W wide. `row_no` is the number row actions carry in their tags.
pub fn row_view(row: &Row, row_no: u64, st: &RowState, placeholder: &str, delegate: &Delegate, mtm: MainThreadMarker) -> Retained<NSView>;

// corner.rs
impl Corner {
    /// Rebuild the tray. `rows` come with their row number and state, most urgent first.
    pub fn set_rows(&mut self, rows: &[(Row, u64, RowState, &'static str)]);
    pub fn set_tray_visible(&mut self, on: bool);
    pub fn focus_reply(&mut self, row_no: u64);
}
// delegate.rs: `claudeRowHover:` is not an action; the row view class reports enter/exit through
// with_app(|a| a.claude_row_hover(row_no, inside)); a click on the row's background sends
// `claudeCard:` with the Open tag.
```

Layout decisions:
- Row: 12 pt corners, the dark card background and 1 px border of `cardlook`, padding 12 x 8. Line 1: the status mark (spinner glyph for Working, clock for Permission, question mark for Question, check for Done, warning for Failed) in the kind's `accent` colour, then the title (13 pt semibold, one line, tail-truncated). Then the body: 12 pt, 2 lines, ending in "…" (the wrapping `card_view` does today).
- Permission row: instead of a body, each request's `text` (up to 4 lines) with its buttons under it: Allow (filled with the accent), Always Allow when `always`, Deny, Answer in Terminal when `in_terminal`. Requests are separated by a hairline.
- Hover (not for Permission rows): ✕ at the top-left when `can_dismiss`; a chevron at the top-right in place of the status mark when `detail` is not empty (tag Expand); "Reply" at the bottom-right when `can_reply` (tag Reply). Hover never changes the row's height.
- Expanded: the body is replaced by `detail` in the scrolling box `card_view` uses (`DETAIL_H` = 150). Replying: the reply field of `cardlook::reply_field` under the body, focused; Enter sends through the existing `claudeReply:` action with the row number as its tag; Escape closes it. Expanded and replying are kept per session by `Claude`.
- Tray panel: `TRAY_W` wide, right edge 12 pt from the screen's right edge, bottom edge 6 pt above `Corner::tray_anchor().0`. Rows stack top to bottom in the order given. Height = all rows, capped at the height of the first four rows plus gaps and at the screen's visible height above the pet; past the cap the rows sit in an `NSScrollView` (no visible scroller) that starts at the top, and a small pill "+N more" sits at the bottom edge while rows are below the fold (N = rows whose bottom is below it); clicking it scrolls one row.
- No rows: the tray panel is ordered out.
- With no pet (no art, or the pet is off), `tray_anchor` is the main screen's bottom-right corner plus the same margins.
- Rows appear and leave with a 0.18 s fade; none under Reduce Motion.

- [ ] **Step 1:** Extend `--corner-snapshot` to also write `<prefix>-tray.png`: the tray built from a fixed list of sample rows — a Permission row with two requests (one with Always Allow, long command of 300 chars), a Question row, a Failed row, a Done row with a long `detail` (expanded), a Done row in reply mode, and a Working row "Running `cargo test --workspace`" — and `<prefix>-tray-many.png` with eight rows, to show the cap at four and the "+N more" pill.
- [ ] **Step 2:** Implement `rowlook.rs` and the tray half of `corner.rs`; add `Expand` and `Reply` to `CardAction` and update the `card_tags_round_trip` test to cover all eight.
- [ ] **Step 3: Verify.** Build, bundle, run `--corner-snapshot /tmp/corner`, open `/tmp/corner-tray.png` and `/tmp/corner-tray-many.png`: every row's text fits inside it, buttons do not overlap text, the long command ends in "…", the permission row is on top, the pill reads "+4 more".
- [ ] **Step 4:** `cargo test --workspace`, `cargo clippy --all-targets` → clean.
- [ ] **Step 5: Commit** — `git commit -am "Corner: the tray of session rows"` (after adding the new file)

---

### Task 7: The controller feeds the corner

**Files:**
- Modify: `crates/winter-app/src/mac/claude.rs`, `app.rs`, `prefs.rs`, `delegate.rs`, `mod.rs`

**Interfaces:**
- Consumes: everything above.
- Produces (in `Claude`, beside the `corner` from Task 5): `tray: Tray`, `row_nos: HashMap<String, u64>`, `expanded: HashSet<String>`, `replying: Option<String>`, and

```rust
fn refresh(&mut self, st: &AppSettings);        // tray.rows -> corner.set_rows, set_badge, set_anim
pub fn settle(&mut self, st: &AppSettings);      // sessions.settle + refresh when it changed
pub fn row_hover(&mut self, row_no: u64, inside: bool);
// App::claude_pet_clicked (empty since Task 5): flips settings.claude_tray_folded, saves the settings
// the way a Preferences change does, then claude.apply_settings
```

`refresh` details: `tray.folded = st.claude_tray_folded`; `corner.set_badge(n, top)` with `n = tray.count(..)` when folded and 0 when not; `corner.set_anim(tray::anim(tray.top(..)))`; `corner.set_tray_visible(st.claude_cards)`.

Behaviour to keep or change:
- Remove `Card`, `cards`, `add_card`, `layout`, `show_permission_card`, `show_session_card`, `close_card`, `MAX_CARDS`, `pet()`. `refresh` runs at the end of `handle`, `card_action`, `reply`, `settle`, `prune`, `apply_settings`.
- Keep the hand-back: when a session stops or ends, its open requests are answered `Decision::Release` and removed (what `close_session_cards(.., true)` does today). With the tray off (`claude_cards` false) a request is released at once, as today.
- `card_action`: request ids → decisions as today. Row numbers: `Open` → `jump(session)` then `tray.dismiss`; `Dismiss` → `tray.dismiss`; `Expand` → toggle in `expanded`; `Reply` → `replying = Some(session)`, then `corner.focus_reply`. A session going back to work clears its `expanded` and `replying`.
- `reply(tag, text)`: the tag is now a row number; look the session up in `row_nos`; on success clear `replying`.
- Lights: `glow` replaces "a Question card is up" with `tray.top(..) == Some(RowKind::Question)` (with `waiting_input`), and "a Done card is up" with "any undismissed Done row" (`tray.rows` ignoring the fold: add `Tray::has(&self, kind, ..) -> bool` if that reads better). `alert_at` is set when a row of a kind other than Working first appears for a session `seq`.
- Sounds and hotkeys: unchanged triggers; the hotkeys act on the newest open request (largest id in `requests`) and are registered while `requests` is not empty.
- Launch: load the pet (`petart::list()` → the one whose id is `claude_pet`, else the first), `corner.set_art`, `corner.greet()` once when the pet first shows. `apply_settings` reloads on a change of `claude_pet` or `claude_pet_size` (and greets again when the pet itself changed), and passes Reduce Motion (`respect_reduce_motion` and the system setting, the pair the snow uses).
- `App`: stop passing `pet` into `DisplayView` (pass `PetMood::Hidden` until Task 8 removes the field); `set_ground` and `reposition` calls from Task 5; `periodic` calls `claude.settle`.
- Preferences, Claude tab: "Show cards for permission requests and finished sessions" → "Show the tray of sessions above the pet"; "Show the Claude pet (Clawd) in a Santa cap" stays; add a "Pet size" slider (64 to 160) and, only when `petart::list().len() > 1`, a "Pet" pop-up of names; the note about the lights loses "Open brings forward…" and gains "Click the pet to fold the tray."
- Remove `--cards-snapshot` and `snapshot_cards`; `--corner-snapshot` takes their place.

- [ ] **Step 1:** Make the changes. The compiler lists every use of the removed card functions.
- [ ] **Step 2:** `cargo test --workspace`, `cargo clippy --all-targets` → clean. `--preferences-snapshot /tmp/prefs` → open the Claude tab picture: the new wording and the slider fit.
- [ ] **Step 3: Live check on this Mac.** `Scripts/bundle.sh --install`, start the app, open Preferences → Claude and confirm it says connected (the hooks were refreshed: `grep -c winter-claude ~/.claude/settings.json` prints 10). Then in a terminal Claude Code session in a scratch folder:
  1. Send a prompt that runs `sleep 20`: a working row appears above the pet reading "Running `sleep 20`"; Clawd types.
  2. Let it finish: the row turns to a done row with Claude's last words; Clawd shows the magnifier three times, then idles; the lights flash green as before.
  3. Click the pet: the done row hides and a badge "1" shows. Ask for something that needs permission: its row appears though folded; Allow from the row works.
  4. Start a long command and press Escape: the row goes away within a second.
  5. Pause Snow from the menu: the pet and tray stay.
- [ ] **Step 4: Commit** — `git commit -am "The tray replaces the cards; the pet follows the sessions"`

---

### Task 8: Remove the still Clawd; notes

**Files:**
- Delete: `crates/winter-festive/src/pet.rs`, `crates/winter-app/src/mac/cardlook.rs` (if nothing uses it now)
- Modify: `crates/winter-festive/src/draw.rs` (`PetMood`, `draw_pet`, `register_pet`, the pet/blush/bubble slots, `PET_NEWS`, `DisplayView.pet`), `src/art.rs` (remove `blush`, `bubble` and their constants; keep `santa_cap`), `src/lib.rs`, `Cargo.toml` (remove `resvg`), `tests/festive.rs` and `tests/snapshot.rs` (drop the pet cases and the `pet` field), `crates/winter-app/src/mac/app.rs` (the Clawd loading block), `Scripts/bundle.sh` (the Clawd SVG block), `.gitignore` (the `/assets/clawd` lines)
- Modify: `crates/winter-claude/NOTES.md`, `crates/winter-festive/NOTES.md`, `docs/manual-tests.md`, `docs/superpowers/specs/2026-12-16-claude-status-design.md` (one line: the cards and the still pet were replaced, see the 2026-12-19 design)

- [ ] **Step 1:** Remove the code and the dependency; `cargo build` until the compiler is quiet. `grep -rn "resvg\|PetMood\|clawd-" crates Scripts` prints nothing.
- [ ] **Step 2:** `cargo test --workspace`, `cargo clippy --all-targets` → clean. `PET_INSET` stays (the corner uses it): move it to `corner.rs` if `draw.rs` no longer needs it.
- [ ] **Step 3:** `docs/manual-tests.md`: replace the card steps under "Claude Code status" with the seven checks of the spec's "To test on the Mac" plus the five live checks of Task 7. `winter-claude/NOTES.md`: the ten hooks, `pet`, `tray`, quiet. `winter-festive/NOTES.md`: the pet is no longer drawn here.
- [ ] **Step 4: Memory check.** `Scripts/bundle.sh --install`, run for a minute with one working session, then `footprint -p WinterIsComing | grep -i "phys_footprint"`; compare with the same reading taken on the commit before Task 4. The difference is under 8 MB.
- [ ] **Step 5: Commit** — `git commit -am "Remove the still Clawd and the SVG path"`
