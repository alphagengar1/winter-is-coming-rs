//! One readable line for a card: the chat's name, and what Claude said in a few words.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};

/// Longest line a card shows (characters)
pub const LINE_MAX: usize = 110;
/// How much of a transcript to read at a time for the chat's name, from the end (bytes)
const TITLE_CHUNK: u64 = 256 << 10;
/// The most of a transcript read for its name: Claude Code writes the name again every turn, so
/// it is nearly always in the first chunk; this bounds a long transcript that has none (bytes)
const TITLE_MAX_READ: u64 = 8 << 20;
/// Chunks overlap by this much, so a title line cut by one chunk's edge is whole in the next
const TITLE_OVERLAP: u64 = 8 << 10;

/// The chat's name from its transcript: the name the user gave it, else the one Claude Code made up.
/// `None` when the transcript has neither (or cannot be read).
pub fn chat_title(transcript_path: &str) -> Option<String> {
    if transcript_path.is_empty() {
        return None;
    }
    let mut f = File::open(transcript_path).ok()?;
    let len = f.metadata().ok()?.len();
    title_from_end(&mut f, len, TITLE_CHUNK, TITLE_MAX_READ)
}

/// The name in the newest `chunk`-sized piece of `f` (of `len` bytes) that has one, reading back
/// from the end, `max_read` bytes at most
fn title_from_end(f: &mut (impl Read + Seek), len: u64, chunk: u64, max_read: u64) -> Option<String> {
    let overlap = TITLE_OVERLAP.min(chunk / 2);
    let mut end = len;
    while end > 0 {
        let start = end.saturating_sub(chunk);
        f.seek(SeekFrom::Start(start)).ok()?;
        let mut buf = vec![0u8; (end - start) as usize];
        f.read_exact(&mut buf).ok()?;
        if let Some(t) = title_in(&String::from_utf8_lossy(&buf)) {
            return Some(t);
        }
        // Stop at the file's start, or once `max_read` bytes from the end were covered
        if start == 0 || len - start >= max_read {
            break;
        }
        end = start + overlap;
    }
    None
}

/// The latest custom title in transcript `text`, else the latest generated one
pub fn title_in(text: &str) -> Option<String> {
    let (mut custom, mut ai) = (None, None);
    for line in text.lines() {
        if !line.contains("-title\"") {
            continue;
        }
        let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else { continue };
        let pick = |k: &str| v.get(k).and_then(|t| t.as_str()).map(str::trim).filter(|t| !t.is_empty()).map(String::from);
        match v.get("type").and_then(|t| t.as_str()) {
            Some("custom-title") => custom = pick("customTitle").or(custom),
            Some("ai-title") => ai = pick("aiTitle").or(ai),
            _ => {}
        }
    }
    custom.or(ai)
}

/// What a card says about one of Claude's messages
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Brief {
    /// The question Claude ends on, else its first real sentence
    pub headline: String,
    /// A little of what just happened: the first real sentence when the headline is a question,
    /// else the next one. Empty when there is nothing more.
    pub context: String,
    /// Claude asks the user something
    pub question: bool,
}

/// Claude's message as a card shows it. Markdown, code and lead-ins like "Done!" are left out.
pub fn brief(message: &str) -> Brief {
    let sentences = sentences(message);
    let real: Vec<&String> = sentences.iter().filter(|s| !is_filler(s) && !s.ends_with(':')).collect();
    if let Some(q) = sentences.iter().rev().find(|s| s.ends_with('?')) {
        let context = real.iter().find(|s| !s.ends_with('?')).map(|s| cut(s, LINE_MAX)).unwrap_or_default();
        return Brief { headline: cut(q, LINE_MAX), context, question: true };
    }
    let headline = real
        .first()
        .copied()
        .or_else(|| sentences.iter().find(|s| !is_filler(s)))
        .or(sentences.first())
        .map(|s| cut(s, LINE_MAX))
        .unwrap_or_default();
    let context = real.get(1).map(|s| cut(s, LINE_MAX)).unwrap_or_default();
    Brief { headline, context, question: false }
}

/// Longest message a card keeps in full (characters)
pub const FULL_MAX: usize = 4000;

