//! The JSON that Claude Code posts for each hook, and where the session runs.

use serde::Deserialize;
use serde_json::Value;

/// Where a session runs, from the `TERM_PROGRAM` and `CLAUDE_CODE_ENTRYPOINT` values that the hook
/// entries pass as headers.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum Host {
    Ghostty,
    ClaudeApp,
    /// Another terminal, by its `TERM_PROGRAM`
    Terminal(String),
    #[default]
    Unknown,
}

impl Host {
    pub fn from_headers(term: Option<&str>, entry: Option<&str>) -> Host {
        let term = term.map(str::trim).unwrap_or("");
        let entry = entry.map(str::trim).unwrap_or("").to_ascii_lowercase();
        if term.eq_ignore_ascii_case("ghostty") {
            Host::Ghostty
        } else if entry.contains("desktop") {
            Host::ClaudeApp
        } else if !term.is_empty() {
            Host::Terminal(term.to_string())
        } else {
            Host::Unknown
        }
    }

    pub fn display_name(&self) -> &str {
        match self {
            Host::Ghostty => "Ghostty",
            Host::ClaudeApp => "Claude app",
            Host::Terminal(t) => t,
            Host::Unknown => "Claude Code",
        }
    }
}

/// The fields of a hook's JSON input that the app uses. Missing fields read as empty.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct HookInput {
    pub hook_event_name: String,
    pub session_id: String,
    pub cwd: String,
    pub tool_name: String,
    pub tool_input: Value,
    pub tool_use_id: String,
    /// Set on events from a subagent or background agent
    pub agent_id: String,
    pub permission_suggestions: Vec<Value>,
    pub notification_type: String,
    pub message: String,
    pub last_assistant_message: String,
    pub source: String,
    pub transcript_path: String,
}

impl HookInput {
    pub fn parse(body: &[u8]) -> Option<HookInput> {
        let v: HookInput = serde_json::from_slice(body).ok()?;
        if v.session_id.is_empty() {
            return None;
        }
        Some(v)
    }
}

/// Longest text a card shows for one request
pub const SUMMARY_MAX: usize = 300;

/// Cut `s` to at most `max` characters, with an ellipsis when cut
pub fn truncate(s: &str, max: usize) -> String {
    let s = s.trim();
    if s.chars().count() <= max {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

/// `s` with line breaks and tabs turned into spaces, so it stays on one line
pub fn one_line(s: &str) -> String {
    s.chars().map(|c| if matches!(c, '\n' | '\r' | '\t') { ' ' } else { c }).collect()
}

/// What a permission request is about, in one short text: the command, the file, the URL, or the tool
pub fn tool_summary(tool: &str, input: &Value) -> String {
    let field = |k: &str| input.get(k).and_then(Value::as_str).filter(|s| !s.trim().is_empty());
    let text = match tool {
        "Bash" | "PowerShell" | "Monitor" => field("command"),
        "Edit" | "Write" | "Read" | "MultiEdit" => field("file_path"),
        "NotebookEdit" => field("notebook_path"),
        "WebFetch" => field("url"),
        "WebSearch" => field("query"),
        _ => None,
    };
    truncate(text.unwrap_or(tool), SUMMARY_MAX)
}

/// The action a permission card names: "run", "edit", and so on
pub fn tool_verb(tool: &str) -> &'static str {
    match tool {
        "Bash" | "PowerShell" | "Monitor" => "run",
        "Edit" | "MultiEdit" | "NotebookEdit" => "edit",
        "Write" => "write",
        "Read" => "read",
        "WebFetch" => "fetch",
        "WebSearch" => "search for",
        _ => "use",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn host_from_headers() {
        assert_eq!(Host::from_headers(Some("ghostty"), Some("cli")), Host::Ghostty);
        assert_eq!(Host::from_headers(Some(""), Some("claude-desktop")), Host::ClaudeApp);
        assert_eq!(Host::from_headers(None, Some("sdk-desktop")), Host::ClaudeApp);
        assert_eq!(Host::from_headers(Some("Apple_Terminal"), Some("cli")), Host::Terminal("Apple_Terminal".into()));
        assert_eq!(Host::from_headers(None, None), Host::Unknown);
    }

    #[test]
    fn tool_summary_bash_and_truncation() {
        assert_eq!(tool_summary("Bash", &json!({"command": "cargo test"})), "cargo test");
        assert_eq!(tool_summary("Edit", &json!({"file_path": "/a/b.rs"})), "/a/b.rs");
        assert_eq!(tool_summary("mcp__x__y", &json!({})), "mcp__x__y");
        let long = "x".repeat(1000);
        let s = tool_summary("Bash", &json!({ "command": long }));
        assert_eq!(s.chars().count(), SUMMARY_MAX);
        assert!(s.ends_with('…'));
    }

    #[test]
    fn parse_needs_session_id() {
        assert!(HookInput::parse(br#"{"hook_event_name":"Stop"}"#).is_none());
        let h = HookInput::parse(br#"{"hook_event_name":"Stop","session_id":"s1","extra":1}"#).unwrap();
        assert_eq!(h.session_id, "s1");
        assert!(HookInput::parse(b"not json").is_none());
    }
}
