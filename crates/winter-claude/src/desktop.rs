//! Sessions of the Claude desktop app: its own id and name for a Claude Code session, read from the
//! records it keeps, so a card can name the chat and open exactly that chat.

use std::path::{Path, PathBuf};

/// The Claude app's record of one Claude Code session
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DesktopSession {
    /// The app's id, like `local_…`
    pub id: String,
    /// The chat's name in the app's sidebar, trimmed (may be empty). The app renames a chat soon
    /// after its first message, and the user can rename it any time: this is the current name.
    pub title: String,
    /// The record file, so the name can be read again without searching (empty from `parse_record`)
    pub path: PathBuf,
}

impl DesktopSession {
    /// The link that opens this chat in the Claude app
    pub fn url(&self) -> String {
        format!("claude://code/continue?session={}", self.id)
    }
}

/// Where the Claude app keeps its session records
pub fn records_dir() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    Some(Path::new(&home).join("Library/Application Support/Claude/claude-code-sessions"))
}

/// The Claude app's session for Claude Code session `cli_id`, if the app has one
pub fn find(cli_id: &str) -> Option<DesktopSession> {
    find_in(&records_dir()?, cli_id)
}

/// [`find`] under `dir` (records sit two folders down, as `local_*.json`)
pub fn find_in(dir: &Path, cli_id: &str) -> Option<DesktopSession> {
    if cli_id.is_empty() {
        return None;
    }
    for a in std::fs::read_dir(dir).ok()?.flatten() {
        let Ok(bs) = std::fs::read_dir(a.path()) else { continue };
        for b in bs.flatten() {
            let Ok(files) = std::fs::read_dir(b.path()) else { continue };
            for f in files.flatten() {
                let name = f.file_name();
                let name = name.to_string_lossy();
                if !name.starts_with("local_") || !name.ends_with(".json") {
                    continue;
                }
                if let Some(found) = reread(&f.path(), cli_id) {
                    return Some(found);
                }
            }
        }
    }
    None
}

/// Read one record file again (its name may have changed). `None` when it no longer belongs to
/// `cli_id` or cannot be read.
pub fn reread(path: &Path, cli_id: &str) -> Option<DesktopSession> {
    let text = std::fs::read_to_string(path).ok()?;
    parse_record(&text, cli_id).map(|d| DesktopSession { path: path.to_path_buf(), ..d })
}

/// The session in record `text` when it belongs to Claude Code session `cli_id`
pub fn parse_record(text: &str, cli_id: &str) -> Option<DesktopSession> {
    if cli_id.is_empty() || !text.contains(cli_id) {
        return None;
    }
    let v = serde_json::from_str::<serde_json::Value>(text).ok()?;
    let get = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
    if get("cliSessionId") != cli_id && get("lastAssistantCliSessionId") != cli_id {
        return None;
    }
    let id = get("sessionId");
    let valid = id.starts_with("local_") && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    valid.then(|| DesktopSession { id, title: get("title").trim().to_string(), path: PathBuf::new() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_app_session_for_a_cli_session() {
        let dir = std::env::temp_dir().join(format!("winter-desktop-{}", std::process::id()));
        let leaf = dir.join("acct").join("org");
        std::fs::create_dir_all(&leaf).unwrap();
        std::fs::write(
            leaf.join("local_abc-1.json"),
            r#"{"sessionId":"local_abc-1","cliSessionId":"cli-9","title":"Gym routine rebuild plan"}"#,
        )
        .unwrap();
        let s = find_in(&dir, "cli-9").unwrap();
        assert_eq!(s.title, "Gym routine rebuild plan");
        assert_eq!(s.path, leaf.join("local_abc-1.json"));
        // Renamed in the app: reading the remembered file again gives the new name
        std::fs::write(&s.path, r#"{"sessionId":"local_abc-1","cliSessionId":"cli-9","title":"Leg day","previousTitles":["Gym routine rebuild plan"]}"#).unwrap();
        assert_eq!(reread(&s.path, "cli-9").unwrap().title, "Leg day");
        assert!(reread(&s.path, "cli-0").is_none());
        assert_eq!(s.url(), "claude://code/continue?session=local_abc-1");
        assert!(find_in(&dir, "other").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_renamed_record_gives_its_current_title() {
        let t = r#"{"sessionId":"local_x","cliSessionId":"a","lastAssistantCliSessionId":"b","title":"  Fix the export button \n","titleSource":"user","previousTitles":["can you look at the export button"]}"#;
        assert_eq!(parse_record(t, "a").unwrap().title, "Fix the export button");
        // The newest Claude Code session of a continued chat is found too
        assert_eq!(parse_record(t, "b").unwrap().id, "local_x");
        assert!(parse_record(t, "c").is_none());
        assert!(parse_record(t, "").is_none());
        // Only the app's own ids are trusted (they go into a link)
        assert!(parse_record(r#"{"sessionId":"evil;x","cliSessionId":"a","title":"t"}"#, "a").is_none());
        assert!(parse_record("not json a", "a").is_none());
    }
}
