//! One entry per Claude Code session, moved along by hook events.

use crate::hooks::{truncate, HookInput, Host};
use crate::present::doing_line;
use crate::summary::{brief, plain_text};

/// Sessions with no event for this long are dropped (seconds)
pub const STALE_AFTER: f64 = 2.0 * 3600.0;
/// A working session with no tool mid-run and no event for this long turns quiet (seconds)
pub const QUIET_AFTER: f64 = 600.0;
/// A working session with a tool mid-run and no event for this long turns quiet (seconds)
pub const TOOL_QUIET_AFTER: f64 = 1800.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionState {
    Working,
    /// Claude waits for a permission answer (see [`Session::pending`])
    NeedsPermission,
    /// Claude asked a question or waits for the next prompt
    WaitingInput,
    Done,
    Error,
    /// Was working, then the user interrupted it or it went silent
    Quiet,
}

impl SessionState {
    pub fn display_name(self) -> &'static str {
        match self {
            SessionState::Working => "working",
            SessionState::NeedsPermission => "needs permission",
            SessionState::WaitingInput => "waiting for you",
            SessionState::Done => "done",
            SessionState::Error => "error",
            SessionState::Quiet => "quiet",
        }
    }
}

/// A tool that started and has not reported its end
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunningTool {
    pub id: String,
    /// The tool's name, as the hook gives it ("Bash", "Read")
    pub name: String,
    pub line: String,
}

#[derive(Clone, Debug)]
pub struct Session {
    pub id: String,
    pub cwd: String,
    pub host: Host,
    /// What the last event said; see [`Session::state`] for what to show
    pub activity: SessionState,
    /// Claude's last message in one line (from `Stop`), the question it asks, or a notification
    pub last_message: String,
    /// A little of what just happened, under `last_message`
    pub context: String,
    /// `last_message` is a question for the user
    pub asks: bool,
    /// Everything Claude said (or asked, with its choices), as plain text for the card's detail
    pub full: String,
    /// The chat's name, when its transcript has one
    pub title: String,
    /// Time of the last event, seconds
    pub updated: f64,
    /// Open permission requests, by server request id
    pub pending: Vec<u64>,
    /// Tools mid-run, oldest first
    pub tools: Vec<RunningTool>,
    /// Goes up every time [`Session::state`] changes
    pub seq: u64,
    /// When `state()` last changed (or the session appeared), seconds. Unlike `updated`, events
    /// that leave the state as it was do not move it, so the tray keeps rows in place by it.
    pub since: f64,
    /// Quiet because no event came for a long time, not because the user interrupted it: a long
    /// silent step looks like this. Cleared by the next change of state.
    pub silent: bool,
}

impl Session {
    /// What the session waits on: an open permission request wins over everything else
    pub fn state(&self) -> SessionState {
        if self.pending.is_empty() { self.activity } else { SessionState::NeedsPermission }
    }

    /// The newest running tool's line, else "Thinking"
    pub fn doing(&self) -> &str {
        self.tools.last().map_or("Thinking", |t| t.line.as_str())
    }

    fn start_tool(&mut self, ev: &HookInput) {
        let line = doing_line(&ev.tool_name, &ev.tool_input);
        match self.tools.iter_mut().find(|t| !ev.tool_use_id.is_empty() && t.id == ev.tool_use_id) {
            Some(t) => {
                t.line = line;
                t.name = ev.tool_name.clone();
            }
            None => self.tools.push(RunningTool { id: ev.tool_use_id.clone(), name: ev.tool_name.clone(), line }),
        }
    }

    /// An unknown id means its start was missed: remove nothing. Only a missing id takes the oldest.
    fn end_tool(&mut self, id: &str) {
        let at = if id.is_empty() { Some(0) } else { self.tools.iter().position(|t| t.id == id) };
        if let Some(at) = at.filter(|a| *a < self.tools.len()) {
            self.tools.remove(at);
        }
    }

    /// The last part of the session's folder
    pub fn folder_name(&self) -> &str {
        folder_name(&self.cwd)
    }

    /// What cards and the menu call the session: the chat's name, else its folder
    pub fn name(&self) -> &str {
        if self.title.is_empty() { self.folder_name() } else { &self.title }
    }
}

pub fn folder_name(cwd: &str) -> &str {
    let t = cwd.trim_end_matches('/');
    match t.rsplit('/').next() {
        Some(n) if !n.is_empty() => n,
        _ => "Claude Code",
    }
}