/// Claude's whole message as readable plain text for a card: markdown marks removed, list items as
/// bullets, code kept as it is, no runs of blank lines
pub fn plain_text(message: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut in_code = false;
    for raw in message.lines() {
        let t = raw.trim();
        if t.starts_with("```") {
            in_code = !in_code;
            continue;
        }
        let line = if in_code {
            format!("    {}", raw.trim_end())
        } else if t.is_empty() || t.chars().all(|c| "-=*_ |:".contains(c)) {
            String::new()
        } else {
            let bullet = t.starts_with("- ") || t.starts_with("* ") || t.starts_with("+ ");
            let p = plain(t);
            if bullet { format!("• {p}") } else { p }
        };
        if line.is_empty() && out.last().is_none_or(|l| l.is_empty()) {
            continue;
        }
        out.push(line);
    }
    while out.last().is_some_and(|l| l.is_empty()) {
        out.pop();
    }
    let text = out.join("\n");
    if text.chars().count() > FULL_MAX {
        // Keep the end: that is where Claude asks what it needs
        let skip = text.chars().count() - FULL_MAX;
        format!("…{}", text.chars().skip(skip).collect::<String>())
    } else {
        text
    }
}

/// [`brief`]'s headline alone
pub fn one_line(message: &str) -> String {
    brief(message).headline
}

fn is_filler(s: &str) -> bool {
    let words = s.split_whitespace().count();
    let t = s.trim_end_matches(['.', '!']).to_ascii_lowercase();
    words <= 2 || matches!(t.as_str(), "all set" | "all done" | "got it" | "sure thing" | "here you go")
}

/// The sentences of `message`, with markdown and code blocks removed
fn sentences(message: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut in_code = false;
    for raw in message.lines() {
        let line = raw.trim();
        if line.starts_with("```") {
            in_code = !in_code;
            continue;
        }
        if in_code || line.is_empty() || line.starts_with('|') || line.chars().all(|c| "-=*_ ".contains(c)) {
            continue;
        }
        let line = plain(line);
        let mut cur = String::new();
        let chars: Vec<char> = line.chars().collect();
        for (i, &c) in chars.iter().enumerate() {
            cur.push(c);
            let end = matches!(c, '.' | '!' | '?') && chars.get(i + 1).is_none_or(|n| n.is_whitespace());
            if end {
                push(&mut out, &cur);
                cur.clear();
            }
        }
        push(&mut out, &cur);
    }
    out
}

fn push(out: &mut Vec<String>, s: &str) {
    let s = s.trim();
    if s.chars().any(char::is_alphanumeric) {
        out.push(s.to_string());
    }
}

/// A markdown line as plain text: no heading or list marks, emphasis, code ticks or link targets
fn plain(line: &str) -> String {
    let mut l = line.trim_start_matches(['#', '>', ' ']);
    if let Some(r) = l.strip_prefix("- ").or_else(|| l.strip_prefix("* ")).or_else(|| l.strip_prefix("+ ")) {
        l = r;
    } else if let Some((n, r)) = l.split_once(". ") {
        if !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()) {
            l = r;
        }
    }
    // [text](target) → text
    let mut out = String::with_capacity(l.len());
    let mut rest = l;
    while let Some(open) = rest.find('[') {
        let Some(mid) = rest[open..].find("](").map(|m| open + m) else { break };
        let Some(close) = rest[mid..].find(')').map(|c| mid + c) else { break };
        out.push_str(&rest[..open]);
        out.push_str(&rest[open + 1..mid]);
        rest = &rest[close + 1..];
    }
    out.push_str(rest);
    out.replace("**", "").replace("__", "").replace('`', "")
}

