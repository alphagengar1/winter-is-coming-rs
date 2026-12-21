//! Whole stories through the public API: hook events as the server would parse them, then the
//! tray rows, the top kind, the pet animation and the pet's frames.

use serde_json::json;
use winter_claude::permission::PendingRequest;
use winter_claude::pet::{Anim, Player, Row as SheetRow};
use winter_claude::sessions::{QUIET_AFTER, TOOL_QUIET_AFTER};
use winter_claude::tray::{anim, Row, RowKind, Tray};
use winter_claude::{HookInput, Host, Sessions};

fn event(v: serde_json::Value) -> HookInput {
    HookInput::parse(v.to_string().as_bytes()).expect("a valid hook body")
}

fn plain(name: &str, sid: &str) -> HookInput {
    event(json!({ "hook_event_name": name, "session_id": sid, "cwd": "/Users/me/proj" }))
}

fn bash(sid: &str, cmd: &str, use_id: &str) -> serde_json::Value {
    json!({ "session_id": sid, "cwd": "/Users/me/proj", "tool_name": "Bash",
            "tool_input": { "command": cmd }, "tool_use_id": use_id })
}

fn with_name(mut v: serde_json::Value, name: &str) -> HookInput {
    v["hook_event_name"] = json!(name);
    event(v)
}

fn stop(sid: &str, said: &str) -> HookInput {
    event(json!({ "hook_event_name": "Stop", "session_id": sid, "cwd": "/Users/me/proj", "last_assistant_message": said }))
}

fn request(id: u64, sid: &str) -> PendingRequest {
    PendingRequest {
        id,
        session_id: sid.into(),
        cwd: "/Users/me/proj".into(),
        host: Host::ClaudeApp,
        tool: "Bash".into(),
        summary: "rm -rf build".into(),
        suggestion: None,
    }
}

fn only(rows: &[Row]) -> &Row {
    assert_eq!(rows.len(), 1, "{rows:?}");
    &rows[0]
}

#[test]
fn prompt_tool_and_stop_walk_the_row_and_the_pet() {
    let mut s = Sessions::new();
    let tray = Tray::default();
    let mut player = Player::new(false);

    s.apply(&plain("UserPromptSubmit", "a"), Host::Ghostty, 1.0);
    let rows = tray.rows(&s, &[]);
    assert_eq!((only(&rows).kind, only(&rows).body.as_str()), (RowKind::Working, "Thinking"));
    assert_eq!(anim(tray.top(&s, &[])), Anim::Working);

    s.apply(&with_name(bash("a", "sleep 20", "t1"), "PreToolUse"), Host::Ghostty, 2.0);
    let rows = tray.rows(&s, &[]);
    assert_eq!((only(&rows).kind, only(&rows).body.as_str()), (RowKind::Working, "Running `sleep 20`"));
    assert_eq!(anim(tray.top(&s, &[])), Anim::Working);

    s.apply(&with_name(bash("a", "sleep 20", "t1"), "PostToolUse"), Host::Ghostty, 22.0);
    let rows = tray.rows(&s, &[]);
    assert_eq!((only(&rows).kind, only(&rows).body.as_str()), (RowKind::Working, "Thinking"));

    s.apply(&stop("a", "The sleep finished cleanly."), Host::Ghostty, 23.0);
    let rows = tray.rows(&s, &[]);
    assert_eq!((only(&rows).kind, only(&rows).body.as_str()), (RowKind::Done, "The sleep finished cleanly."));
    assert_eq!(tray.top(&s, &[]), Some(RowKind::Done));
    let a = anim(tray.top(&s, &[]));
    assert_eq!(a, Anim::Review);

    // The pet plays Review three laps (3 x 1030 ms), then rests in idle
    player.set(a, 10_000);
    for lap in 0..3u64 {
        let f = player.frame(10_000 + lap * 1030);
        assert_eq!((f.row, f.col), (SheetRow::Review, 0), "lap {lap}");
        let f = player.frame(10_000 + lap * 1030 + 1029);
        assert_eq!((f.row, f.col), (SheetRow::Review, 5), "end of lap {lap}");
    }
    assert_eq!(player.frame(10_000 + 3 * 1030).row, SheetRow::Idle);
    assert_eq!(player.frame(10_000 + 60_000).row, SheetRow::Idle);
}

