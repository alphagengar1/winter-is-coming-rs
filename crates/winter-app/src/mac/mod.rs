//! The macOS shell: menu bar item, one overlay per display, the frame loop, Preferences, launch at
//! login and the command-line modes. Ports `main.swift`, `AppDelegate.swift`, `OverlayController.swift`
//! and the per-frame half of `SnowScene.swift`.

mod app;
mod awake;
mod calendar;
mod claude;
mod corner;
mod delegate;
mod host;
mod hotkeys;
mod overlay;
mod petart;
mod prefs;
pub mod scene;
mod rowlook;

use std::cell::RefCell;

use objc2::runtime::ProtocolObject;
use objc2::MainThreadMarker;
use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};
use winter_core::{CursorPreset, Season};

pub use app::App;
use delegate::Delegate;
/// The lights band of a display; the snapshot tool draws the same band
pub(crate) use overlay::strip_rect;

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// Run `f` on the app state. Returns `None` while the state is borrowed further up the stack (an
/// AppKit callback that arrived while the app was busy) or before launch.
pub fn with_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| {
        let mut guard = a.try_borrow_mut().ok()?;
        guard.as_mut().map(f)
    })
}

fn value<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
    let i = args.iter().position(|a| a == flag)?;
    args.get(i + 1).map(|s| s.as_str())
}

/// Options that change how the app starts
#[derive(Clone, Debug, Default)]
pub struct Launch {
    /// Smoke test: run for this many seconds, print statistics and quit. Touches no stored settings.
    pub smoke: Option<f64>,
    pub smoke_preset: Option<CursorPreset>,
    /// With a smoke test: read the settings from this file (never written) instead of the defaults
    pub smoke_settings: Option<String>,
    /// With a smoke test: show this season for the run, whatever the settings and the calendar say
    pub smoke_season: Option<Season>,
    /// With a smoke test: treat it as after dark for the run, whatever the clock says (fireflies)
    pub smoke_night: bool,
}

/// A season by the name the command line uses: its display name in lower case, with "valentines"
/// for Valentine's Day and "new-year" for New Year ("none" is no season)
pub(crate) fn season_named(name: &str) -> Option<Season> {
    Season::ALL.into_iter().find(|s| season_word(*s) == name)
}

/// The command line's word for a season
pub(crate) fn season_word(s: Season) -> &'static str {
    match s {
        Season::None => "none",
        Season::Winter => "winter",
        Season::Autumn => "autumn",
        Season::Spring => "spring",
        Season::Summer => "summer",
        Season::Rain => "rain",
        Season::Confetti => "confetti",
        Season::Halloween => "halloween",
        Season::Valentines => "valentines",
        Season::NewYear => "new-year",
    }
}

pub fn main(args: Vec<String>) -> i32 {
    if args.iter().any(|a| a == "--snapshot") {
        // Scripted scenes drawn off screen to PNG files. Returns before anything of the app starts:
        // no menu bar item, no windows, no Claude corner, no stored settings.
        return crate::snapshot::run(&args);
    }
    let Some(mtm) = MainThreadMarker::new() else { return 1 };
    if let Some(dir) = value(&args, "--make-icon") {
        // Used by Scripts/bundle.sh: writes the app icon as an .iconset folder
        return if crate::icon::write_iconset(dir) { 0 } else { 1 };
    }
    if args.iter().any(|a| a == "--audition") {
        // Listening test: every bell variant, then the shimmer swelling and fading. Optional volume 0...1.
        let mut audio = winter_audio::BellAudio::new();
        audio.bell_volume = value(&args, "--audition").and_then(|v| v.parse().ok()).unwrap_or(0.5);
        audio.audition();
        println!("audition finished");
        return 0;
    }
    if let Some(prefix) = value(&args, "--corner-snapshot") {
        // Look check: renders the pet in each animation and the tray with sample rows to PNG files,
        // touching no stored settings. `--hat none|tall|swap` takes the Santa cap off, puts on a test hat,
        // or tries both and puts the Santa cap back (the pictures must match a run without `--hat`).
        // `--hat <season>` (autumn, new-year, ...) puts on that season's hat.
        let _app = NSApplication::sharedApplication(mtm);
        return corner::snapshot(mtm, prefix, value(&args, "--hat"));
    }
    if let Some(prefix) = value(&args, "--preferences-snapshot") {
        // Layout check: renders each Preferences tab with default settings, touching no stored settings
        let _app = NSApplication::sharedApplication(mtm);
        return prefs::snapshot_tabs(mtm, prefix);
    }

    // `--smoke N --season NAME`: that season for this run only (a smoke run saves nothing)
    let smoke_season = match value(&args, "--season") {
        None => None,
        Some(name) => match season_named(name) {
            Some(s) => Some(s),
            None => {
                let names: Vec<&str> = Season::ALL.into_iter().map(season_word).collect();
                eprintln!("--season takes one of {}, not {name}", names.join(", "));
                return 2;
            }
        },
    };
    let launch = Launch {
        smoke: args
            .iter()
            .position(|a| a == "--smoke")
            .map(|i| args.get(i + 1).and_then(|v| v.parse().ok()).unwrap_or(8.0)),
        smoke_preset: value(&args, "--cursor").and_then(|v| match v {
            "sleigh" => Some(CursorPreset::Sleigh),
            "hat" => Some(CursorPreset::Hat),
            "none" => Some(CursorPreset::None),
            _ => None,
        }),
        smoke_settings: value(&args, "--settings").map(str::to_string),
        smoke_season,
        smoke_night: args.iter().any(|a| a == "--night"),
    };

    let ns_app = NSApplication::sharedApplication(mtm);
    let delegate = Delegate::new(mtm, launch);
    ns_app.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    ns_app.setActivationPolicy(NSApplicationActivationPolicy::Accessory); // no Dock icon
    ns_app.run();
    0
}

/// Called from `applicationDidFinishLaunching:`
pub(crate) fn install(app: App) {
    APP.with(|a| *a.borrow_mut() = Some(app));
}

/// Called from `applicationWillTerminate:`
pub(crate) fn uninstall() {
    let app = APP.with(|a| a.borrow_mut().take());
    if let Some(mut app) = app {
        app.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_season_has_a_command_line_word_and_it_reads_back() {
        for s in Season::ALL {
            let word = season_word(s);
            assert_eq!(season_named(word), Some(s));
            // Lower case, no spaces: one word on a command line
            assert!(word.chars().all(|c| c.is_ascii_lowercase() || c == '-'), "{word}");
        }
        assert_eq!(season_named("new-year"), Some(Season::NewYear));
        assert_eq!(season_named("valentines"), Some(Season::Valentines));
        assert_eq!(season_named("none"), Some(Season::None));
    }

    #[test]
    fn other_words_are_not_seasons() {
        for word in ["", "Winter", "newyear", "new year", "fall", "tall", "swap"] {
            assert_eq!(season_named(word), None, "{word}");
        }
    }
}
