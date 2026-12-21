//! Adding the app's hook entries to `~/.claude/settings.json`, and taking them out again.
//!
//! Only entries whose URL starts with [`URL_PREFIX`] belong to the app. Every other key and hook in
//! the file is kept as it was, in the same order.

use std::io;
use std::path::{Path, PathBuf};

use serde_json::{json, Map, Value};

/// The hook events the app listens to. (`SessionStart` takes only command hooks, so a session first
/// shows up with its first prompt.)
pub const EVENTS: [&str; 10] = [
    "UserPromptSubmit",
    "PermissionRequest",
    "PreToolUse",
    "PostToolUse",
    "PostToolUseFailure",
    "Interrupt",
    "Notification",
    "Stop",
    "StopFailure",
    "SessionEnd",
];

/// Start of every hook URL the app writes (followed by the port)
pub const URL_PREFIX: &str = "http://127.0.0.1:";
/// Path part of every hook URL the app writes (followed by the event name)
pub const URL_PATH: &str = "/winter-claude/";

/// Seconds Claude Code waits for the app on a permission request
pub const PERMISSION_TIMEOUT: u64 = 600;
/// Seconds Claude Code waits for the app on every other event
pub const EVENT_TIMEOUT: u64 = 5;

/// Header names on every request
pub const TOKEN_HEADER: &str = "x-winter-token";
pub const TERM_HEADER: &str = "x-winter-term";
pub const ENTRY_HEADER: &str = "x-winter-entry";

#[derive(Debug, PartialEq, Eq)]
pub enum ConnectError {
    /// The file is not valid JSON (the message says where)
    Parse(String),
    /// The file holds JSON, but not an object, or `hooks` is not an object
    NotAnObject,
}

impl std::fmt::Display for ConnectError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ConnectError::Parse(e) => write!(f, "settings.json is not valid JSON ({e})"),
            ConnectError::NotAnObject => write!(f, "settings.json does not have the expected shape"),
        }
    }
}

/// `~/.claude/settings.json`
pub fn default_path() -> Option<PathBuf> {
    std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".claude").join("settings.json"))
}

fn is_ours(hook: &Value) -> bool {
    hook.get("url").and_then(Value::as_str).is_some_and(|u| u.starts_with(URL_PREFIX) && u.contains(URL_PATH))
}

fn parse(existing: Option<&str>) -> Result<Map<String, Value>, ConnectError> {
    let text = existing.unwrap_or("").trim();
    if text.is_empty() {
        return Ok(Map::new());
    }
    match serde_json::from_str::<Value>(text) {
        Ok(Value::Object(m)) => {
            if m.get("hooks").is_some_and(|h| !h.is_object()) {
                return Err(ConnectError::NotAnObject);
            }
            Ok(m)
        }
        Ok(_) => Err(ConnectError::NotAnObject),
        Err(e) => Err(ConnectError::Parse(e.to_string())),
    }
}

fn to_text(m: Map<String, Value>) -> String {
    let mut s = serde_json::to_string_pretty(&Value::Object(m)).unwrap_or_else(|_| "{}".into());
    s.push('\n');
    s
}

/// Remove the app's hooks from a parsed `hooks` object, then any group or event left empty by that
fn strip(hooks: &mut Map<String, Value>) {
    let events: Vec<String> = hooks.keys().cloned().collect();
    for e in events {
        let Some(Value::Array(groups)) = hooks.get_mut(&e) else { continue };
        let before = groups.len();
        let mut touched = false;
        for g in groups.iter_mut() {
            if let Some(Value::Array(list)) = g.get_mut("hooks") {
                let n = list.len();
                list.retain(|h| !is_ours(h));
                touched |= list.len() != n;
            }
        }
        if touched {
            groups.retain(|g| g.get("hooks").and_then(Value::as_array).is_none_or(|l| !l.is_empty()));
        }
        if groups.is_empty() && before > 0 {
            hooks.remove(&e);
        }
    }
}