#[test]
fn permission_while_folded_and_dismissed_shows_then_working_row_returns_hidden() {
    let mut s = Sessions::new();
    let mut tray = Tray::default();
    s.apply(&plain("UserPromptSubmit", "a"), Host::ClaudeApp, 1.0);
    tray.dismiss("a", &s);
    tray.folded = true;
    assert!(tray.rows(&s, &[]).is_empty());
    assert_eq!(tray.top(&s, &[]), None);

    s.add_pending("a", "/Users/me/proj", Host::ClaudeApp, 9, 2.0);
    let reqs = [request(9, "a")];
    let rows = tray.rows(&s, &reqs);
    let r = only(&rows);
    assert_eq!(r.kind, RowKind::Permission);
    assert_eq!(r.requests.len(), 1);
    assert_eq!(r.requests[0].text, "Claude wants to run:\nrm -rf build");
    assert_eq!(tray.top(&s, &reqs), Some(RowKind::Permission));
    assert_eq!(anim(tray.top(&s, &reqs)), Anim::Waiting);

    s.remove_pending(9, 100.0);
    assert!(tray.rows(&s, &[]).is_empty(), "folded: the working row stays hidden");
    assert_eq!(tray.count(&s, &[]), 1);
    assert_eq!(tray.top(&s, &[]), Some(RowKind::Working));
}

#[test]
fn escape_removes_the_row_and_a_new_prompt_brings_it_back() {
    let mut s = Sessions::new();
    let tray = Tray::default();
    s.apply(&plain("UserPromptSubmit", "a"), Host::Ghostty, 1.0);
    s.apply(&with_name(bash("a", "sleep 600", "t1"), "PreToolUse"), Host::Ghostty, 2.0);
    assert_eq!(tray.rows(&s, &[]).len(), 1);

    s.apply(&plain("Interrupt", "a"), Host::Ghostty, 3.0);
    assert!(tray.rows(&s, &[]).is_empty());
    assert_eq!(tray.count(&s, &[]), 0);
    assert_eq!(anim(tray.top(&s, &[])), Anim::Idle);

    s.apply(&plain("UserPromptSubmit", "a"), Host::Ghostty, 4.0);
    let rows = tray.rows(&s, &[]);
    assert_eq!((only(&rows).kind, only(&rows).body.as_str()), (RowKind::Working, "Thinking"));
}

#[test]
fn silence_ends_a_row_after_the_quiet_limits() {
    // No tool running: gone after QUIET_AFTER
    let mut s = Sessions::new();
    let tray = Tray::default();
    s.apply(&plain("UserPromptSubmit", "a"), Host::Ghostty, 100.0);
    assert!(!s.settle(100.0 + QUIET_AFTER - 1.0));
    assert_eq!(tray.rows(&s, &[]).len(), 1);
    assert!(s.settle(100.0 + QUIET_AFTER));
    assert!(tray.rows(&s, &[]).is_empty());

    // Tool running: still there after QUIET_AFTER and just before 1800 s, gone at 1800 s
    let mut s = Sessions::new();
    s.apply(&plain("UserPromptSubmit", "b"), Host::Ghostty, 100.0);
    s.apply(&with_name(bash("b", "make", "t1"), "PreToolUse"), Host::Ghostty, 100.0);
    assert!(!s.settle(100.0 + QUIET_AFTER + 1.0));
    assert!(!s.settle(100.0 + TOOL_QUIET_AFTER - 1.0));
    assert_eq!(tray.rows(&s, &[]).len(), 1);
    assert!(s.settle(100.0 + TOOL_QUIET_AFTER));
    assert!(tray.rows(&s, &[]).is_empty());

    // Open permission request: never
    let mut s = Sessions::new();
    s.apply(&plain("UserPromptSubmit", "c"), Host::ClaudeApp, 100.0);
    s.add_pending("c", "/Users/me/proj", Host::ClaudeApp, 1, 100.0);
    let reqs = [request(1, "c")];
    assert!(!s.settle(100.0 + TOOL_QUIET_AFTER * 10.0));
    assert_eq!(only(&tray.rows(&s, &reqs)).kind, RowKind::Permission);
}

