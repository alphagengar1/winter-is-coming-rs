//! The Claude plan's usage limits: how full the 5-hour window and the weekly window are, and when
//! each resets.
//!
//! Two places on disk hold these numbers, and neither is asked for over the network:
//!
//! - `~/Library/Application Support/WinterIsComing/limits.json`, written by the user's Claude Code
//!   status line script from the `rate_limits` object Claude Code hands it (documented; fresh after
//!   every reply in a terminal session). Shape: `{"at": <epoch s>, "rate_limits": {"five_hour":
//!   {"used_percentage": 23.5, "resets_at": <epoch s>}, "seven_day": {...}}}`.
//! - `~/.claude.json`, where Claude Code keeps the last answer it got for `/usage` under
//!   `cachedUsageUtilization` (not documented; only as fresh as the last `/usage`).
//!
//! The newer of the two wins. A window that is missing, or whose reset time has passed, is not shown.
//! The weekly limit for one model is only in the second file, so it can be older than the rest.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// One window of the plan's limits
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Window {
    /// How much is used, 0 to 100
    pub percent: f64,
    /// When the window resets, in seconds since 1970
    pub resets_at: f64,
}

/// The weekly limit for one model alone (Claude Code's `/usage` shows it; the status line does not
/// get it, so it is only as fresh as the last `/usage`)
#[derive(Clone, Debug, PartialEq)]
pub struct Scoped {
    /// The model's name, such as "Fable"
    pub name: String,
    pub window: Window,
    /// When this number was read from Claude, in seconds since 1970
    pub as_of: f64,
}

/// The limits as last seen. A window that is `None` had not started, or the plan has none.
#[derive(Clone, Debug, PartialEq)]
pub struct Limits {
    pub five_hour: Option<Window>,
    pub week: Option<Window>,
    /// The weekly limit for one model, when the plan has one
    pub model: Option<Scoped>,
    /// When `five_hour` and `week` were read from Claude, in seconds since 1970
    pub as_of: f64,
}

/// How close a window is to its limit
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    /// Under 75%
    Ok,
    /// 75% to under 90%
    Warm,
    /// 90% and up
    Hot,
}

pub fn level(percent: f64) -> Level {
    if percent >= 90.0 {
        Level::Hot
    } else if percent >= 75.0 {
        Level::Warm
    } else {
        Level::Ok
    }
}

/// One line of the limits bubble
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    /// "5h", "Week", or a model's name such as "Fable"
    pub label: String,
    /// 0 to 100
    pub percent: f64,
    pub level: Level,
    /// "resets in 2h 10m"
    pub note: String,
}

/// What the limits bubble shows
#[derive(Clone, Debug, PartialEq)]
pub struct View {
    /// One line per window that is running, in this order: 5h, Week, then the one-model week when it
    /// differs from Week
    pub lines: Vec<Line>,
    /// "as of 3h ago" when the numbers are old, or the one thing to say when there are no lines
    pub footnote: Option<String>,
}

/// Numbers older than this get an "as of" footnote
pub const STALE_AFTER: f64 = 15.0 * 60.0;
/// The hint shown before any numbers have been seen
pub const NO_DATA: &str = "No limit numbers yet";
/// Shown when numbers are known but no window is running
pub const NONE_RUNNING: &str = "No limit running";

/// The limits from the file the status line script writes
pub fn parse_statusline_file(text: &str) -> Option<Limits> {
    let v: serde_json::Value = serde_json::from_str(text).ok()?;
    let as_of = v.get("at")?.as_f64()?;
    let rl = v.get("rate_limits")?;
    let window = |k: &str| {
        let w = rl.get(k)?;
        Some(Window { percent: w.get("used_percentage")?.as_f64()?.clamp(0.0, 100.0), resets_at: w.get("resets_at")?.as_f64()? })
    };
    Some(Limits { five_hour: window("five_hour"), week: window("seven_day"), model: None, as_of })
}

