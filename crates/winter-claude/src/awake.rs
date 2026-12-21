//! When to keep the Mac awake for sessions the user chose. The app holds off idle sleep while
//! [`hold`] is true and lets go as soon as it is false; nothing here touches the system.

use crate::sessions::{Session, SessionState, Sessions};

/// A chosen session that waits on the user (a permission request or a question) keeps the Mac
/// awake this long (seconds), then the hold is dropped: nothing runs until the user answers.
pub const WAIT_HOLD: f64 = 600.0;

/// Whether session `s`, chosen to keep the Mac awake, still needs it at `now`.
///
/// Working holds. So does a session that turned Quiet by going silent: no hook event for a while
/// is what a long step (a build, a test run) looks like, and letting the Mac sleep in the middle
/// of one is the thing this is for. A session that died without saying so looks the same; it
/// stops holding when it is pruned as stale. Quiet after an interrupt does not hold: the user
/// stopped it. Waiting on the user holds for [`WAIT_HOLD`]. Done and Error do not hold.
pub fn holds(s: &Session, now: f64) -> bool {
    match s.state() {
        SessionState::Working => true,
        SessionState::Quiet => s.silent,
        SessionState::NeedsPermission | SessionState::WaitingInput => now - s.since < WAIT_HOLD,
        SessionState::Done | SessionState::Error => false,
    }
}

/// Whether any chosen session needs the Mac awake at `now`. A chosen id with no session (it
/// ended or went stale) holds nothing.
pub fn hold<'a>(sessions: &Sessions, chosen: impl IntoIterator<Item = &'a String>, now: f64) -> bool {
    chosen.into_iter().any(|id| sessions.get(id).is_some_and(|s| holds(s, now)))
}

/// Whether to keep the Mac awake with the lid closed too: only while it is held awake anyway
/// (`hold`) and it runs on the power adapter. On battery a closed lid sleeps as usual, so a Mac
/// shut in a bag never stays on.
pub fn lid_hold(hold: bool, on_battery: bool) -> bool {
    hold && !on_battery
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hooks::{HookInput, Host};
    use crate::sessions::{QUIET_AFTER, STALE_AFTER};

    fn ev(name: &str, id: &str) -> HookInput {
        HookInput { hook_event_name: name.into(), session_id: id.into(), cwd: "/Users/me/proj".into(), ..Default::default() }
    }

    fn chosen(ids: &[&str]) -> Vec<String> {
        ids.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn a_working_session_holds_and_a_finished_one_lets_go() {
        let mut s = Sessions::new();
        s.apply(&ev("UserPromptSubmit", "a"), Host::Unknown, 0.0);
        let c = chosen(&["a"]);
        assert!(hold(&s, &c, 1.0));
        s.apply(&ev("Stop", "a"), Host::Unknown, 5.0);
        assert!(!hold(&s, &c, 6.0), "done: the Mac may sleep");
        // The switch stays on: the next prompt holds again
        s.apply(&ev("UserPromptSubmit", "a"), Host::Unknown, 10.0);
        assert!(hold(&s, &c, 11.0));
    }

    #[test]
    fn only_chosen_sessions_hold() {
        let mut s = Sessions::new();
        s.apply(&ev("UserPromptSubmit", "a"), Host::Unknown, 0.0);
        s.apply(&ev("UserPromptSubmit", "b"), Host::Unknown, 0.0);
        assert!(!hold(&s, &chosen(&[]), 1.0));
        assert!(hold(&s, &chosen(&["b"]), 1.0));
        s.apply(&ev("Stop", "b"), Host::Unknown, 2.0);
        assert!(!hold(&s, &chosen(&["b"]), 3.0), "a is still working, but it was not chosen");
    }

    #[test]
    fn a_long_silent_step_keeps_holding_until_the_session_is_stale() {
        let mut s = Sessions::new();
        s.apply(&ev("UserPromptSubmit", "a"), Host::Unknown, 0.0);
        let c = chosen(&["a"]);
        s.settle(QUIET_AFTER + 1.0);
        assert_eq!(s.get("a").unwrap().state(), SessionState::Quiet);
        assert!(hold(&s, &c, QUIET_AFTER + 2.0), "quiet is a long step, not the end");
        s.prune(STALE_AFTER + 1.0);
        assert!(!hold(&s, &c, STALE_AFTER + 2.0), "stale: the session is gone");
    }

    #[test]
    fn an_interrupted_session_lets_go_at_once() {
        let mut s = Sessions::new();
        s.apply(&ev("UserPromptSubmit", "a"), Host::Unknown, 0.0);
        let c = chosen(&["a"]);
        s.apply(&ev("Interrupt", "a"), Host::Unknown, 5.0);
        assert_eq!(s.get("a").unwrap().state(), SessionState::Quiet);
        assert!(!hold(&s, &c, 6.0), "the user stopped it");
        // Silent, then a new prompt, then interrupted: the old silence does not carry over
        s.apply(&ev("UserPromptSubmit", "a"), Host::Unknown, 10.0);
        s.settle(10.0 + QUIET_AFTER);
        assert!(hold(&s, &c, 11.0 + QUIET_AFTER));
        s.apply(&ev("UserPromptSubmit", "a"), Host::Unknown, 20.0 + QUIET_AFTER);
        s.apply(&ev("Interrupt", "a"), Host::Unknown, 21.0 + QUIET_AFTER);
        assert!(!hold(&s, &c, 22.0 + QUIET_AFTER));
    }

    #[test]
    fn waiting_on_the_user_holds_only_for_a_while() {
        let mut s = Sessions::new();
        s.apply(&ev("UserPromptSubmit", "a"), Host::Unknown, 0.0);
        s.add_pending("a", "/Users/me/proj", Host::Unknown, 7, 100.0);
        let c = chosen(&["a"]);
        assert!(hold(&s, &c, 100.0 + WAIT_HOLD - 1.0));
        assert!(!hold(&s, &c, 100.0 + WAIT_HOLD), "nothing runs until the answer");
        // Answered: working again, holding again
        s.remove_pending(7, 100.0 + WAIT_HOLD + 50.0);
        assert!(hold(&s, &c, 100.0 + WAIT_HOLD + 51.0));
    }

    #[test]
    fn the_lid_is_held_only_while_holding_and_plugged_in() {
        assert!(lid_hold(true, false));
        assert!(!lid_hold(true, true), "on battery a closed lid sleeps");
        assert!(!lid_hold(false, false), "nothing chosen is working");
        assert!(!lid_hold(false, true));
    }

    #[test]
    fn an_ended_session_holds_nothing() {
        let mut s = Sessions::new();
        s.apply(&ev("UserPromptSubmit", "a"), Host::Unknown, 0.0);
        s.apply(&ev("SessionEnd", "a"), Host::Unknown, 1.0);
        assert!(!hold(&s, &chosen(&["a"]), 2.0));
    }
}