/// One hook entry for `event`
pub fn hook_entry(event: &str, port: u16, token: &str) -> Value {
    let timeout = if event == "PermissionRequest" { PERMISSION_TIMEOUT } else { EVENT_TIMEOUT };
    json!({
        "type": "http",
        "url": format!("{URL_PREFIX}{port}{URL_PATH}{event}"),
        "timeout": timeout,
        "headers": {
            TOKEN_HEADER: token,
            TERM_HEADER: "$TERM_PROGRAM",
            ENTRY_HEADER: "$CLAUDE_CODE_ENTRYPOINT",
        },
        "allowedEnvVars": ["TERM_PROGRAM", "CLAUDE_CODE_ENTRYPOINT"],
    })
}

/// The file's new text with the app's hooks for `port` and `token`. Old app hooks (any port) are
/// replaced, not added twice.
pub fn connect(existing: Option<&str>, port: u16, token: &str) -> Result<String, ConnectError> {
    let mut root = parse(existing)?;
    let hooks = root.entry("hooks").or_insert_with(|| Value::Object(Map::new()));
    let Value::Object(hooks) = hooks else { return Err(ConnectError::NotAnObject) };
    strip(hooks);
    for e in EVENTS {
        let groups = hooks.entry(e).or_insert_with(|| Value::Array(Vec::new()));
        let Value::Array(groups) = groups else { return Err(ConnectError::NotAnObject) };
        groups.push(json!({ "hooks": [hook_entry(e, port, token)] }));
    }
    Ok(to_text(root))
}

/// The file's new text without the app's hooks
pub fn disconnect(existing: &str) -> Result<String, ConnectError> {
    let mut root = parse(Some(existing))?;
    if let Some(Value::Object(hooks)) = root.get_mut("hooks") {
        strip(hooks);
        if hooks.is_empty() {
            root.remove("hooks");
        }
    }
    Ok(to_text(root))
}

/// The port the app's hooks point at, when the file has them
pub fn connected_port(existing: &str) -> Option<u16> {
    let root = parse(Some(existing)).ok()?;
    let hooks = root.get("hooks")?.as_object()?;
    for groups in hooks.values() {
        let Some(groups) = groups.as_array() else { continue };
        for g in groups {
            for h in g.get("hooks").and_then(Value::as_array).into_iter().flatten() {
                if is_ours(h) {
                    let url = h.get("url")?.as_str()?;
                    let rest = url.strip_prefix(URL_PREFIX)?;
                    return rest.split('/').next()?.parse().ok();
                }
            }
        }
    }
    None
}

/// The token the app's hooks send, when the file has them
pub fn connected_token(existing: &str) -> Option<String> {
    let root = parse(Some(existing)).ok()?;
    let hooks = root.get("hooks")?.as_object()?;
    hooks
        .values()
        .filter_map(Value::as_array)
        .flatten()
        .filter_map(|g| g.get("hooks").and_then(Value::as_array))
        .flatten()
        .find(|h| is_ours(h))
        .and_then(|h| h.get("headers")?.get(TOKEN_HEADER)?.as_str().map(String::from))
}

/// The app's hooks are in `existing`: exactly one per event in [`EVENTS`], each with this port and
/// token, and none anywhere else (no stale port or token, no duplicate, no other event)
pub fn is_current(existing: &str, port: u16, token: &str) -> bool {
    let Ok(root) = parse(Some(existing)) else { return false };
    let Some(hooks) = root.get("hooks").and_then(Value::as_object) else { return false };
    let url_start = format!("{URL_PREFIX}{port}{URL_PATH}");
    for (event, groups) in hooks {
        let Some(groups) = groups.as_array() else { continue };
        let ours: Vec<&Value> =
            groups.iter().filter_map(|g| g.get("hooks").and_then(Value::as_array)).flatten().filter(|h| is_ours(h)).collect();
        if ours.is_empty() {
            continue;
        }
        let want = format!("{url_start}{event}");
        let good = EVENTS.contains(&event.as_str())
            && ours.len() == 1
            && ours[0].get("url").and_then(Value::as_str) == Some(want.as_str())
            && ours[0].get("headers").and_then(|x| x.get(TOKEN_HEADER)).and_then(Value::as_str) == Some(token);
        if !good {
            return false;
        }
    }
    EVENTS.iter().all(|e| hooks.get(*e).is_some_and(|g| g.is_array()) && has_ours(hooks, e))
}