/// The limits from Claude Code's own `~/.claude.json`
pub fn parse_claude_cache(text: &str) -> Option<Limits> {
    let v: serde_json::Value = serde_json::from_str(text).ok()?;
    let c = v.get("cachedUsageUtilization")?;
    let as_of = c.get("fetchedAtMs")?.as_f64()? / 1000.0;
    let u = c.get("utilization")?;
    let window = |k: &str| {
        let w = u.get(k)?;
        let percent = w.get("utilization_precise").and_then(|p| p.as_f64()).or_else(|| w.get("utilization")?.as_f64())?;
        let resets_at = parse_iso(w.get("resets_at")?.as_str()?)?;
        Some(Window { percent: percent.clamp(0.0, 100.0), resets_at })
    };
    // The weekly limit for one model: the first entry of that kind that names a model
    let model = u.get("limits").and_then(|l| l.as_array()).and_then(|list| {
        list.iter().find_map(|e| {
            if e.get("kind")?.as_str()? != "weekly_scoped" {
                return None;
            }
            let name = e.get("scope")?.get("model")?.get("display_name")?.as_str()?.trim();
            let percent = e.get("percent_precise").and_then(|p| p.as_f64()).or_else(|| e.get("percent")?.as_f64())?;
            let resets_at = parse_iso(e.get("resets_at")?.as_str()?)?;
            (!name.is_empty()).then(|| Scoped { name: name.to_string(), window: Window { percent: percent.clamp(0.0, 100.0), resets_at }, as_of })
        })
    });
    Some(Limits { five_hour: window("five_hour"), week: window("seven_day"), model, as_of })
}

