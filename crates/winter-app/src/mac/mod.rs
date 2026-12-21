//! The macOS shell: menu bar item, one overlay per display, the frame loop, Preferences, launch at
//! login and the command-line modes. Ports `main.swift`, `AppDelegate.swift`, `OverlayController.swift`
//! and the per-frame half of `SnowScene.swift`.

mod app;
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
use winter_core::CursorPreset;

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
        let _app = NSApplication::sharedApplication(mtm);
        return corner::snapshot(mtm, prefix, value(&args, "--hat"));
    }
    if let Some(prefix) = value(&args, "--preferences-snapshot") {
        // Layout check: renders each Preferences tab with default settings, touching no stored settings
        let _app = NSApplication::sharedApplication(mtm);
        return prefs::snapshot_tabs(mtm, prefix);
    }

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