#[test]
fn a_failed_tool_ends_the_running_line_and_the_session_keeps_working() {
    let mut s = Sessions::new();
    let tray = Tray::default();
    s.apply(&plain("UserPromptSubmit", "a"), Host::Ghostty, 1.0);
    s.apply(&with_name(bash("a", "cargo build", "t1"), "PreToolUse"), Host::Ghostty, 2.0);
    assert_eq!(only(&tray.rows(&s, &[])).body, "Running `cargo build`");
    s.apply(&with_name(bash("a", "cargo build", "t1"), "PostToolUseFailure"), Host::Ghostty, 3.0);
    let rows = tray.rows(&s, &[]);
    assert_eq!((only(&rows).kind, only(&rows).body.as_str()), (RowKind::Working, "Thinking"));
    assert_eq!(anim(tray.top(&s, &[])), Anim::Working);
}

#[test]
fn failed_and_waiting_sessions_sort_and_the_pet_follows_the_top() {
    let mut s = Sessions::new();
    let tray = Tray::default();
    s.apply(&plain("UserPromptSubmit", "f"), Host::Ghostty, 1.0);
    s.apply(
        &event(json!({ "hook_event_name": "StopFailure", "session_id": "f", "cwd": "/x/failing",
                       "last_assistant_message": "API Error: overloaded" })),
        Host::Ghostty,
        2.0,
    );
    s.apply(&plain("UserPromptSubmit", "q"), Host::Ghostty, 3.0);
    s.apply(
        &event(json!({ "hook_event_name": "Notification", "session_id": "q", "cwd": "/x/asking",
                       "notification_type": "elicitation_dialog", "message": "Which database?" })),
        Host::Ghostty,
        4.0,
    );

    let rows = tray.rows(&s, &[]);
    let order: Vec<_> = rows.iter().map(|r| (r.session.as_str(), r.kind)).collect();
    assert_eq!(order, [("q", RowKind::Question), ("f", RowKind::Failed)]);
    assert_eq!(rows[0].body, "Which database?");
    assert_eq!(rows[1].body, "API Error: overloaded");
    assert_eq!(tray.top(&s, &[]), Some(RowKind::Question));
    assert_eq!(anim(tray.top(&s, &[])), Anim::Waiting);

    s.apply(&plain("UserPromptSubmit", "q"), Host::Ghostty, 5.0);
    let rows = tray.rows(&s, &[]);
    let order: Vec<_> = rows.iter().map(|r| (r.session.as_str(), r.kind)).collect();
    assert_eq!(order, [("f", RowKind::Failed), ("q", RowKind::Working)]);
    assert_eq!(tray.top(&s, &[]), Some(RowKind::Failed));
    assert_eq!(anim(tray.top(&s, &[])), Anim::Failed);
}

#[test]
fn a_session_that_ends_leaves_no_row_and_its_dismissal_is_forgotten() {
    let mut s = Sessions::new();
    let mut tray = Tray::default();
    s.apply(&plain("UserPromptSubmit", "a"), Host::Ghostty, 1.0);
    s.apply(&stop("a", "Finished."), Host::Ghostty, 2.0);
    s.apply(&plain("UserPromptSubmit", "b"), Host::Ghostty, 2.0);
    s.apply(&stop("b", "Also finished."), Host::Ghostty, 3.0);
    tray.dismiss("a", &s);
    assert_eq!(only(&tray.rows(&s, &[])).session, "b");

    s.apply(&plain("SessionEnd", "a"), Host::Ghostty, 4.0);
    s.apply(&plain("SessionEnd", "b"), Host::Ghostty, 4.0);
    tray.forget(&s);
    assert!(tray.rows(&s, &[]).is_empty());
    assert_eq!(tray.top(&s, &[]), None);
    assert_eq!(tray.count(&s, &[]), 0);

    // A new session with the same id is not hidden by the old dismissal
    s.apply(&plain("UserPromptSubmit", "a"), Host::Ghostty, 5.0);
    s.apply(&stop("a", "Again."), Host::Ghostty, 6.0);
    assert_eq!(only(&tray.rows(&s, &[])).kind, RowKind::Done);
    // Ending something unknown, and forgetting twice, is harmless
    s.apply(&plain("SessionEnd", "nobody"), Host::Ghostty, 7.0);
    tray.forget(&s);
    tray.forget(&s);
}

