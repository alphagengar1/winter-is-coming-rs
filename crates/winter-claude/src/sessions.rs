//! One entry per Claude Code session, moved along by hook events.

use crate::hooks::{truncate, HookInput, Host};
use crate::summary::{brief, plain_text};

/// Sessions with no event for this long are dropped (seconds)
pub const STALE_AFTER: f64 = 2.0 * 3600.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionState {
    Working,
    /// Claude waits for a permission answer (see [`Session::pending`])
    NeedsPermission,
    /// Claude asked a question or waits for the next prompt
    WaitingInput,
    Done,
    Error,
}

impl SessionState {
    pub fn display_name(self) -> &'static str {
        match self {
            SessionState::Working => "working",
            SessionState::NeedsPermission => "needs permission",
            SessionState::WaitingInput => "waiting for you",
            SessionState::Done => "done",
            SessionState::Error => "error",
        }
    }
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
}

impl Session {
    /// What the session waits on: an open permission request wins over everything else
    pub fn state(&self) -> SessionState {
        if self.pending.is_empty() { self.activity } else { SessionState::NeedsPermission }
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
            "SessionStart" | "UserPromptSubmit" | "PostToolUse" | "PermissionRequest" => {
                s.activity = SessionState::Working;
                None
            }
            "Notification" => match ev.notification_type.as_str() {
                // Claude Code says it is idle a minute after it finished: the done card already shows that
                "idle_prompt" if matches!(s.activity, SessionState::Done | SessionState::WaitingInput | SessionState::Error) => None,
                "idle_prompt" | "elicitation_dialog" | "elicitation_url_dialog" => {
                    s.activity = SessionState::WaitingInput;
                    if !ev.message.is_empty() {
                        s.last_message = first_line(&ev.message);
                        s.context.clear();
                        s.full = plain_text(&ev.message);
                    }
                    s.asks = true;
                    Some(Change::Waiting(id))
                }
                _ => None,
            },
            "Stop" => {
                s.activity = SessionState::Done;
                s.pending.clear();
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
    }

    /// A permission request ended (answered, given up, or answered in Claude Code)
    pub fn remove_pending(&mut self, id: u64) {
        for s in &mut self.list {
            s.pending.retain(|p| *p != id);
        }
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
        s.remove_pending(7);
        assert_eq!(s.get("a").unwrap().state(), SessionState::NeedsPermission);
        s.remove_pending(8);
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
        let mut p = ev("Notification", "a");
        p.notification_type = "permission_prompt".into();
        assert_eq!(s.apply(&p, Host::Unknown, 2.0), None);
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
}