/// Something the look or the cards should react to, with the session id
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    Done(String),
    Error(String),
    Waiting(String),
    Ended(String),
}

/// Counts for the look and the menu-bar dot
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Summary {
    pub needs_permission: usize,
    pub waiting_input: usize,
    pub working: usize,
    /// Time of the most recent `Done`
    pub last_done: Option<f64>,
}

impl Summary {
    pub fn needs_attention(&self) -> bool {
        self.needs_permission > 0 || self.waiting_input > 0
    }
}

#[derive(Debug, Default)]
pub struct Sessions {
    list: Vec<Session>,
    last_done: Option<f64>,
}

/// Every question of an `AskUserQuestion` call with its numbered choices, as plain text
fn question_detail(input: &serde_json::Value) -> String {
    let mut out = Vec::new();
    for q in input.get("questions").and_then(|q| q.as_array()).into_iter().flatten() {
        if let Some(t) = q.get("question").and_then(|t| t.as_str()) {
            if !out.is_empty() {
                out.push(String::new());
            }
            out.push(t.trim().to_string());
        }
        for (i, o) in q.get("options").and_then(|o| o.as_array()).into_iter().flatten().enumerate() {
            let label = o.get("label").and_then(|l| l.as_str()).unwrap_or("").trim();
            let desc = o.get("description").and_then(|l| l.as_str()).unwrap_or("").trim();
            out.push(if desc.is_empty() { format!("{}. {label}", i + 1) } else { format!("{}. {label}: {desc}", i + 1) });
        }
    }
    out.join("\n")
}

/// The first question of an `AskUserQuestion` call
fn question(input: &serde_json::Value) -> Option<String> {
    let q = input.get("questions")?.get(0)?.get("question")?.as_str()?.trim();
    (!q.is_empty()).then(|| truncate(q, 160))
}

/// The session waits on the user, with `ev.message` as what it says
fn waiting(s: &mut Session, ev: &HookInput, id: String) -> Option<Change> {
    s.activity = SessionState::WaitingInput;
    if !ev.message.is_empty() {
        s.last_message = first_line(&ev.message);
        s.context.clear();
        s.full = plain_text(&ev.message);
    }
    s.asks = true;
    Some(Change::Waiting(id))
}

fn first_line(s: &str) -> String {
    truncate(s.trim().lines().next().unwrap_or(""), 160)
}

impl Sessions {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn list(&self) -> &[Session] {
        &self.list
    }

    pub fn get(&self, id: &str) -> Option<&Session> {
        self.list.iter().find(|s| s.id == id)
    }

    fn entry(&mut self, id: &str, now: f64) -> &mut Session {
        if let Some(i) = self.list.iter().position(|s| s.id == id) {
            return &mut self.list[i];
        }
        self.list.push(Session {
            id: id.to_string(),
            cwd: String::new(),
            host: Host::Unknown,
            activity: SessionState::Working,
            last_message: String::new(),
            context: String::new(),
            asks: false,
            full: String::new(),
            title: String::new(),
            updated: now,
            pending: Vec::new(),
            tools: Vec::new(),
            seq: 1,
            since: now,
            silent: false,
        });
        self.list.last_mut().expect("just pushed")
    }

    /// Apply one hook event. Returns what the look and the cards should react to.
    pub fn apply(&mut self, ev: &HookInput, host: Host, now: f64) -> Option<Change> {
        let id = ev.session_id.clone();
        if ev.hook_event_name == "SessionEnd" {
            self.list.retain(|s| s.id != id);
            return Some(Change::Ended(id));
        }
        if ev.hook_event_name == "Interrupt" && self.get(&id).is_none() {
            return None;
        }
        // An event from a subagent only keeps the tool list; it never moves the session's state
        if !ev.agent_id.is_empty() {
            if let Some(s) = self.list.iter_mut().find(|s| s.id == id) {
                s.updated = now;
                match ev.hook_event_name.as_str() {
                    "PreToolUse" => s.start_tool(ev),
                    "PostToolUse" | "PostToolUseFailure" => s.end_tool(&ev.tool_use_id),
                    _ => {}
                }
            }
            return None;
        }
        let before = self.get(&id).map(Session::state);
        let change = self.apply_inner(ev, host, now);
        if let Some(s) = self.list.iter_mut().find(|s| s.id == id) {
            // Only a state change moves `seq` and `since`: new text in the same state does not
            if before.is_some_and(|b| b != s.state()) {
                s.seq += 1;
                s.since = now;
                s.silent = false;
            }
        }
        change
    }