#[test]
fn events_for_unknown_sessions_and_stray_tool_ends_do_not_panic() {
    let mut s = Sessions::new();
    let tray = Tray::default();
    // Interrupt for a session never seen creates nothing
    s.apply(&plain("Interrupt", "ghost"), Host::Ghostty, 1.0);
    assert!(s.list().is_empty());
    // Dismissing or removing things that do not exist
    let mut t2 = Tray::default();
    t2.dismiss("ghost", &s);
    s.remove_pending(404, 2.0);
    assert!(tray.rows(&s, &[]).is_empty());
    // A request whose record the tray was not given still shows a Permission row
    s.add_pending("p", "/x", Host::ClaudeApp, 5, 2.0);
    let rows = tray.rows(&s, &[]);
    assert_eq!(only(&rows).kind, RowKind::Permission);
    assert!(rows[0].requests.is_empty());
    // A tool end with no start, and an empty id, leave a sensible working row
    s.apply(&with_name(bash("w", "ls", ""), "PostToolUse"), Host::Ghostty, 3.0);
    let rows = tray.rows(&s, &[]);
    let w = rows.iter().find(|r| r.session == "w").unwrap();
    assert_eq!((w.kind, w.body.as_str()), (RowKind::Working, "Thinking"));
    s.apply(&with_name(bash("w", "ls", ""), "PreToolUse"), Host::Ghostty, 4.0);
    assert_eq!(tray.rows(&s, &[]).iter().find(|r| r.session == "w").unwrap().body, "Running `ls`");
    s.apply(&with_name(bash("w", "ls", ""), "PostToolUse"), Host::Ghostty, 5.0);
    assert_eq!(tray.rows(&s, &[]).iter().find(|r| r.session == "w").unwrap().body, "Thinking");
}

#[test]
fn a_tool_end_with_an_unknown_id_leaves_the_running_tool_alone() {
    let mut s = Sessions::new();
    let tray = Tray::default();
    s.apply(&plain("UserPromptSubmit", "a"), Host::Ghostty, 1.0);
    s.apply(&with_name(bash("a", "make", "t1"), "PreToolUse"), Host::Ghostty, 2.0);
    s.apply(&with_name(bash("a", "other", "never-started"), "PostToolUse"), Host::Ghostty, 3.0);
    assert_eq!(only(&tray.rows(&s, &[])).body, "Running `make`");
}

#[test]
fn the_same_tool_start_twice_ends_with_one_end() {
    let mut s = Sessions::new();
    let tray = Tray::default();
    s.apply(&plain("UserPromptSubmit", "a"), Host::Ghostty, 1.0);
    s.apply(&with_name(bash("a", "make", "t1"), "PreToolUse"), Host::Ghostty, 2.0);
    s.apply(&with_name(bash("a", "make", "t1"), "PreToolUse"), Host::Ghostty, 2.5);
    s.apply(&with_name(bash("a", "make", "t1"), "PostToolUse"), Host::Ghostty, 3.0);
    assert_eq!(only(&tray.rows(&s, &[])).body, "Thinking");
}