/// Seconds since 1970 for a time like `2026-12-22T02:00:00+00:00`, `...00.123Z` or `...-08:00`
pub fn parse_iso(s: &str) -> Option<f64> {
    let b = s.as_bytes();
    if b.len() < 19 || b[4] != b'-' || b[7] != b'-' || (b[10] != b'T' && b[10] != b' ') || b[13] != b':' || b[16] != b':' {
        return None;
    }
    let num = |r: std::ops::Range<usize>| s.get(r)?.parse::<i64>().ok();
    let (y, mo, d) = (num(0..4)?, num(5..7)?, num(8..10)?);
    let (h, mi, sec) = (num(11..13)?, num(14..16)?, num(17..19)?);
    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) || h > 23 || mi > 59 || sec > 60 {
        return None;
    }
    let mut rest = &s[19..];
    let mut frac = 0.0;
    if let Some(r) = rest.strip_prefix('.') {
        let n = r.bytes().take_while(u8::is_ascii_digit).count();
        frac = format!("0.{}", &r[..n]).parse::<f64>().ok()?;
        rest = &r[n..];
    }
    let offset = match rest {
        "" | "Z" | "z" => 0,
        _ => {
            let sign = match rest.as_bytes()[0] {
                b'+' => 1,
                b'-' => -1,
                _ => return None,
            };
            let digits: String = rest[1..].chars().filter(|c| *c != ':').collect();
            if digits.len() != 4 {
                return None;
            }
            let (oh, om) = (digits[..2].parse::<i64>().ok()?, digits[2..].parse::<i64>().ok()?);
            sign * (oh * 3600 + om * 60)
        }
    };
    // Days from 1970-01-01 to y-mo-d (proleptic Gregorian)
    let y2 = if mo <= 2 { y - 1 } else { y };
    let era = y2.div_euclid(400);
    let yoe = y2.rem_euclid(400);
    let doy = (153 * (if mo > 2 { mo - 3 } else { mo + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some((days * 86_400 + h * 3600 + mi * 60 + sec - offset) as f64 + frac)
}

/// Two readings as one: the 5-hour and weekly windows from the newer reading, and the one-model week
/// from whichever reading has the newer one
pub fn merge(a: Option<Limits>, b: Option<Limits>) -> Option<Limits> {
    match (a, b) {
        (Some(a), Some(b)) => {
            let (new, old) = if b.as_of > a.as_of { (b, a) } else { (a, b) };
            let model = match (new.model, old.model) {
                (Some(x), Some(y)) => Some(if y.as_of > x.as_of { y } else { x }),
                (x, y) => x.or(y),
            };
            Some(Limits { model, ..new })
        }
        (a, b) => a.or(b),
    }
}

/// "45m", "2h 10m", "1d 9h" (rounded up to the minute, never "0m")
pub fn span(seconds: f64) -> String {
    let m = (seconds.max(0.0) / 60.0).ceil().max(1.0) as u64;
    let (d, h, min) = (m / 1440, (m % 1440) / 60, m % 60);
    if d > 0 {
        if h > 0 { format!("{d}d {h}h") } else { format!("{d}d") }
    } else if h > 0 {
        if min > 0 { format!("{h}h {min}m") } else { format!("{h}h") }
    } else {
        format!("{min}m")
    }
}

/// The line for a window that is running at `now`. A window that is missing (not started, or the
/// plan has none) or whose reset time has passed gets no line.
fn line(label: &str, w: Option<Window>, now: f64) -> Option<Line> {
    let w = w.filter(|w| w.resets_at > now)?;
    Some(Line { label: label.to_string(), percent: w.percent, level: level(w.percent), note: format!("resets in {}", span(w.resets_at - now)) })
}

/// The one-model week, when it is running and its number differs from the week's by a point or more
fn model_shown(l: &Limits, now: f64) -> Option<&Scoped> {
    let m = l.model.as_ref().filter(|m| m.window.resets_at > now)?;
    let week = l.week.filter(|w| w.resets_at > now);
    week.is_none_or(|w| (w.percent - m.window.percent).abs() >= 1.0).then_some(m)
}

/// What to show for `l` at time `now`
pub fn view(l: Option<&Limits>, now: f64) -> View {
    let Some(l) = l else {
        return View { lines: Vec::new(), footnote: Some(NO_DATA.to_string()) };
    };
    let age = now - l.as_of;
    let old = (age > STALE_AFTER).then(|| format!("as of {} ago", span(age)));
    let model = model_shown(l, now);
    let lines: Vec<Line> = [line("5h", l.five_hour, now), line("Week", l.week, now), model.and_then(|m| line(&m.name, Some(m.window), now))]
        .into_iter()
        .flatten()
        .collect();
    // The one-model week comes from `/usage` alone, so it can be old while the rest is fresh
    let model_old = model.filter(|m| now - m.as_of > STALE_AFTER).map(|m| format!("{} as of {} ago", m.name, span(now - m.as_of)));
    let footnote = match (lines.is_empty(), old) {
        (true, Some(old)) => Some(format!("{NONE_RUNNING}, {old}")),
        (true, None) => Some(NONE_RUNNING.to_string()),
        (false, Some(old)) => Some(old),
        (false, None) => model_old,
    };
    View { lines, footnote }
}

/// One bar of the gauge beside the pet
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GaugeBar {
    /// 0 to 100
    pub percent: f64,
    pub level: Level,
}

/// The gauge's bars, top to bottom: one per line of [`view`] (so one to three), or a single empty
/// bar when no window is running, so the gauge is always there to click
pub fn gauge(l: Option<&Limits>, now: f64) -> Vec<GaugeBar> {
    let bars: Vec<GaugeBar> = view(l, now).lines.iter().map(|x| GaugeBar { percent: x.percent, level: x.level }).collect();
    if bars.is_empty() {
        vec![GaugeBar { percent: 0.0, level: Level::Ok }]
    } else {
        bars
    }
}

/// How many of a bar's `n` cells are lit for `percent`: the nearest cell, but never empty once
/// anything is used and never full before 100%
pub fn cells(percent: f64, n: usize) -> usize {
    if n == 0 || percent <= 0.0 {
        return 0;
    }
    if percent >= 100.0 {
        return n;
    }
    let lit = (percent * n as f64 / 100.0).round() as usize;
    lit.clamp(1, n.saturating_sub(1).max(1))
}

/// One line for the menu bar menu: "Claude limits: 5h 42% · week 24%"
pub fn menu_line(l: Option<&Limits>, now: f64) -> String {
    let v = view(l, now);
    if v.lines.is_empty() {
        return format!("Claude limits: {}", v.footnote.unwrap_or_default().to_lowercase());
    }
    let parts: Vec<String> = v.lines.iter().map(|x| format!("{} {:.0}%", x.label.to_lowercase(), x.percent)).collect();
    match v.footnote {
        Some(f) => format!("Claude limits: {} ({f})", parts.join(" · ")),
        None => format!("Claude limits: {}", parts.join(" · ")),
    }
}

/// How often `~/.claude.json` is looked at (it is rewritten often, and is a few hundred KB)
const CACHE_EVERY: f64 = 60.0;

/// Reads the two files, each only when it has changed
pub struct Reader {
    file: PathBuf,
    cache: PathBuf,
    file_seen: Option<SystemTime>,
    cache_seen: Option<SystemTime>,
    cache_checked: f64,
    from_file: Option<Limits>,
    from_cache: Option<Limits>,
}

impl Reader {
    /// The reader for the real files under `home`
    pub fn new(home: &Path) -> Reader {
        Reader::at(home.join("Library/Application Support/WinterIsComing/limits.json"), home.join(".claude.json"))
    }

    pub fn at(file: PathBuf, cache: PathBuf) -> Reader {
        Reader { file, cache, file_seen: None, cache_seen: None, cache_checked: f64::NEG_INFINITY, from_file: None, from_cache: None }
    }

    /// Look at the files again. Returns whether the limits changed. `now` is seconds since 1970.
    pub fn poll(&mut self, now: f64) -> bool {
        let before = self.limits();
        let changed = |p: &Path, seen: &mut Option<SystemTime>| {
            let m = std::fs::metadata(p).and_then(|m| m.modified()).ok();
            let c = m.is_some() && m != *seen;
            if c {
                *seen = m;
            }
            c
        };
        if changed(&self.file, &mut self.file_seen) {
            if let Some(l) = std::fs::read_to_string(&self.file).ok().and_then(|t| parse_statusline_file(&t)) {
                self.from_file = Some(l);
            }
        }
        if now - self.cache_checked >= CACHE_EVERY {
            self.cache_checked = now;
            if changed(&self.cache, &mut self.cache_seen) {
                if let Some(l) = std::fs::read_to_string(&self.cache).ok().and_then(|t| parse_claude_cache(&t)) {
                    self.from_cache = Some(l);
                }
            }
        }
        self.limits() != before
    }

    /// The newest reading so far
    pub fn limits(&self) -> Option<Limits> {
        merge(self.from_file.clone(), self.from_cache.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: f64 = 1_800_000_000.0;

    #[test]
    fn reads_the_status_line_file() {
        let t = r#"{"at": 1800000000, "rate_limits": {"five_hour": {"used_percentage": 23.5, "resets_at": 1800007800}, "seven_day": {"used_percentage": 41.2, "resets_at": 1800400000}}}"#;
        let l = parse_statusline_file(t).unwrap();
        assert_eq!(l.five_hour, Some(Window { percent: 23.5, resets_at: 1_800_007_800.0 }));
        assert_eq!(l.week, Some(Window { percent: 41.2, resets_at: 1_800_400_000.0 }));
        assert_eq!(l.as_of, NOW);
    }

    #[test]
    fn a_window_can_be_missing_in_the_status_line_file() {
        let l = parse_statusline_file(r#"{"at": 5, "rate_limits": {"seven_day": {"used_percentage": 9, "resets_at": 99}}}"#).unwrap();
        assert_eq!(l.five_hour, None);
        assert_eq!(l.week, Some(Window { percent: 9.0, resets_at: 99.0 }));
        assert_eq!(parse_statusline_file("{}"), None);
        assert_eq!(parse_statusline_file("not json"), None);
        assert_eq!(parse_statusline_file(r#"{"at": 5}"#), None);
    }

    #[test]
    fn reads_claude_codes_cache() {
        let t = r#"{"other": 1, "cachedUsageUtilization": {"fetchedAtMs": 1800000000000, "utilization": {
            "five_hour": null,
            "seven_day": {"utilization": 24, "utilization_precise": 23.1, "resets_at": "2026-12-22T02:00:00+00:00"},
            "seven_day_opus": null}}}"#;
        let l = parse_claude_cache(t).unwrap();
        assert_eq!(l.five_hour, None);
        assert_eq!(l.week, Some(Window { percent: 23.1, resets_at: 1_797_904_800.0 }));
        assert_eq!(l.model, None);
        assert_eq!(l.as_of, NOW);
        assert_eq!(parse_claude_cache(r#"{"numStartups": 3}"#), None);
    }

    #[test]
    fn the_cache_holds_the_one_model_week() {
        let t = r#"{"cachedUsageUtilization": {"fetchedAtMs": 1800000000000, "utilization": {
            "seven_day": {"utilization": 37, "utilization_precise": 36.2, "resets_at": "2026-12-22T02:00:00+00:00"},
            "limits": [
              {"kind": "weekly_all", "percent": 37, "percent_precise": 36.2, "resets_at": "2026-12-22T02:00:00+00:00", "scope": null},
              {"kind": "weekly_scoped", "percent": 55, "percent_precise": 54.1, "resets_at": "2026-12-22T02:00:00+00:00",
               "scope": {"model": {"id": null, "display_name": "Fable"}, "surface": null}}]}}}"#;
        let l = parse_claude_cache(t).unwrap();
        let fable = Scoped { name: "Fable".into(), window: Window { percent: 54.1, resets_at: 1_797_904_800.0 }, as_of: NOW };
        assert_eq!(l.model, Some(fable));
        assert_eq!(l.week.unwrap().percent, 36.2);
        // A scoped entry that names no model is skipped
        let t = r#"{"cachedUsageUtilization": {"fetchedAtMs": 1, "utilization": {"limits": [{"kind": "weekly_scoped", "percent": 5, "resets_at": "2026-12-22T02:00:00Z", "scope": {"model": null}}]}}}"#;
        assert_eq!(parse_claude_cache(t).unwrap().model, None);
    }

    #[test]
    fn the_cache_falls_back_to_the_whole_percent() {
        let t = r#"{"cachedUsageUtilization": {"fetchedAtMs": 1000, "utilization": {"five_hour": {"utilization": 60, "resets_at": "1970-01-01T05:00:00Z"}}}}"#;
        assert_eq!(parse_claude_cache(t).unwrap().five_hour, Some(Window { percent: 60.0, resets_at: 18_000.0 }));
    }

    #[test]
    fn iso_times() {
        assert_eq!(parse_iso("1970-01-01T00:00:00Z"), Some(0.0));
        assert_eq!(parse_iso("2026-12-22T02:00:00+00:00"), Some(1_797_904_800.0));
        assert_eq!(parse_iso("2026-12-21T18:00:00-08:00"), Some(1_797_904_800.0));
        assert_eq!(parse_iso("2026-12-22T07:30:00+05:30"), Some(1_797_904_800.0));
        assert_eq!(parse_iso("2026-12-22T02:00:00.500Z"), Some(1_797_904_800.5));
        assert_eq!(parse_iso("2024-02-29T12:00:00Z"), Some(1_709_208_000.0));
        assert_eq!(parse_iso("2026-12-22"), None);
        assert_eq!(parse_iso("2026-13-22T02:00:00Z"), None);
        assert_eq!(parse_iso("2026-12-22T02:00:00+0"), None);
        assert_eq!(parse_iso("garbage-of-nineteen-c"), None);
    }

    #[test]
    fn the_newer_reading_wins() {
        let old = Limits { five_hour: None, week: None, model: None, as_of: 10.0 };
        let new = Limits { five_hour: Some(Window { percent: 5.0, resets_at: 50.0 }), week: None, model: None, as_of: 20.0 };
        assert_eq!(merge(Some(old.clone()), Some(new.clone())), Some(new.clone()));
        assert_eq!(merge(Some(new.clone()), Some(old.clone())), Some(new.clone()));
        assert_eq!(merge(None, Some(old.clone())), Some(old.clone()));
        assert_eq!(merge(Some(old.clone()), None), Some(old));
        assert_eq!(merge(None, None), None);
    }

    #[test]
    fn the_one_model_week_survives_a_newer_reading_without_it() {
        let fable = Scoped { name: "Fable".into(), window: Window { percent: 54.0, resets_at: NOW + 9.0 }, as_of: 10.0 };
        let cache = Limits { five_hour: None, week: Some(Window { percent: 30.0, resets_at: NOW + 9.0 }), model: Some(fable.clone()), as_of: 10.0 };
        let file = Limits { five_hour: None, week: Some(Window { percent: 36.0, resets_at: NOW + 9.0 }), model: None, as_of: 20.0 };
        let m = merge(Some(cache.clone()), Some(file.clone())).unwrap();
        assert_eq!((m.week.unwrap().percent, m.as_of, m.model.clone()), (36.0, 20.0, Some(fable.clone())));
        assert_eq!(merge(Some(file), Some(cache)), Some(m));
    }

    #[test]
    fn spans() {
        assert_eq!(span(0.0), "1m");
        assert_eq!(span(59.0), "1m");
        assert_eq!(span(45.0 * 60.0), "45m");
        assert_eq!(span(3600.0), "1h");
        assert_eq!(span(2.0 * 3600.0 + 10.0 * 60.0), "2h 10m");
        assert_eq!(span(86_400.0), "1d");
        assert_eq!(span(86_400.0 + 9.0 * 3600.0 + 120.0), "1d 9h");
        assert_eq!(span(-5.0), "1m");
    }

    #[test]
    fn levels() {
        assert_eq!(level(0.0), Level::Ok);
        assert_eq!(level(74.9), Level::Ok);
        assert_eq!(level(75.0), Level::Warm);
        assert_eq!(level(89.9), Level::Warm);
        assert_eq!(level(90.0), Level::Hot);
        assert_eq!(level(100.0), Level::Hot);
    }

    #[test]
    fn the_view_of_fresh_numbers() {
        let l = Limits {
            five_hour: Some(Window { percent: 42.0, resets_at: NOW + 2.0 * 3600.0 + 600.0 }),
            week: Some(Window { percent: 91.0, resets_at: NOW + 86_400.0 + 9.0 * 3600.0 }),
            model: None,
            as_of: NOW - 30.0,
        };
        let v = view(Some(&l), NOW);
        assert_eq!(v.lines[0], Line { label: "5h".into(), percent: 42.0, level: Level::Ok, note: "resets in 2h 10m".into() });
        assert_eq!(v.lines[1], Line { label: "Week".into(), percent: 91.0, level: Level::Hot, note: "resets in 1d 9h".into() });
        assert_eq!(v.footnote, None);
        assert_eq!(menu_line(Some(&l), NOW), "Claude limits: 5h 42% · week 91%");
    }

    #[test]
    fn a_window_that_has_reset_or_is_missing_gets_no_line() {
        let week = Some(Window { percent: 35.0, resets_at: NOW + 3600.0 });
        let l = Limits { five_hour: Some(Window { percent: 80.0, resets_at: NOW - 1.0 }), week, model: None, as_of: NOW - 60.0 };
        let v = view(Some(&l), NOW);
        assert_eq!(v.lines, [Line { label: "Week".into(), percent: 35.0, level: Level::Ok, note: "resets in 1h".into() }]);
        assert_eq!(menu_line(Some(&l), NOW), "Claude limits: week 35%");

        let none = Limits { five_hour: None, week: None, model: None, as_of: NOW - 60.0 };
        let v = view(Some(&none), NOW);
        assert!(v.lines.is_empty());
        assert_eq!(v.footnote.as_deref(), Some("No limit running"));
        assert_eq!(menu_line(Some(&none), NOW), "Claude limits: no limit running");
        let old = Limits { as_of: NOW - 7200.0, ..none };
        assert_eq!(view(Some(&old), NOW).footnote.as_deref(), Some("No limit running, as of 2h ago"));
    }

    #[test]
    fn old_numbers_say_how_old() {
        let l = Limits { five_hour: None, week: Some(Window { percent: 24.0, resets_at: NOW + 3600.0 }), model: None, as_of: NOW - 3.0 * 3600.0 };
        assert_eq!(view(Some(&l), NOW).footnote.as_deref(), Some("as of 3h ago"));
        assert_eq!(menu_line(Some(&l), NOW), "Claude limits: week 24% (as of 3h ago)");
        let fresh = Limits { as_of: NOW - STALE_AFTER, ..l };
        assert_eq!(view(Some(&fresh), NOW).footnote, None);
    }

    #[test]
    fn the_one_model_week_gets_its_own_line_when_it_differs() {
        let week = Some(Window { percent: 36.2, resets_at: NOW + 3600.0 });
        let fable = |percent: f64, as_of: f64| Some(Scoped { name: "Fable".into(), window: Window { percent, resets_at: NOW + 3600.0 }, as_of });
        let l = Limits { five_hour: None, week, model: fable(54.1, NOW - 60.0), as_of: NOW - 60.0 };
        let v = view(Some(&l), NOW);
        assert_eq!(v.lines.len(), 2);
        assert_eq!(v.lines[1], Line { label: "Fable".into(), percent: 54.1, level: Level::Ok, note: "resets in 1h".into() });
        assert_eq!(v.footnote, None);
        assert_eq!(menu_line(Some(&l), NOW), "Claude limits: week 36% · fable 54%");
        assert_eq!(gauge(Some(&l), NOW), [GaugeBar { percent: 36.2, level: Level::Ok }, GaugeBar { percent: 54.1, level: Level::Ok }]);

        // Fresh week, old one-model number: the footnote names it
        let l = Limits { model: fable(54.1, NOW - 2.0 * 3600.0), ..l };
        assert_eq!(view(Some(&l), NOW).footnote.as_deref(), Some("Fable as of 2h ago"));
        // The same number as the week (within a point): no extra line
        let same = Limits { model: fable(36.9, NOW), ..l.clone() };
        assert_eq!(view(Some(&same), NOW).lines.len(), 1);
        // Its reset time has passed: gone
        let gone = Limits { model: Some(Scoped { name: "Fable".into(), window: Window { percent: 54.0, resets_at: NOW - 1.0 }, as_of: NOW }), ..l.clone() };
        assert_eq!(view(Some(&gone), NOW).lines.len(), 1);
        // No week running: the one-model line still shows
        let alone = Limits { week: None, ..l };
        assert_eq!(view(Some(&alone), NOW).lines.len(), 1);
    }

    #[test]
    fn gauge_cells() {
        assert_eq!(cells(0.0, 10), 0);
        assert_eq!(cells(0.4, 10), 1);
        assert_eq!(cells(4.0, 10), 1);
        assert_eq!(cells(14.9, 10), 1);
        assert_eq!(cells(15.0, 10), 2);
        assert_eq!(cells(35.0, 10), 4);
        assert_eq!(cells(34.0, 10), 3);
        assert_eq!(cells(96.0, 10), 9);
        assert_eq!(cells(99.9, 10), 9);
        assert_eq!(cells(100.0, 10), 10);
        assert_eq!(cells(150.0, 10), 10);
        assert_eq!(cells(50.0, 0), 0);
        assert_eq!(cells(50.0, 1), 1);
    }

    #[test]
    fn the_gauge_has_a_bar_per_running_window() {
        let empty = GaugeBar { percent: 0.0, level: Level::Ok };
        assert_eq!(gauge(None, NOW), [empty]);
        let l = Limits {
            five_hour: Some(Window { percent: 80.0, resets_at: NOW - 1.0 }),
            week: Some(Window { percent: 92.0, resets_at: NOW + 60.0 }),
            model: None,
            as_of: NOW,
        };
        assert_eq!(gauge(Some(&l), NOW), [GaugeBar { percent: 92.0, level: Level::Hot }]);
        let both = Limits { five_hour: Some(Window { percent: 80.0, resets_at: NOW + 1.0 }), ..l.clone() };
        assert_eq!(gauge(Some(&both), NOW), [GaugeBar { percent: 80.0, level: Level::Warm }, GaugeBar { percent: 92.0, level: Level::Hot }]);
        let none = Limits { week: None, ..l };
        assert_eq!(gauge(Some(&none), NOW), [empty]);
    }

    #[test]
    fn nothing_known_yet() {
        let v = view(None, NOW);
        assert!(v.lines.is_empty());
        assert_eq!(v.footnote.as_deref(), Some(NO_DATA));
        assert_eq!(menu_line(None, NOW), "Claude limits: no limit numbers yet");
    }

    #[test]
    fn the_reader_picks_up_changes_and_the_newer_file() {
        let dir = std::env::temp_dir().join(format!("winter-limits-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (file, cache) = (dir.join("limits.json"), dir.join("claude.json"));
        let mut r = Reader::at(file.clone(), cache.clone());
        assert!(!r.poll(NOW));
        assert_eq!(r.limits(), None);

        std::fs::write(&cache, r#"{"cachedUsageUtilization": {"fetchedAtMs": 1000000, "utilization": {"seven_day": {"utilization": 24, "resets_at": "2026-12-22T02:00:00Z"}}}}"#).unwrap();
        assert!(r.poll(NOW + 100.0));
        assert_eq!(r.limits().unwrap().week.unwrap().percent, 24.0);
        assert!(!r.poll(NOW + 200.0)); // nothing changed

        std::fs::write(&file, r#"{"at": 2000, "rate_limits": {"five_hour": {"used_percentage": 7, "resets_at": 9000}}}"#).unwrap();
        assert!(r.poll(NOW + 201.0));
        let l = r.limits().unwrap();
        assert_eq!((l.as_of, l.five_hour.unwrap().percent, l.week), (2000.0, 7.0, None));

        // A broken write keeps the last good reading
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(&file, "{").unwrap();
        assert!(!r.poll(NOW + 202.0));
        assert_eq!(r.limits().unwrap().as_of, 2000.0);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
