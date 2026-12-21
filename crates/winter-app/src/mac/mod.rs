//! The macOS shell: menu bar item, one overlay per display, the frame loop, Preferences, launch at
//! login and the command-line modes. Ports `main.swift`, `AppDelegate.swift`, `OverlayController.swift`
//! and the per-frame half of `SnowScene.swift`.

mod app;
mod awake;
mod claude;
mod corner;
mod delegate;
mod host;
mod hotkeys;
mod overlay;
mod petart;
mod prefs;
mod rowlook;

use std::cell::RefCell;

use objc2::runtime::ProtocolObject;
use objc2::MainThreadMarker;
use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};
use winter_core::CursorPreset;

pub use app::App;
use delegate::Delegate;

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
}

pub fn main(args: Vec<String>) -> i32 {
    let Some(mtm) = MainThreadMarker::new() else { return 1 };
    if args.iter().any(|a| a == "--snapshot") {
        return app::snapshot_unsupported();
    }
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
        // touching no stored settings
        let _app = NSApplication::sharedApplication(mtm);
        return corner::snapshot(mtm, prefix);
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