#[test]
fn a_very_long_command_is_cut_and_still_ends_properly() {
    let mut s = Sessions::new();
    let tray = Tray::default();
    s.apply(&plain("UserPromptSubmit", "a"), Host::Ghostty, 1.0);
    let cmd = format!("echo {}", "x".repeat(5000));
    s.apply(&with_name(bash("a", &cmd, "t1"), "PreToolUse"), Host::Ghostty, 2.0);
    let rows = tray.rows(&s, &[]);
    let body = &only(&rows).body;
    assert!(body.chars().count() <= 120, "{}", body.chars().count());
    assert!(body.starts_with("Running `echo xxx"));
    assert!(body.ends_with("…`"), "{body}");
    // Multi-byte text is cut on a character, not a byte
    let wide = format!("echo {}", "é".repeat(5000));
    s.apply(&with_name(bash("a", &wide, "t2"), "PreToolUse"), Host::Ghostty, 3.0);
    let rows = tray.rows(&s, &[]);
    assert!(only(&rows).body.ends_with("…`"));
}

#[test]
fn a_permission_prompt_handed_back_to_the_terminal_shows_a_question_row() {
    let mut s = Sessions::new();
    let tray = Tray::default();
    s.apply(&plain("UserPromptSubmit", "a"), Host::Ghostty, 1.0);
    s.apply(&with_name(bash("a", "rm -rf build", "t1"), "PreToolUse"), Host::Ghostty, 2.0);
    let note = event(json!({
        "hook_event_name": "Notification", "session_id": "a", "cwd": "/Users/me/proj",
        "notification_type": "permission_prompt", "message": "Claude needs your permission to use Bash"
    }));
    s.apply(&note, Host::Ghostty, 3.0);
    let rows = tray.rows(&s, &[]);
    assert_eq!(only(&rows).kind, RowKind::Question);
    assert_eq!(anim(tray.top(&s, &[])), Anim::Waiting);
    // the user answers in the terminal: the tool ends and the row is working again
    s.apply(&with_name(bash("a", "rm -rf build", "t1"), "PostToolUse"), Host::Ghostty, 4.0);
    assert_eq!(only(&tray.rows(&s, &[])).kind, RowKind::Working);
    // with the app's own request open, the prompt changes nothing
    s.add_pending("a", "/Users/me/proj", Host::ClaudeApp, 1, 5.0);
    s.apply(&note, Host::ClaudeApp, 6.0);
    assert_eq!(only(&tray.rows(&s, &[request(1, "a")])).kind, RowKind::Permission);
}

#[test]
fn a_background_agents_tool_event_does_not_turn_a_question_or_done_row_into_working() {
    let mut s = Sessions::new();
    let tray = Tray::default();
    s.apply(&plain("UserPromptSubmit", "q"), Host::Ghostty, 1.0);
    s.apply(&plain("UserPromptSubmit", "d"), Host::Ghostty, 1.0);
    s.apply(&stop("d", "All done."), Host::Ghostty, 2.0);
    let ask = event(json!({
        "hook_event_name": "Notification", "session_id": "q", "cwd": "/Users/me/proj",
        "notification_type": "elicitation_dialog", "message": "Which one?"
    }));
    s.apply(&ask, Host::Ghostty, 2.0);
    for sid in ["q", "d"] {
        let mut v = bash(sid, "ls", "g1");
        v["agent_id"] = json!("agent-7");
        s.apply(&with_name(v.clone(), "PreToolUse"), Host::Ghostty, 3.0);
        s.apply(&with_name(v, "PostToolUse"), Host::Ghostty, 4.0);
    }
    let rows = tray.rows(&s, &[]);
    let kind = |id: &str| rows.iter().find(|r| r.session == id).unwrap().kind;
    assert_eq!((kind("q"), kind("d")), (RowKind::Question, RowKind::Done));
}

#[test]
fn a_row_title_stays_on_one_line() {
    let mut s = Sessions::new();
    let tray = Tray::default();
    s.apply(&plain("UserPromptSubmit", "a"), Host::Ghostty, 1.0);
    s.set_title("a", "Fix the\nbug\twith\rtabs".into());
    assert_eq!(only(&tray.rows(&s, &[])).title, "Fix the bug with tabs");
}
