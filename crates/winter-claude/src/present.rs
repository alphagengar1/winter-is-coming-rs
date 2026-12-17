//! The words on cards and menu items, and the script that focuses a Ghostty terminal. Kept here so
//! they are tested without AppKit.

use crate::hooks::tool_verb;
#[cfg(test)]
use crate::hooks::Host;
use crate::permission::PendingRequest;
use crate::sessions::{Session, SessionState};

pub const GHOSTTY_BUNDLE: &str = "com.mitchellh.ghostty";
pub const CLAUDE_APP_BUNDLE: &str = "com.anthropic.claudefordesktop";

/// Two lines of a card: a bold title and a body
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CardText {
    pub title: String,
    pub body: String,
    /// A dimmer line under the body: a little of what just happened. May be empty.
    pub context: String,
    /// Everything Claude said, shown in a scrolling box when it says more than the body. May be empty.
    pub detail: String,
}

/// The card for a permission request. `name` is the session's name ([`Session::name`]).
pub fn permission_card(p: &PendingRequest, name: &str) -> CardText {
    let verb = tool_verb(&p.tool);
    let body = if p.summary == p.tool {
        format!("Claude wants to {verb} {}", p.tool)
    } else {
        format!("Claude wants to {verb}:\n{}", p.summary)
    };
    CardText { title: name.to_string(), body, context: String::new(), detail: String::new() }
}

/// The card for a finished, failed or waiting session. `None` for states that get no card.
pub fn session_card(s: &Session) -> Option<CardText> {
    // The card's label already says done, error or question: the body is only what Claude said
    let msg = |fallback: &str| if s.last_message.is_empty() { fallback.to_string() } else { s.last_message.clone() };
    let body = match s.state() {
        SessionState::Done => msg("Claude finished."),
        SessionState::Error => msg("Claude stopped with an error."),
        SessionState::WaitingInput => msg("Claude is waiting for you."),
        _ => return None,
    };
    // The detail box is only worth its room when Claude said more than the two lines above it
    let shown = s.last_message.len() + s.context.len();
    let detail = if s.full.len() > shown + 40 { s.full.clone() } else { String::new() };
    Some(CardText { title: s.name().to_string(), body, context: s.context.clone(), detail })
}

/// One line in the menu's Claude Sessions section
pub fn menu_line(s: &Session) -> String {
    format!("{} — {}", s.name(), s.state().display_name())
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

/// Types `text` into the Ghostty terminal of the session in `cwd` and presses Return, as if pasted.
/// Prefers a terminal Claude Code has titled (its titles start with ✳ or a spinner). Prints "none"
/// when no terminal is in that folder.
pub fn ghostty_reply_script(cwd: &str, text: &str) -> String {
    let dir = applescript_string(cwd.trim_end_matches('/'));
    let slash = applescript_string(&format!("{}/", cwd.trim_end_matches('/')));
    let text = applescript_string_multiline(text);
    format!(
        "tell application \"Ghostty\"\n\
         \tset found to every terminal whose working directory is {dir}\n\
         \tif (count of found) is 0 then set found to every terminal whose working directory is {slash}\n\
         \tif (count of found) is 0 then return \"none\"\n\
         \tset t to item 1 of found\n\
         \trepeat with x in found\n\
         \t\tset n to name of x\n\
         \t\tif n starts with \"✳\" or n contains \"Claude\" or (n is not \"\" and (id of character 1 of n) ≥ 10240 and (id of character 1 of n) ≤ 10495) then set t to x\n\
         \tend repeat\n\
         \tinput text {text} to t\n\
         \tdelay 0.1\n\
         \tsend key \"enter\" to t\n\
         \treturn \"ok\"\n\
         end tell"
    )
}

/// AppleScript text for a string that may hold line breaks (kept, not turned into spaces)
fn applescript_string_multiline(s: &str) -> String {
    let parts: Vec<String> = s.split('\n').map(applescript_string).collect();
    parts.join(" & linefeed & ")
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
            context: String::new(),
            asks: false,
            full: String::new(),
            title: String::new(),
            updated: 0.0,
            pending: vec![],
        }
    }

    #[test]
    fn reply_script_keeps_lines_and_quotes() {
        let t = ghostty_reply_script("/Users/me/x/", "say \"hi\"\nthen go");
        assert!(t.contains(r#"input text "say \"hi\"" & linefeed & "then go" to t"#), "{t}");
        assert!(t.contains(r#"working directory is "/Users/me/x""#));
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
        let c = permission_card(&p, "winter");
        assert_eq!(c.title, "winter");
        assert_eq!(c.body, "Claude wants to run:\ncargo test");
        let p2 = PendingRequest { tool: "mcp__x__y".into(), summary: "mcp__x__y".into(), ..p };
        assert_eq!(permission_card(&p2, "winter").body, "Claude wants to use mcp__x__y");
    }

    #[test]
    fn session_card_text() {
        assert_eq!(session_card(&session(SessionState::Done, "All good.")).unwrap().body, "All good.");
        assert_eq!(session_card(&session(SessionState::Done, "")).unwrap().body, "Claude finished.");
        assert_eq!(session_card(&session(SessionState::Done, "")).unwrap().title, "winter");
        let mut named = session(SessionState::Done, "");
        named.title = "Fix Safari export".into();
        assert_eq!(session_card(&named).unwrap().title, "Fix Safari export");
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