    fn apply_inner(&mut self, ev: &HookInput, host: Host, now: f64) -> Option<Change> {
        let id = ev.session_id.clone();
        let s = self.entry(&id, now);
        s.updated = now;
        if !ev.cwd.is_empty() {
            s.cwd = ev.cwd.clone();
        }
        if host != Host::Unknown {
            s.host = host;
        }
        match ev.hook_event_name.as_str() {
            // A question for the user goes back to Claude Code to ask; the card shows the question
            "PermissionRequest" if ev.tool_name == "AskUserQuestion" => {
                s.activity = SessionState::WaitingInput;
                s.last_message = question(&ev.tool_input).unwrap_or_else(|| "Claude has a question for you.".into());
                s.context = "Answer it in the session.".into();
                s.full = question_detail(&ev.tool_input);
                s.asks = true;
                Some(Change::Waiting(id))
            }
            "PermissionRequest" if ev.tool_name == "ExitPlanMode" => {
                s.activity = SessionState::WaitingInput;
                s.last_message = "A plan is ready for you to review.".into();
                s.context.clear();
                s.full = ev.tool_input.get("plan").and_then(|p| p.as_str()).map(plain_text).unwrap_or_default();
                s.asks = true;
                Some(Change::Waiting(id))
            }
            "PreToolUse" => {
                // A tool starting does not take a session out of waiting on the user
                if s.activity != SessionState::WaitingInput {
                    s.activity = SessionState::Working;
                }
                s.start_tool(ev);
                None
            }
            "PostToolUse" | "PostToolUseFailure" => {
                s.activity = SessionState::Working;
                s.end_tool(&ev.tool_use_id);
                None
            }
            "Interrupt" => {
                s.tools.clear();
                s.pending.clear();
                s.activity = SessionState::Quiet;
                None
            }
            "UserPromptSubmit" => {
                s.activity = SessionState::Working;
                s.tools.clear();
                None
            }
            "SessionStart" | "PermissionRequest" => {
                s.activity = SessionState::Working;
                None
            }
            "Notification" => match ev.notification_type.as_str() {
                // Claude Code says it is idle a minute after it finished: the done card already shows that
                "idle_prompt" if matches!(s.activity, SessionState::Done | SessionState::WaitingInput | SessionState::Error | SessionState::Quiet) => None,
                // A permission prompt with no open request of ours was handed back to the terminal
                "idle_prompt" | "elicitation_dialog" | "elicitation_url_dialog" => {
                    waiting(s, ev, id)
                }
                "permission_prompt" if s.pending.is_empty() => waiting(s, ev, id),
                _ => None,
            },
            "Stop" => {
                s.activity = SessionState::Done;
                s.pending.clear();
                s.tools.clear();
                let b = brief(&ev.last_assistant_message);
                s.full = plain_text(&ev.last_assistant_message);
                s.last_message = b.headline;
                s.context = b.context;
                s.asks = b.question;
                self.last_done = Some(now);
                Some(Change::Done(id))
            }
            "StopFailure" => {
                s.activity = SessionState::Error;
                s.pending.clear();
                s.tools.clear();
                // For StopFailure this field holds the API error text
                if !ev.last_assistant_message.is_empty() {
                    s.last_message = first_line(&ev.last_assistant_message);
                }
                s.context.clear();
                s.full = plain_text(&ev.last_assistant_message);
                s.asks = false;
                Some(Change::Error(id))
            }
            _ => None,
        }
    }

    /// Name the chat `id` (from its transcript)
    pub fn set_title(&mut self, id: &str, title: String) {
        if let Some(s) = self.list.iter_mut().find(|s| s.id == id) {
            s.title = title;
        }
    }

    /// A permission request opened for `session` (creates the entry if the session is new)
    pub fn add_pending(&mut self, session: &str, cwd: &str, host: Host, id: u64, now: f64) {
        let s = self.entry(session, now);
        let before = s.state();
        s.updated = now;
        if !cwd.is_empty() {
            s.cwd = cwd.to_string();
        }
        if host != Host::Unknown {
            s.host = host;
        }
        if !s.pending.contains(&id) {
            s.pending.push(id);
        }
        if s.state() != before {
            s.seq += 1;
            s.since = now;
        }
    }

