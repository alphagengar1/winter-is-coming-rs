//! The words on cards and menu items, and the script that focuses a Ghostty terminal. Kept here so
//! they are tested without AppKit.

use crate::hooks::{tool_verb, Host};
use crate::permission::PendingRequest;
use crate::sessions::{folder_name, Session, SessionState};

pub const GHOSTTY_BUNDLE: &str = "com.mitchellh.ghostty";
pub const CLAUDE_APP_BUNDLE: &str = "com.anthropic.claudefordesktop";

/// Two lines of a card: a bold title and a body
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CardText {
    pub title: String,
    pub body: String,
}

fn title(cwd: &str, host: &Host) -> String {
    format!("{} · {}", folder_name(cwd), host.display_name())
}

pub fn permission_card(p: &PendingRequest) -> CardText {
    let verb = tool_verb(&p.tool);
    let body = if p.summary == p.tool {
        format!("Claude wants to {verb} {}", p.tool)
    } else {
        format!("Claude wants to {verb}:\n{}", p.summary)
    };
    CardText { title: title(&p.cwd, &p.host), body }
}

/// The card for a finished, failed or waiting session. `None` for states that get no card.
pub fn session_card(s: &Session) -> Option<CardText> {
    let msg = |lead: &str, fallback: &str| {
        if s.last_message.is_empty() { fallback.to_string() } else { format!("{lead}: “{}”", s.last_message) }
    };
    let body = match s.state() {
        SessionState::Done => msg("Done", "Claude finished."),
        SessionState::Error => msg("Stopped with an error", "Claude stopped with an error."),
        SessionState::WaitingInput => msg("Waiting for you", "Claude is waiting for your input."),
        _ => return None,
    };
    Some(CardText { title: title(&s.cwd, &s.host), body })
}

/// One line in the menu's Claude Sessions section
pub fn menu_line(s: &Session) -> String {
    format!("{} — {}", s.folder_name(), s.state().display_name())
}

/// AppleScript text for a string literal
pub fn applescript_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' | '\r' => out.push(' '),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Brings forward the Ghostty terminal whose working directory is `cwd` (Ghostty 1.3 or later), or
/// just Ghostty when none matches.
pub fn ghostty_focus_script(cwd: &str) -> String {
    let dir = applescript_string(cwd.trim_end_matches('/'));
    let slash = applescript_string(&format!("{}/", cwd.trim_end_matches('/')));
    format!(
        "tell application \"Ghostty\"\n\
         \tactivate\n\
         \tset found to every terminal whose working directory is {dir}\n\
         \tif (count of found) is 0 then set found to every terminal whose working directory is {slash}\n\
         \tif (count of found) > 0 then focus (item 1 of found)\n\
         end tell"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(state: SessionState, msg: &str) -> Session {
        Session {
            id: "s".into(),
            cwd: "/Users/me/winter".into(),
            host: Host::ClaudeApp,
            activity: state,
            last_message: msg.into(),
            updated: 0.0,
            pending: vec![],
        }
    }

    #[test]
    fn permission_card_text() {
        let p = PendingRequest {
            id: 1,
            session_id: "s".into(),
            cwd: "/Users/me/winter/".into(),
            host: Host::Ghostty,
            tool: "Bash".into(),
            summary: "cargo test".into(),
            suggestion: None,
        };
        let c = permission_card(&p);
        assert_eq!(c.title, "winter · Ghostty");
        assert_eq!(c.body, "Claude wants to run:\ncargo test");
        let p2 = PendingRequest { tool: "mcp__x__y".into(), summary: "mcp__x__y".into(), ..p };
        assert_eq!(permission_card(&p2).body, "Claude wants to use mcp__x__y");
    }

    #[test]
    fn session_card_text() {
        assert_eq!(session_card(&session(SessionState::Done, "All good.")).unwrap().body, "Done: “All good.”");
        assert_eq!(session_card(&session(SessionState::Done, "")).unwrap().body, "Claude finished.");
        assert_eq!(session_card(&session(SessionState::Done, "")).unwrap().title, "winter · Claude app");
        assert!(session_card(&session(SessionState::Working, "")).is_none());
        assert_eq!(menu_line(&session(SessionState::WaitingInput, "")), "winter — waiting for you");
    }

    #[test]
    fn script_escapes_paths() {
        assert_eq!(applescript_string(r#"a"b\c"#), r#""a\"b\\c""#);
        let s = ghostty_focus_script("/Users/me/my \"odd\" dir/");
        assert!(s.contains(r#"working directory is "/Users/me/my \"odd\" dir""#), "{s}");
        assert!(s.contains(r#"working directory is "/Users/me/my \"odd\" dir/""#));
        assert!(s.starts_with("tell application \"Ghostty\""));
    }
}