fn has_ours(hooks: &Map<String, Value>, event: &str) -> bool {
    hooks
        .get(event)
        .and_then(Value::as_array)
        .is_some_and(|gs| gs.iter().filter_map(|g| g.get("hooks").and_then(Value::as_array)).flatten().any(is_ours))
}

/// Write `text` to `path`: the old file is first copied to `settings.json.winter-backup`, and the new
/// text goes through a temporary file, so a crash never leaves a half-written file.
pub fn write_with_backup(path: &Path, text: &str) -> io::Result<()> {
    // A symlinked settings file (dotfile managers) is written where it points, not replaced
    let resolved = std::fs::canonicalize(path).ok();
    let path = resolved.as_deref().unwrap_or(path);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let old_permissions = std::fs::metadata(path).ok().map(|m| m.permissions());
    if path.exists() {
        let mut backup = path.as_os_str().to_owned();
        backup.push(".winter-backup");
        std::fs::copy(path, PathBuf::from(backup))?;
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".winter-tmp");
    let tmp = PathBuf::from(tmp);
    std::fs::write(&tmp, text)?;
    if let Some(p) = old_permissions {
        std::fs::set_permissions(&tmp, p)?;
    }
    std::fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    const OTHER: &str = r#"{
  "model": "opus",
  "hooks": {
    "Stop": [ { "hooks": [ { "type": "command", "command": "say done" } ] } ],
    "PreToolUse": [ { "matcher": "Bash", "hooks": [ { "type": "command", "command": "check.sh" } ] } ]
  },
  "permissions": { "allow": ["Bash(ls)"] }
}"#;

    fn ours(text: &str) -> usize {
        let v: Value = serde_json::from_str(text).unwrap();
        let mut n = 0;
        for groups in v["hooks"].as_object().unwrap().values() {
            for g in groups.as_array().unwrap() {
                n += g["hooks"].as_array().unwrap().iter().filter(|h| is_ours(h)).count();
            }
        }
        n
    }

    #[test]
    fn connect_into_empty() {
        for start in [None, Some(""), Some("  \n")] {
            let t = connect(start, 47823, "tok").unwrap();
            assert_eq!(ours(&t), EVENTS.len());
            assert_eq!(connected_port(&t), Some(47823));
            assert_eq!(connected_token(&t).as_deref(), Some("tok"));
            let v: Value = serde_json::from_str(&t).unwrap();
            let pr = &v["hooks"]["PermissionRequest"][0]["hooks"][0];
            assert_eq!(pr["timeout"], 600);
            assert_eq!(pr["url"], "http://127.0.0.1:47823/winter-claude/PermissionRequest");
            assert_eq!(pr["headers"]["x-winter-term"], "$TERM_PROGRAM");
            assert_eq!(v["hooks"]["Stop"][0]["hooks"][0]["timeout"], 5);
        }
    }

    #[test]
    fn connect_keeps_other_hooks_and_keys() {
        let t = connect(Some(OTHER), 47823, "tok").unwrap();
        let v: Value = serde_json::from_str(&t).unwrap();
        assert_eq!(v["model"], "opus");
        assert_eq!(v["permissions"]["allow"][0], "Bash(ls)");
        assert_eq!(v["hooks"]["Stop"][0]["hooks"][0]["command"], "say done");
        assert_eq!(v["hooks"]["Stop"].as_array().unwrap().len(), 2);
        assert_eq!(v["hooks"]["PreToolUse"][0]["matcher"], "Bash");
        // key order is kept
        assert!(t.find("\"model\"").unwrap() < t.find("\"hooks\"").unwrap());
        assert!(t.find("\"hooks\"").unwrap() < t.find("\"permissions\"").unwrap());
    }

    #[test]
    fn reconnect_replaces_not_duplicates() {
        let once = connect(Some(OTHER), 47823, "a").unwrap();
        let twice = connect(Some(&once), 50000, "b").unwrap();
        assert_eq!(ours(&twice), EVENTS.len());
        assert_eq!(connected_port(&twice), Some(50000));
        assert_eq!(connected_token(&twice).as_deref(), Some("b"));
    }

    #[test]
    fn disconnect_restores_original_shape() {
        let on = connect(Some(OTHER), 47823, "a").unwrap();
        let off = disconnect(&on).unwrap();
        let a: Value = serde_json::from_str(OTHER).unwrap();
        let b: Value = serde_json::from_str(&off).unwrap();
        assert_eq!(a, b);
        assert_eq!(connected_port(&off), None);
        // from an empty start, nothing is left
        let off2 = disconnect(&connect(None, 1, "t").unwrap()).unwrap();
        assert_eq!(serde_json::from_str::<Value>(&off2).unwrap(), json!({}));
    }

    #[test]
    fn refuses_non_object() {
        assert_eq!(connect(Some("[1,2]"), 1, "t"), Err(ConnectError::NotAnObject));
        assert_eq!(connect(Some(r#"{"hooks": 3}"#), 1, "t"), Err(ConnectError::NotAnObject));
        assert!(matches!(connect(Some("{ // comment\n}"), 1, "t"), Err(ConnectError::Parse(_))));
        assert!(matches!(disconnect("{"), Err(ConnectError::Parse(_))));
    }

    #[test]
    fn write_with_backup_keeps_old_copy() {
        let dir = std::env::temp_dir().join(format!("winter-claude-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let p = dir.join("settings.json");
        write_with_backup(&p, "{}\n").unwrap();
        write_with_backup(&p, "{\"a\":1}\n").unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "{\"a\":1}\n");
        assert_eq!(std::fs::read_to_string(dir.join("settings.json.winter-backup")).unwrap(), "{}\n");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn write_follows_symlink_and_keeps_mode() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("winter-claude-link-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let real = dir.join("real.json");
        std::fs::write(&real, "{}").unwrap();
        std::fs::set_permissions(&real, std::fs::Permissions::from_mode(0o600)).unwrap();
        let link = dir.join("settings.json");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        write_with_backup(&link, "{\"a\":1}").unwrap();
        assert!(std::fs::symlink_metadata(&link).unwrap().file_type().is_symlink());
        assert_eq!(std::fs::read_to_string(&real).unwrap(), "{\"a\":1}");
        assert_eq!(std::fs::metadata(&real).unwrap().permissions().mode() & 0o777, 0o600);
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn old_seven() -> String {
        let t = connect(None, 47823, "tok").unwrap();
        let mut v: Value = serde_json::from_str(&t).unwrap();
        for k in ["PreToolUse", "PostToolUseFailure", "Interrupt"] {
            v["hooks"].as_object_mut().unwrap().remove(k);
        }
        serde_json::to_string_pretty(&v).unwrap()
    }

    #[test]
    fn is_current_after_connect() {
        let t = connect(None, 47823, "tok").unwrap();
        assert!(is_current(&t, 47823, "tok"));
        assert!(!is_current(&t, 47823, "other"));
        assert!(!is_current(&t, 1, "tok"));
    }

    #[test]
    fn is_current_false_for_the_old_seven_hooks_and_reconnect_fixes_it() {
        let old = old_seven();
        assert!(!is_current(&old, 47823, "tok"));
        // a foreign hook under PreToolUse
        let mut v: Value = serde_json::from_str(&old).unwrap();
        v["hooks"]["PreToolUse"] = json!([{ "matcher": "Bash", "hooks": [{ "type": "command", "command": "check.sh" }] }]);
        let old = serde_json::to_string_pretty(&v).unwrap();
        let new = connect(Some(&old), 47823, "tok").unwrap();
        assert!(is_current(&new, 47823, "tok"));
        let v: Value = serde_json::from_str(&new).unwrap();
        assert_eq!(v["hooks"]["PreToolUse"][0]["hooks"][0]["command"], "check.sh");
        assert_eq!(v["hooks"]["PreToolUse"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn is_current_false_for_junk() {
        assert!(!is_current("[]", 47823, "tok"));
        assert!(!is_current("not json", 47823, "tok"));
    }

    fn edit(text: &str, f: impl FnOnce(&mut Value)) -> String {
        let mut v: Value = serde_json::from_str(text).unwrap();
        f(&mut v);
        serde_json::to_string_pretty(&v).unwrap()
    }

    #[test]
    fn is_current_false_when_any_one_event_is_missing() {
        let t = connect(None, 47823, "tok").unwrap();
        for e in EVENTS {
            let t2 = edit(&t, |v| {
                v["hooks"].as_object_mut().unwrap().remove(e);
            });
            assert!(!is_current(&t2, 47823, "tok"), "{e}");
        }
    }

    #[test]
    fn is_current_false_for_stale_duplicate_or_extra_app_hooks() {
        let t = connect(None, 47823, "tok").unwrap();
        // one hook on another port
        let t2 = edit(&t, |v| v["hooks"]["Stop"][0]["hooks"][0]["url"] = json!("http://127.0.0.1:1/winter-claude/Stop"));
        assert!(!is_current(&t2, 47823, "tok"));
        // one hook with another token
        let t2 = edit(&t, |v| v["hooks"]["Stop"][0]["hooks"][0]["headers"][TOKEN_HEADER] = json!("old"));
        assert!(!is_current(&t2, 47823, "tok"));
        // a duplicate under one event
        let t2 = edit(&t, |v| {
            let h = v["hooks"]["Stop"][0]["hooks"][0].clone();
            v["hooks"]["Stop"].as_array_mut().unwrap().push(json!({ "hooks": [h] }));
        });
        assert!(!is_current(&t2, 47823, "tok"));
        // an app hook under an event outside EVENTS
        let t2 = edit(&t, |v| {
            let h = hook_entry("SubagentStop", 47823, "tok");
            v["hooks"]["SubagentStop"] = json!([{ "hooks": [h] }]);
        });
        assert!(!is_current(&t2, 47823, "tok"));
        // a foreign hook next to ours is fine
        let t2 = edit(&t, |v| {
            v["hooks"]["Stop"].as_array_mut().unwrap().push(json!({ "hooks": [{ "type": "command", "command": "x" }] }));
        });
        assert!(is_current(&t2, 47823, "tok"));
    }

    #[test]
    fn connected_port_skips_events_that_are_not_arrays() {
        let t = connect(None, 47823, "tok").unwrap();
        let t = edit(&t, |v| {
            let mut m = serde_json::Map::new();
            m.insert("Foo".into(), json!({}));
            for (k, x) in v["hooks"].as_object().unwrap() {
                m.insert(k.clone(), x.clone());
            }
            v["hooks"] = Value::Object(m);
        });
        assert!(t.find("\"Foo\"").unwrap() < t.find("UserPromptSubmit").unwrap());
        assert_eq!(connected_port(&t), Some(47823));
        assert_eq!(connected_token(&t).as_deref(), Some("tok"));
    }

    #[test]
    fn is_current_true_with_a_foreign_hook_in_the_same_group() {
        let t = connect(None, 47823, "tok").unwrap();
        let t = edit(&t, |v| {
            let g = v["hooks"]["Stop"][0]["hooks"].as_array_mut().unwrap();
            g.insert(0, json!({ "type": "command", "command": "say done" }));
        });
        assert!(is_current(&t, 47823, "tok"));
    }
}