    /// A permission request ended (answered, given up, or answered in Claude Code) at `now`. The
    /// session counts as active again, so a request left open a long time does not make it go quiet
    /// on the next `settle`.
    pub fn remove_pending(&mut self, id: u64, now: f64) {
        for s in &mut self.list {
            if !s.pending.contains(&id) {
                continue;
            }
            let before = s.state();
            s.pending.retain(|p| *p != id);
            s.updated = now;
            if s.state() != before {
                s.seq += 1;
                s.since = now;
            }
        }
    }

    /// The user denied a request for tool `tool`: it will not run, so forget the newest running
    /// tool with that name (a permission request carries no tool-use id). Another tool started
    /// since, by a parallel call or a background agent, stays. No match drops nothing. Like a tool
    /// end, this does not touch `seq`, which only follows `state()`.
    pub fn drop_denied_tool(&mut self, session: &str, tool: &str) {
        if let Some(s) = self.list.iter_mut().find(|s| s.id == session) {
            if let Some(at) = s.tools.iter().rposition(|t| t.name == tool) {
                s.tools.remove(at);
            }
        }
    }

    /// Turn working sessions that went silent into Quiet. True when any changed.
    pub fn settle(&mut self, now: f64) -> bool {
        let mut changed = false;
        for s in &mut self.list {
            if s.state() != SessionState::Working {
                continue;
            }
            let silent = now - s.updated;
            if (s.tools.is_empty() && silent >= QUIET_AFTER) || silent >= TOOL_QUIET_AFTER {
                s.tools.clear();
                s.activity = SessionState::Quiet;
                s.seq += 1;
                s.since = now;
                s.silent = true;
                changed = true;
            }
        }
        changed
    }

    /// Drop sessions with no event for [`STALE_AFTER`] and no open request
    pub fn prune(&mut self, now: f64) {
        self.list.retain(|s| !s.pending.is_empty() || now - s.updated < STALE_AFTER);
    }

