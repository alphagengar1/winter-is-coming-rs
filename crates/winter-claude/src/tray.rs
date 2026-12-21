//! The tray model: which rows to show for the sessions, in what order.

use std::collections::HashMap;

use crate::hooks::Host;
use crate::pet::Anim;
use crate::permission::PendingRequest;
use crate::present::{permission_card, session_card};
use crate::sessions::{Session, SessionState, Sessions};

/// In order of urgency, most urgent first
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum RowKind {
    Permission,
    Question,
    Failed,
    Done,
    Working,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RowRequest {
    pub id: u64,
    /// "Claude wants to run:\ncargo test"
    pub text: String,
    pub always: bool,
    pub in_terminal: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub session: String,
    pub kind: RowKind,
    /// `Session::name()`
    pub title: String,
    /// Empty for a Permission row
    pub body: String,
    /// Everything Claude said; empty when there is no more than the body
    pub detail: String,
    /// Oldest first; only for Permission
    pub requests: Vec<RowRequest>,
    /// Every kind but Permission
    pub can_reply: bool,
    /// Every kind but Permission
    pub can_dismiss: bool,
    /// `Session::since`: when the session's state last changed (not every event), so a row keeps
    /// its place, and compares equal, while only its working line moves
    pub updated: f64,
}

#[derive(Debug, Default)]
pub struct Tray {
    pub folded: bool,
    /// Session id -> the `seq` it had when dismissed
    dismissed: HashMap<String, u64>,
}

fn kind_of(s: &Session) -> Option<RowKind> {
    match s.state() {
        SessionState::NeedsPermission => Some(RowKind::Permission),
        SessionState::WaitingInput => Some(RowKind::Question),
        SessionState::Error => Some(RowKind::Failed),
        SessionState::Done if s.asks => Some(RowKind::Question),
        SessionState::Done => Some(RowKind::Done),
        SessionState::Working => Some(RowKind::Working),
        SessionState::Quiet => None,
    }
}

fn build(s: &Session, kind: RowKind, requests: &[PendingRequest]) -> Row {
    let mut row = Row {
        session: s.id.clone(),
        kind,
        title: crate::hooks::one_line(s.name()),
        body: String::new(),
        detail: String::new(),
        requests: Vec::new(),
        can_reply: kind != RowKind::Permission,
        can_dismiss: kind != RowKind::Permission,
        updated: s.since,
    };
    match kind {
        RowKind::Permission => {
            row.requests = s
                .pending
                .iter()
                .filter_map(|id| requests.iter().find(|r| r.id == *id))
                .map(|r| RowRequest {
                    id: r.id,
                    text: permission_card(r, s.name()).body,
                    always: r.suggestion.is_some(),
                    in_terminal: s.host != Host::ClaudeApp,
                })
                .collect();
        }
        RowKind::Working => row.body = s.doing().to_string(),
        _ => {
            if let Some(card) = session_card(s) {
                row.body = card.body;
                row.detail = card.detail;
            }
        }
    }
    row
}

impl Tray {
    /// Rows not hidden by a dismissal, with the fold not yet applied, most urgent first,
    /// newest first inside a kind
    fn visible(&self, sessions: &Sessions, requests: &[PendingRequest]) -> Vec<Row> {
        let mut rows: Vec<Row> = sessions
            .list()
            .iter()
            .filter_map(|s| {
                let kind = kind_of(s)?;
                let hidden = kind != RowKind::Permission && self.dismissed.get(&s.id) == Some(&s.seq);
                (!hidden).then(|| build(s, kind, requests))
            })
            .collect();
        // Inside a kind: newest state change first, then by session id, so the order is total and
        // a row holds its place while its kind does not change
        rows.sort_by(|a, b| a.kind.cmp(&b.kind).then(b.updated.total_cmp(&a.updated)).then_with(|| a.session.cmp(&b.session)));
        rows
    }

    /// The rows to draw, most urgent first, newest first inside a kind
    pub fn rows(&self, sessions: &Sessions, requests: &[PendingRequest]) -> Vec<Row> {
        let mut rows = self.visible(sessions, requests);
        if self.folded {
            rows.retain(|r| matches!(r.kind, RowKind::Permission | RowKind::Question));
        }
        rows
    }

    /// How many rows there would be unfolded (the badge number)
    pub fn count(&self, sessions: &Sessions, requests: &[PendingRequest]) -> usize {
        self.visible(sessions, requests).len()
    }

    /// The most urgent kind among them, ignoring the fold (badge colour, pet animation, lights)
    pub fn top(&self, sessions: &Sessions, requests: &[PendingRequest]) -> Option<RowKind> {
        self.visible(sessions, requests).first().map(|r| r.kind)
    }

    /// A row of `kind` exists, ignoring the fold, honouring dismissals
    pub fn has(&self, kind: RowKind, sessions: &Sessions, requests: &[PendingRequest]) -> bool {
        self.visible(sessions, requests).iter().any(|r| r.kind == kind)
    }

    /// Hide `session`'s row until its state changes. No effect on a Permission row.
    pub fn dismiss(&mut self, session: &str, sessions: &Sessions) {
        if let Some(s) = sessions.get(session) {
            if kind_of(s).is_some_and(|k| k != RowKind::Permission) {
                self.dismissed.insert(s.id.clone(), s.seq);
            }
        }
    }

    /// Drop dismissals of sessions that are gone
    pub fn forget(&mut self, sessions: &Sessions) {
        self.dismissed.retain(|id, _| sessions.get(id).is_some());
    }
}

/// The pet's animation for the most urgent row
pub fn anim(top: Option<RowKind>) -> Anim {
    match top {
        Some(RowKind::Permission | RowKind::Question) => Anim::Waiting,
        Some(RowKind::Failed) => Anim::Failed,
        Some(RowKind::Done) => Anim::Review,
        Some(RowKind::Working) => Anim::Working,
        None => Anim::Idle,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hooks::HookInput;
    use RowKind::*;

    fn ev(name: &str, id: &str) -> HookInput {
        HookInput { hook_event_name: name.into(), session_id: id.into(), cwd: "/Users/me/proj".into(), ..Default::default() }
    }

    fn bash(id: &str, cmd: &str, use_id: &str) -> HookInput {
        HookInput {
            tool_name: "Bash".into(),
            tool_input: serde_json::json!({ "command": cmd }),
            tool_use_id: use_id.into(),
            ..ev("PreToolUse", id)
        }
    }

    fn req(id: u64, session: &str) -> PendingRequest {
        PendingRequest {
            id,
            session_id: session.into(),
            cwd: "/Users/me/proj".into(),
            host: Host::ClaudeApp,
            tool: "Bash".into(),
            summary: "cargo test".into(),
            suggestion: Some(serde_json::json!({"type": "addRules"})),
        }
    }

    /// s1 working (t=1), s2 done (t=2), s3 error (t=3), s4 question (t=4), s5 permission (t=5), s6 done (t=6)
    fn six() -> (Sessions, Vec<PendingRequest>) {
        let mut s = Sessions::new();
        s.apply(&ev("UserPromptSubmit", "s1"), Host::Ghostty, 1.0);
        s.apply(&ev("SessionStart", "s2"), Host::Ghostty, 2.0);
        s.apply(&ev("Stop", "s2"), Host::Ghostty, 2.0);
        s.apply(&ev("StopFailure", "s3"), Host::Ghostty, 3.0);
        let mut n = ev("Notification", "s4");
        n.notification_type = "idle_prompt".into();
        n.message = "Claude is waiting for your input".into();
        s.apply(&n, Host::Ghostty, 4.0);
        s.add_pending("s5", "/Users/me/proj", Host::ClaudeApp, 7, 5.0);
        s.apply(&ev("SessionStart", "s6"), Host::Ghostty, 6.0);
        s.apply(&ev("Stop", "s6"), Host::Ghostty, 6.0);
        (s, vec![req(7, "s5")])
    }

    #[test]
    fn rows_hold_their_place_while_the_kind_stays() {
        let mut s = Sessions::new();
        s.apply(&ev("UserPromptSubmit", "a"), Host::Ghostty, 1.0);
        s.apply(&ev("UserPromptSubmit", "b"), Host::Ghostty, 2.0);
        let tray = Tray::default();
        let order = |s: &Sessions| tray.rows(s, &[]).iter().map(|r| r.session.clone()).collect::<Vec<_>>();
        let first = order(&s);
        assert_eq!(first, ["b", "a"]);
        let mut t = 3.0;
        for i in 0..6 {
            for id in ["a", "b"] {
                let use_id = format!("{id}{i}");
                s.apply(&bash(id, "ls", &use_id), Host::Ghostty, t);
                assert_eq!(order(&s), first, "a tool start moves nothing");
                let mut post = bash(id, "ls", &use_id);
                post.hook_event_name = "PostToolUse".into();
                s.apply(&post, Host::Ghostty, t + 0.5);
                assert_eq!(order(&s), first, "a tool end moves nothing");
                t += 1.0;
            }
        }
        // A real state change does move a row: a finishes, then starts again and goes to the top
        s.apply(&ev("Stop", "a"), Host::Ghostty, t);
        assert_eq!(tray.rows(&s, &[]).iter().map(|r| (r.session.as_str(), r.kind)).collect::<Vec<_>>(), [("a", Done), ("b", Working)]);
        s.apply(&ev("UserPromptSubmit", "a"), Host::Ghostty, t + 1.0);
        assert_eq!(order(&s), ["a", "b"]);
    }

    #[test]
    fn equal_times_order_by_session_id() {
        let mut s = Sessions::new();
        s.apply(&ev("UserPromptSubmit", "b"), Host::Ghostty, 1.0);
        s.apply(&ev("UserPromptSubmit", "a"), Host::Ghostty, 1.0);
        let rows = Tray::default().rows(&s, &[]);
        assert_eq!(rows.iter().map(|r| r.session.as_str()).collect::<Vec<_>>(), ["a", "b"]);
    }

    #[test]
    fn dismissed_question_returns_when_it_asks_again() {
        let mut s = Sessions::new();
        let mut ask = ev("Notification", "a");
        ask.notification_type = "idle_prompt".into();
        ask.message = "Which one?".into();
        s.apply(&ev("UserPromptSubmit", "a"), Host::Ghostty, 1.0);
        s.apply(&ask, Host::Ghostty, 2.0);
        let mut tray = Tray::default();
        assert_eq!(tray.rows(&s, &[])[0].kind, Question);
        tray.dismiss("a", &s);
        assert!(tray.rows(&s, &[]).is_empty());
        // Back to work, then a new question: the row is back
        s.apply(&ev("UserPromptSubmit", "a"), Host::Ghostty, 3.0);
        s.apply(&ask, Host::Ghostty, 4.0);
        let rows = tray.rows(&s, &[]);
        assert_eq!((rows.len(), rows[0].kind), (1, Question));
    }

    #[test]
    fn order_is_needs_you_failed_done_working_newest_first() {
        let (s, reqs) = six();
        let tray = Tray::default();
        let rows = tray.rows(&s, &reqs);
        let kinds: Vec<_> = rows.iter().map(|r| (r.session.as_str(), r.kind)).collect();
        assert_eq!(kinds, [("s5", Permission), ("s4", Question), ("s3", Failed), ("s6", Done), ("s2", Done), ("s1", Working)]);
    }

    #[test]
    fn folded_keeps_only_rows_that_need_you() {
        let (s, reqs) = six();
        let tray = Tray { folded: true, ..Default::default() };
        assert_eq!(tray.rows(&s, &reqs).len(), 2);
        assert_eq!(tray.count(&s, &reqs), 6);
        assert_eq!(tray.top(&s, &reqs), Some(RowKind::Permission));
    }

    #[test]
    fn permission_arriving_while_folded_or_dismissed_shows() {
        let mut s = Sessions::new();
        s.apply(&ev("UserPromptSubmit", "s1"), Host::ClaudeApp, 1.0);
        let mut tray = Tray::default();
        tray.dismiss("s1", &s);
        tray.folded = true;
        assert!(tray.rows(&s, &[]).is_empty());
        s.add_pending("s1", "/Users/me/proj", Host::ClaudeApp, 7, 2.0);
        let reqs = [req(7, "s1")];
        let rows = tray.rows(&s, &reqs);
        assert_eq!((rows.len(), rows[0].kind, rows[0].requests.len()), (1, RowKind::Permission, 1));
    }

    #[test]
    fn two_requests_one_answered_keeps_the_row() {
        let mut s = Sessions::new();
        s.add_pending("s1", "/Users/me/proj", Host::ClaudeApp, 7, 1.0);
        s.add_pending("s1", "/Users/me/proj", Host::ClaudeApp, 8, 2.0);
        let tray = Tray::default();
        let mut reqs = vec![req(7, "s1"), req(8, "s1")];
        let ids = |rows: &[Row]| rows[0].requests.iter().map(|r| r.id).collect::<Vec<_>>();
        let rows = tray.rows(&s, &reqs);
        assert_eq!(ids(&rows), [7, 8]);
        s.remove_pending(7, 3.0);
        reqs.remove(0);
        let rows = tray.rows(&s, &reqs);
        assert_eq!(rows[0].kind, RowKind::Permission);
        assert_eq!(ids(&rows), [8]);
    }

    #[test]
    fn dismissed_row_returns_when_the_state_changes() {
        let mut s = Sessions::new();
        s.apply(&ev("SessionStart", "s1"), Host::Ghostty, 1.0);
        s.apply(&ev("Stop", "s1"), Host::Ghostty, 2.0);
        let mut tray = Tray::default();
        assert_eq!(tray.rows(&s, &[]).len(), 1);
        tray.dismiss("s1", &s);
        assert!(tray.rows(&s, &[]).is_empty());
        assert_eq!(tray.top(&s, &[]), None);
        s.apply(&ev("UserPromptSubmit", "s1"), Host::Ghostty, 3.0);
        let rows = tray.rows(&s, &[]);
        assert_eq!((rows.len(), rows[0].kind), (1, RowKind::Working));
    }

    #[test]
    fn permission_rows_cannot_be_dismissed() {
        let mut s = Sessions::new();
        s.add_pending("s1", "/Users/me/proj", Host::ClaudeApp, 7, 1.0);
        let reqs = [req(7, "s1")];
        let mut tray = Tray::default();
        tray.dismiss("s1", &s);
        let rows = tray.rows(&s, &reqs);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].kind, RowKind::Permission);
        assert!(!rows[0].can_dismiss && !rows[0].can_reply);
        assert!(rows[0].requests[0].always && !rows[0].requests[0].in_terminal);
        assert_eq!(rows[0].requests[0].text, "Claude wants to run:\ncargo test");
    }

    #[test]
    fn quiet_sessions_have_no_row() {
        let mut s = Sessions::new();
        s.apply(&ev("UserPromptSubmit", "s1"), Host::Ghostty, 1.0);
        s.apply(&ev("Interrupt", "s1"), Host::Ghostty, 2.0);
        let tray = Tray::default();
        assert!(tray.rows(&s, &[]).is_empty());
        assert_eq!(anim(tray.top(&s, &[])), Anim::Idle);
    }

    #[test]
    fn working_row_says_what_is_running() {
        let mut s = Sessions::new();
        s.apply(&ev("UserPromptSubmit", "s1"), Host::Ghostty, 1.0);
        s.apply(&bash("s1", "cargo test", "t1"), Host::Ghostty, 2.0);
        let rows = Tray::default().rows(&s, &[]);
        assert_eq!(rows[0].body, "Running `cargo test`");
        assert!(rows[0].can_dismiss && rows[0].can_reply);
    }

    #[test]
    fn has_ignores_the_fold_and_honours_dismissals() {
        let (s, reqs) = six();
        let mut tray = Tray { folded: true, ..Default::default() };
        assert!(tray.has(Working, &s, &reqs));
        assert!(tray.has(Permission, &s, &reqs));
        tray.dismiss("s1", &s);
        assert!(!tray.has(Working, &s, &reqs));
        tray.dismiss("s3", &s);
        assert!(!tray.has(Failed, &s, &reqs));
        assert!(tray.has(Done, &s, &reqs));
    }

    #[test]
    fn forget_drops_dismissals_of_gone_sessions() {
        let mut s = Sessions::new();
        s.apply(&ev("SessionStart", "s1"), Host::Ghostty, 1.0);
        s.apply(&ev("Stop", "s1"), Host::Ghostty, 2.0);
        let mut tray = Tray::default();
        tray.dismiss("s1", &s);
        s.apply(&ev("SessionEnd", "s1"), Host::Ghostty, 3.0);
        tray.forget(&s);
        assert!(tray.dismissed.is_empty());
    }

    #[test]
    fn pet_follows_the_most_urgent_row() {
        assert_eq!(anim(Some(RowKind::Question)), Anim::Waiting);
        assert_eq!(anim(Some(RowKind::Done)), Anim::Review);
        assert_eq!(anim(None), Anim::Idle);
    }
}