/// Cut at a word boundary to at most `max` characters, with an ellipsis when cut
fn cut(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let head: String = s.chars().take(max - 1).collect();
    let head = match head.rfind(' ') {
        Some(i) if i > max / 2 => &head[..i],
        _ => &head,
    };
    format!("{}…", head.trim_end_matches([',', ';', ':', ' ']))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asks_the_question() {
        let m = "I moved the parser into its own module.\n\n- **Tests:** all 40 pass\n\nWant me to also update the CI path?";
        assert_eq!(one_line(m), "Want me to also update the CI path?");
    }

    #[test]
    fn otherwise_the_first_real_sentence() {
        let m = "Done! Here's what changed:\n\n## Summary\n- Moved `parse()` into [settings.rs](src/settings.rs). All tests pass.";
        assert_eq!(one_line(m), "Moved parse() into settings.rs.");
        assert_eq!(one_line("```\ncode?\n```\nThe build is fixed."), "The build is fixed.");
        assert_eq!(one_line("Done."), "Done.");
        assert_eq!(one_line(""), "");
    }

    #[test]
    fn brief_gives_context() {
        let b = brief("I fixed the parser and all 40 tests pass. The CI path is still old.\n\nShould I update it?");
        assert!(b.question);
        assert_eq!(b.headline, "Should I update it?");
        assert_eq!(b.context, "I fixed the parser and all 40 tests pass.");
        let b = brief("Done! Fixed the parser. The CI path is still old.");
        assert!(!b.question);
        assert_eq!((b.headline.as_str(), b.context.as_str()), ("Fixed the parser.", "The CI path is still old."));
    }

    #[test]
    fn plain_text_keeps_the_whole_message_readable() {
        let m = "## Plan\n\n- **One:** fix `a`\n- Two\n\n\n```\nlet x = 1;\n```\nWhich one first?";
        assert_eq!(plain_text(m), "Plan\n\n• One: fix a\n• Two\n\n    let x = 1;\nWhich one first?");
    }

    #[test]
    fn long_lines_are_cut_at_a_word() {
        let m = "word ".repeat(60);
        let l = one_line(&m);
        assert!(l.chars().count() <= LINE_MAX && l.ends_with('…') && !l.contains("wor…"), "{l}");
    }

    #[test]
    fn custom_title_wins_over_the_made_up_one() {
        let t = r#"{"type":"ai-title","aiTitle":"Folder scan"}
{"type":"user","message":"hi"}
{"type":"custom-title","customTitle":"Gym plan"}
{"type":"ai-title","aiTitle":"Later scan"}"#;
        assert_eq!(title_in(t).as_deref(), Some("Gym plan"));
        assert_eq!(title_in(r#"{"type":"ai-title","aiTitle":"Folder scan"}"#).as_deref(), Some("Folder scan"));
        assert_eq!(title_in("{}"), None);
    }

    #[test]
    fn the_title_is_found_further_back_than_one_chunk() {
        use std::io::Cursor;
        let title = r#"{"type":"custom-title","customTitle":"Old name","sessionId":"s"}"#;
        let filler = format!("{}\n", r#"{"type":"assistant","message":"lots of words here"}"#);
        let mut text = format!("{title}\n");
        for _ in 0..40 {
            text.push_str(&filler);
        }
        let len = text.len() as u64;
        // Small chunks (overlap = half a chunk, longer than the title line): the title sits many
        // chunks back and is still found
        assert_eq!(title_from_end(&mut Cursor::new(text.clone().into_bytes()), len, 160, len).as_deref(), Some("Old name"));
        // ... but not beyond the read limit
        assert_eq!(title_from_end(&mut Cursor::new(text.clone().into_bytes()), len, 160, 320), None);
        // A newer name near the end wins
        let renamed = format!("{text}{}\n", r#"{"type":"custom-title","customTitle":"New name","sessionId":"s"}"#);
        let n = renamed.len() as u64;
        assert_eq!(title_from_end(&mut Cursor::new(renamed.into_bytes()), n, 128, n).as_deref(), Some("New name"));
    }

    #[test]
    fn a_title_cut_by_a_chunk_edge_is_still_read() {
        use std::io::Cursor;
        let title = r#"{"type":"ai-title","aiTitle":"Folder scan","sessionId":"s"}"#;
        for pad in 0..80 {
            let text = format!("{}\n{title}\n{}\n", "x".repeat(pad), "y".repeat(100));
            let n = text.len() as u64;
            assert_eq!(title_from_end(&mut Cursor::new(text.into_bytes()), n, 128, n).as_deref(), Some("Folder scan"), "pad {pad}");
        }
    }
}
