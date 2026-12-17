//! Answers to permission requests.

use serde_json::{json, Value};

use crate::hooks::Host;

/// What the user chose on a permission card
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    Allow,
    /// Allow, and add the rule that Claude Code suggested for this request
    AllowAlways,
    Deny,
    /// Give the request back to Claude Code, which then shows its own prompt
    Release,
}

/// One open permission request, as a card shows it
#[derive(Clone, Debug)]
pub struct PendingRequest {
    /// The server's id for the open connection
    pub id: u64,
    pub session_id: String,
    pub cwd: String,
    pub host: Host,
    pub tool: String,
    /// The command, file or URL, cut to a card's length
    pub summary: String,
    /// The first rule Claude Code suggested, echoed back for "Always allow"
    pub suggestion: Option<Value>,
}

/// The HTTP response body for a decision. `Release` is an empty body: Claude Code reads that as
/// "no decision" and asks the user itself.
pub fn permission_body(d: Decision, suggestion: Option<&Value>) -> Vec<u8> {
    let decision = match d {
        Decision::Allow => json!({ "behavior": "allow" }),
        Decision::AllowAlways => match suggestion {
            Some(s) => json!({ "behavior": "allow", "updatedPermissions": [s] }),
            None => json!({ "behavior": "allow" }),
        },
        Decision::Deny => json!({ "behavior": "deny", "message": "The user denied this from WinterIsComing." }),
        Decision::Release => return Vec::new(),
    };
    let v = json!({ "hookSpecificOutput": { "hookEventName": "PermissionRequest", "decision": decision } });
    serde_json::to_vec(&v).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(b: &[u8]) -> Value {
        serde_json::from_slice(b).unwrap()
    }

    #[test]
    fn bodies() {
        let a = parse(&permission_body(Decision::Allow, None));
        assert_eq!(a["hookSpecificOutput"]["hookEventName"], "PermissionRequest");
        assert_eq!(a["hookSpecificOutput"]["decision"]["behavior"], "allow");
        let s = json!({"type": "addRules", "rules": [{"toolName": "Bash", "ruleContent": "ls"}], "behavior": "allow", "destination": "localSettings"});
        let aa = parse(&permission_body(Decision::AllowAlways, Some(&s)));
        assert_eq!(aa["hookSpecificOutput"]["decision"]["updatedPermissions"][0], s);
        let d = parse(&permission_body(Decision::Deny, None));
        assert_eq!(d["hookSpecificOutput"]["decision"]["behavior"], "deny");
        assert!(permission_body(Decision::Release, None).is_empty());
    }
}