    pub fn summary(&self) -> Summary {
        let mut out = Summary { last_done: self.last_done, ..Summary::default() };
        for s in &self.list {
            match s.state() {
                SessionState::NeedsPermission => out.needs_permission += 1,
                SessionState::WaitingInput => out.waiting_input += 1,
                SessionState::Working => out.working += 1,
                _ => {}
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(name: &str, id: &str) -> HookInput {
        HookInput { hook_event_name: name.into(), session_id: id.into(), cwd: "/Users/me/proj".into(), ..Default::default() }
    }

    #[test]
    fn question_detail_lists_the_choices() {
        let v: serde_json::Value = serde_json::from_str(
            r#"{"questions":[{"question":"Which DB?","options":[{"label":"SQLite","description":"simple"},{"label":"Postgres"}]}]}"#,
        )
        .unwrap();
        assert_eq!(question_detail(&v), "Which DB?\n1. SQLite: simple\n2. Postgres");
    }

    #[test]
    fn start_then_stop_is_done() {
        let mut s = Sessions::new();
        assert_eq!(s.apply(&ev("SessionStart", "a"), Host::Ghostty, 1.0), None);
        assert_eq!(s.get("a").unwrap().state(), SessionState::Working);
        let mut stop = ev("Stop", "a");
        stop.last_assistant_message = "All tests pass.\nDetails below".into();
        assert_eq!(s.apply(&stop, Host::Unknown, 2.0), Some(Change::Done("a".into())));
        let a = s.get("a").unwrap();
        assert_eq!(a.state(), SessionState::Done);
        assert_eq!(a.last_message, "All tests pass.");
        assert_eq!(a.host, Host::Ghostty, "an unknown host does not overwrite a known one");
        assert_eq!(a.folder_name(), "proj");
        assert_eq!(s.summary().last_done, Some(2.0));
    }

    #[test]
    fn permission_then_post_tool_use_keeps_pending() {
        let mut s = Sessions::new();
        s.add_pending("a", "/p", Host::ClaudeApp, 7, 1.0);
        s.add_pending("a", "/p", Host::ClaudeApp, 8, 1.0);
        s.apply(&ev("PostToolUse", "a"), Host::ClaudeApp, 2.0);
        assert_eq!(s.get("a").unwrap().state(), SessionState::NeedsPermission);
        s.remove_pending(7, 3.0);
        assert_eq!(s.get("a").unwrap().state(), SessionState::NeedsPermission);
        s.remove_pending(8, 3.0);
        assert_eq!(s.get("a").unwrap().state(), SessionState::Working);
    }

    #[test]
    fn idle_prompt_notification_is_waiting() {
        let mut s = Sessions::new();
        let mut n = ev("Notification", "a");
        n.notification_type = "idle_prompt".into();
        n.message = "Claude is waiting for your input".into();
        assert_eq!(s.apply(&n, Host::Unknown, 1.0), Some(Change::Waiting("a".into())));
        assert_eq!(s.get("a").unwrap().state(), SessionState::WaitingInput);
    }

    #[test]
    fn permission_prompt_without_an_open_request_waits_on_the_user() {
        let mut s = Sessions::new();
        s.apply(&ev("UserPromptSubmit", "a"), Host::Unknown, 0.0);
        let mut p = ev("Notification", "a");
        p.notification_type = "permission_prompt".into();
        p.message = "Claude needs your permission to use Bash".into();
        assert_eq!(s.apply(&p, Host::Unknown, 1.0), Some(Change::Waiting("a".into())));
        assert_eq!(s.get("a").unwrap().state(), SessionState::WaitingInput);
        // with an open request the app's own row wins
        s.apply(&ev("UserPromptSubmit", "b"), Host::Unknown, 0.0);
        s.add_pending("b", "/p", Host::Unknown, 1, 0.0);
        let mut p = ev("Notification", "b");
        p.notification_type = "permission_prompt".into();
        assert_eq!(s.apply(&p, Host::Unknown, 1.0), None);
        assert_eq!(s.get("b").unwrap().activity, SessionState::Working);
    }

    #[test]
    fn agent_events_move_tools_but_never_the_state() {
        let mut s = Sessions::new();
        s.apply(&ev("UserPromptSubmit", "a"), Host::Unknown, 0.0);
        let mut n = ev("Notification", "a");
        n.notification_type = "elicitation_dialog".into();
        s.apply(&n, Host::Unknown, 1.0);
        let seq = s.get("a").unwrap().seq;
        let mut pre = tool("PreToolUse", "a", "Bash", serde_json::json!({"command":"ls"}), "g1");
        pre.agent_id = "agent-1".into();
        s.apply(&pre, Host::Unknown, 2.0);
        assert_eq!(s.get("a").unwrap().state(), SessionState::WaitingInput);
        assert_eq!(s.get("a").unwrap().doing(), "Running `ls`");
        let mut post = tool("PostToolUse", "a", "Bash", serde_json::json!({}), "g1");
        post.agent_id = "agent-1".into();
        s.apply(&post, Host::Unknown, 3.0);
        assert_eq!(s.get("a").unwrap().state(), SessionState::WaitingInput);
        assert_eq!(s.get("a").unwrap().doing(), "Thinking");
        assert_eq!(s.get("a").unwrap().seq, seq);
        // an unknown session is not created by an agent event
        let mut pre = tool("PreToolUse", "zz", "Bash", serde_json::json!({}), "g1");
        pre.agent_id = "agent-1".into();
        s.apply(&pre, Host::Unknown, 3.0);
        assert!(s.get("zz").is_none());
    }

    #[test]
    fn pre_tool_use_keeps_a_waiting_session_waiting_but_post_tool_use_does_not() {
        let mut s = Sessions::new();
        let mut n = ev("Notification", "a");
        n.notification_type = "elicitation_dialog".into();
        s.apply(&n, Host::Unknown, 0.0);
        s.apply(&tool("PreToolUse", "a", "Bash", serde_json::json!({"command":"ls"}), "t1"), Host::Unknown, 1.0);
        assert_eq!(s.get("a").unwrap().state(), SessionState::WaitingInput);
        s.apply(&tool("PostToolUse", "a", "Bash", serde_json::json!({}), "t1"), Host::Unknown, 2.0);
        assert_eq!(s.get("a").unwrap().state(), SessionState::Working);
    }

    #[test]
    fn deny_drops_the_denied_tool_not_a_later_one() {
        let mut s = Sessions::new();
        s.apply(&tool("PreToolUse", "a", "Bash", serde_json::json!({"command":"rm x"}), "t1"), Host::Unknown, 0.0);
        s.add_pending("a", "/p", Host::Unknown, 7, 0.0);
        // A parallel call or a background agent starts a Read while the request waits
        s.apply(&tool("PreToolUse", "a", "Read", serde_json::json!({"file_path":"a.rs"}), "t2"), Host::Unknown, 0.0);
        s.remove_pending(7, 1.0);
        let seq = s.get("a").unwrap().seq;
        s.drop_denied_tool("a", "Bash");
        let a = s.get("a").unwrap();
        assert_eq!(a.tools.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["t2"]);
        assert_eq!(a.doing(), "Reading a.rs");
        assert_eq!(a.seq, seq, "seq follows state(), as for a tool end");
        // The Read ends normally and finds its own entry
        s.apply(&tool("PostToolUse", "a", "Read", serde_json::json!({}), "t2"), Host::Unknown, 2.0);
        assert_eq!(s.get("a").unwrap().doing(), "Thinking");
    }

    #[test]
    fn deny_with_no_matching_tool_drops_nothing() {
        let mut s = Sessions::new();
        s.apply(&tool("PreToolUse", "a", "Read", serde_json::json!({"file_path":"a.rs"}), "t1"), Host::Unknown, 0.0);
        s.drop_denied_tool("a", "Bash");
        s.drop_denied_tool("nobody", "Read");
        assert_eq!(s.get("a").unwrap().doing(), "Reading a.rs");
        // Two Bash calls: the newer one goes
        s.apply(&tool("PreToolUse", "a", "Bash", serde_json::json!({"command":"ls"}), "t2"), Host::Unknown, 0.0);
        s.apply(&tool("PreToolUse", "a", "Bash", serde_json::json!({"command":"rm x"}), "t3"), Host::Unknown, 0.0);
        s.drop_denied_tool("a", "Bash");
        assert_eq!(s.get("a").unwrap().tools.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["t1", "t2"]);
    }

    #[test]
    fn session_end_removes() {
        let mut s = Sessions::new();
        s.apply(&ev("SessionStart", "a"), Host::Unknown, 1.0);
        assert_eq!(s.apply(&ev("SessionEnd", "a"), Host::Unknown, 2.0), Some(Change::Ended("a".into())));
        assert!(s.get("a").is_none());
    }

    #[test]
    fn stop_clears_pending() {
        let mut s = Sessions::new();
        s.add_pending("a", "/p", Host::Unknown, 3, 1.0);
        s.apply(&ev("Stop", "a"), Host::Unknown, 2.0);
        assert!(s.get("a").unwrap().pending.is_empty());
    }

    #[test]
    fn prune_after_two_hours() {
        let mut s = Sessions::new();
        s.apply(&ev("SessionStart", "a"), Host::Unknown, 0.0);
        s.add_pending("b", "/p", Host::Unknown, 1, 0.0);
        s.prune(STALE_AFTER - 1.0);
        assert_eq!(s.list().len(), 2);
        s.prune(STALE_AFTER + 1.0);
        assert_eq!(s.list().len(), 1, "a session with an open request stays");
        assert!(s.get("b").is_some());
    }

    #[test]
    fn summary_counts() {
        let mut s = Sessions::new();
        s.apply(&ev("SessionStart", "a"), Host::Unknown, 0.0);
        s.add_pending("b", "/p", Host::Unknown, 1, 0.0);
        let mut n = ev("Notification", "c");
        n.notification_type = "idle_prompt".into();
        s.apply(&n, Host::Unknown, 0.0);
        let sum = s.summary();
        assert_eq!((sum.working, sum.needs_permission, sum.waiting_input), (1, 1, 1));
        assert!(sum.needs_attention());
    }

    #[test]
    fn folder_names() {
        assert_eq!(folder_name("/a/b/"), "b");
        assert_eq!(folder_name(""), "Claude Code");
    }

    fn tool(name: &str, id: &str, tool: &str, input: serde_json::Value, use_id: &str) -> HookInput {
        HookInput { tool_name: tool.into(), tool_input: input, tool_use_id: use_id.into(), ..ev(name, id) }
    }

    #[test]
    fn pre_tool_use_shows_what_is_running() {
        let mut s = Sessions::new();
        s.apply(&ev("UserPromptSubmit", "s1"), Host::Ghostty, 0.0);
        s.apply(&tool("PreToolUse", "s1", "Bash", serde_json::json!({"command":"cargo test"}), "t1"), Host::Ghostty, 0.0);
        assert_eq!(s.get("s1").unwrap().doing(), "Running `cargo test`");
        s.apply(&tool("PostToolUse", "s1", "Bash", serde_json::json!({}), "t1"), Host::Ghostty, 0.0);
        assert_eq!(s.get("s1").unwrap().doing(), "Thinking");
    }

    #[test]
    fn parallel_tools_pair_by_id() {
        let mut s = Sessions::new();
        s.apply(&tool("PreToolUse", "s1", "Read", serde_json::json!({"file_path":"a.rs"}), "t1"), Host::Ghostty, 0.0);
        s.apply(&tool("PreToolUse", "s1", "Read", serde_json::json!({"file_path":"b.rs"}), "t2"), Host::Ghostty, 0.0);
        s.apply(&tool("PostToolUse", "s1", "Read", serde_json::json!({}), "t2"), Host::Ghostty, 0.0);
        assert_eq!(s.get("s1").unwrap().doing(), "Reading a.rs");
    }

    #[test]
    fn interrupt_clears_running_tools_and_goes_quiet() {
        let mut s = Sessions::new();
        s.apply(&ev("UserPromptSubmit", "s1"), Host::Ghostty, 0.0);
        s.apply(&tool("PreToolUse", "s1", "Bash", serde_json::json!({"command":"sleep 99"}), "t1"), Host::Ghostty, 0.0);
        s.add_pending("s1", "/p", Host::Ghostty, 4, 0.0);
        assert_eq!(s.apply(&ev("Interrupt", "s1"), Host::Ghostty, 0.0), None);
        let x = s.get("s1").unwrap();
        assert_eq!(x.state(), SessionState::Quiet);
        assert!(x.tools.is_empty());
        assert_eq!(s.summary().working, 0);
        // the next prompt brings it back
        s.apply(&ev("UserPromptSubmit", "s1"), Host::Ghostty, 0.0);
        assert_eq!(s.get("s1").unwrap().state(), SessionState::Working);
    }

    #[test]
    fn interrupt_on_unknown_session_creates_nothing() {
        let mut s = Sessions::new();
        assert_eq!(s.apply(&ev("Interrupt", "zz"), Host::Unknown, 0.0), None);
        assert!(s.get("zz").is_none());
    }

    #[test]
    fn answering_a_long_open_request_keeps_the_session_working() {
        let mut s = Sessions::new();
        s.apply(&ev("UserPromptSubmit", "a"), Host::Ghostty, 0.0);
        s.add_pending("a", "/p", Host::Ghostty, 7, 1.0);
        let answered = 1.0 + QUIET_AFTER + 60.0;
        s.remove_pending(7, answered);
        assert_eq!(s.get("a").unwrap().state(), SessionState::Working);
        assert!(!s.settle(answered), "just answered: not quiet");
        assert_eq!(s.get("a").unwrap().state(), SessionState::Working);
    }

    #[test]
    fn silent_working_session_goes_quiet_after_ten_minutes() {
        let mut s = Sessions::new();
        s.apply(&ev("UserPromptSubmit", "s1"), Host::Ghostty, 0.0);
        assert!(!s.settle(QUIET_AFTER - 1.0));
        assert!(s.settle(QUIET_AFTER));
        assert_eq!(s.get("s1").unwrap().state(), SessionState::Quiet);
        assert!(!s.settle(10_000.0), "already quiet: nothing changes");
    }

    #[test]
    fn tool_mid_run_goes_quiet_after_thirty_minutes() {
        let mut s = Sessions::new();
        s.apply(&ev("UserPromptSubmit", "s1"), Host::Ghostty, 0.0);
        s.apply(&tool("PreToolUse", "s1", "Bash", serde_json::json!({"command":"make"}), "t1"), Host::Ghostty, 1.0);
        assert!(!s.settle(1700.0));
        assert!(s.settle(1801.0));
        assert!(s.get("s1").unwrap().tools.is_empty());
        assert_eq!(s.get("s1").unwrap().state(), SessionState::Quiet);
    }

    #[test]
    fn settle_leaves_open_permission_requests_alone() {
        let mut s = Sessions::new();
        s.apply(&ev("UserPromptSubmit", "s1"), Host::Ghostty, 0.0);
        s.add_pending("s1", "/p", Host::Ghostty, 1, 0.0);
        assert!(!s.settle(100_000.0));
        assert_eq!(s.get("s1").unwrap().state(), SessionState::NeedsPermission);
    }

    #[test]
    fn seq_moves_only_when_the_state_changes() {
        let mut s = Sessions::new();
        s.apply(&ev("UserPromptSubmit", "s1"), Host::Ghostty, 0.0);
        let a = s.get("s1").unwrap().seq;
        assert_eq!(a, 1);
        s.apply(&tool("PostToolUse", "s1", "Bash", serde_json::json!({}), "t1"), Host::Ghostty, 0.0);
        assert_eq!(s.get("s1").unwrap().seq, a);
        s.apply(&ev("Stop", "s1"), Host::Ghostty, 0.0);
        assert_eq!(s.get("s1").unwrap().seq, a + 1);
        s.add_pending("s1", "/p", Host::Ghostty, 9, 0.0);
        assert_eq!(s.get("s1").unwrap().seq, a + 2);
        s.remove_pending(9, 0.0);
        assert_eq!(s.get("s1").unwrap().seq, a + 3);
    }

    #[test]
    fn post_tool_use_failure_ends_the_tool() {
        let mut s = Sessions::new();
        s.apply(&tool("PreToolUse", "s1", "Bash", serde_json::json!({"command":"false"}), "t1"), Host::Ghostty, 0.0);
        s.apply(&tool("PostToolUseFailure", "s1", "Bash", serde_json::json!({}), "t1"), Host::Ghostty, 0.0);
        let x = s.get("s1").unwrap();
        assert_eq!(x.doing(), "Thinking");
        assert_eq!(x.state(), SessionState::Working);
    }

    #[test]
    fn quiet_session_still_finishes_and_ignores_idle_prompt() {
        let mut s = Sessions::new();
        s.apply(&ev("UserPromptSubmit", "s1"), Host::Ghostty, 0.0);
        s.apply(&ev("Interrupt", "s1"), Host::Ghostty, 0.0);
        let mut n = ev("Notification", "s1");
        n.notification_type = "idle_prompt".into();
        assert_eq!(s.apply(&n, Host::Ghostty, 1.0), None);
        assert_eq!(s.get("s1").unwrap().state(), SessionState::Quiet);
        assert_eq!(s.apply(&ev("Stop", "s1"), Host::Ghostty, 2.0), Some(Change::Done("s1".into())));
    }

    #[test]
    fn post_tool_use_with_empty_id_removes_the_oldest_and_unknown_id_nothing() {
        let mut s = Sessions::new();
        s.apply(&tool("PreToolUse", "s1", "Read", serde_json::json!({"file_path":"a.rs"}), "t1"), Host::Ghostty, 0.0);
        s.apply(&tool("PreToolUse", "s1", "Read", serde_json::json!({"file_path":"b.rs"}), "t2"), Host::Ghostty, 0.0);
        s.apply(&tool("PostToolUse", "s1", "Read", serde_json::json!({}), "nope"), Host::Ghostty, 0.0);
        assert_eq!(s.get("s1").unwrap().tools.len(), 2);
        s.apply(&tool("PostToolUse", "s1", "Read", serde_json::json!({}), ""), Host::Ghostty, 0.0);
        let x = s.get("s1").unwrap();
        assert_eq!(x.tools.len(), 1);
        assert_eq!(x.doing(), "Reading b.rs");
    }

    #[test]
    fn same_tool_start_twice_keeps_one_entry() {
        let mut s = Sessions::new();
        s.apply(&tool("PreToolUse", "s1", "Read", serde_json::json!({"file_path":"a.rs"}), "t1"), Host::Ghostty, 0.0);
        s.apply(&tool("PreToolUse", "s1", "Read", serde_json::json!({"file_path":"b.rs"}), "t1"), Host::Ghostty, 0.0);
        assert_eq!(s.get("s1").unwrap().tools.len(), 1);
        assert_eq!(s.get("s1").unwrap().doing(), "Reading b.rs");
    }

    #[test]
    fn settle_at_exactly_the_tool_limit() {
        let mut s = Sessions::new();
        s.apply(&tool("PreToolUse", "s1", "Bash", serde_json::json!({"command":"make"}), "t1"), Host::Ghostty, 0.0);
        assert!(!s.settle(TOOL_QUIET_AFTER - 0.5));
        assert!(s.settle(TOOL_QUIET_AFTER));
        assert_eq!(s.get("s1").unwrap().state(), SessionState::Quiet);
    }
}
