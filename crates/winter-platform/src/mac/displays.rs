//! Displays in global coordinates (`NSScreen.displayInfo`, `OverlayController.currentDisplays`).

use objc2::rc::Retained;
use objc2::MainThreadMarker;
use objc2_app_kit::NSScreen;
use objc2_core_graphics::{CGDisplayBounds, CGMainDisplayID};
use objc2_foundation::{ns_string, NSNumber};
use winter_core::{DisplayInfo, Rect};

/// Height of the display that carries the global origin; used to flip between the window server's
/// top-left coordinates and AppKit's bottom-left ones.
pub fn primary_display_height() -> f64 {
    CGDisplayBounds(CGMainDisplayID()).size.height
}

/// The CoreGraphics display ID of a screen, stable while the display stays connected.
pub fn screen_display_id(screen: &NSScreen) -> i64 {
    let desc = screen.deviceDescription();
    desc.objectForKey(ns_string!("NSScreenNumber"))
        .and_then(|o| o.downcast::<NSNumber>().ok())
        .map(|n| n.as_i64())
        .unwrap_or(0)
}

fn info(screen: &NSScreen) -> DisplayInfo {
    let f = screen.frame();
    // What covers the top of the display (the menu bar): frame top minus visible-frame top
    let v = screen.visibleFrame();
    let inset = (f.origin.y + f.size.height) - (v.origin.y + v.size.height);
    DisplayInfo::new(screen_display_id(screen), Rect::new(f.origin.x, f.origin.y, f.size.width, f.size.height)).with_top_inset(inset)
}

/// Every connected display, primary first, in global coordinates (origin bottom-left of the primary,
/// y up). Call again after [`SystemEvent::DisplaysChanged`](super::events::SystemEvent::DisplaysChanged).
pub fn displays(mtm: MainThreadMarker) -> Vec<DisplayInfo> {
    let mut v = Vec::new();
    displays_into(mtm, &mut v);
    v
}

/// Like [`displays`], into a reused buffer.
pub fn displays_into(mtm: MainThreadMarker, out: &mut Vec<DisplayInfo>) {
    out.clear();
    for s in NSScreen::screens(mtm).iter() {
        out.push(info(&s));
    }
}

/// The screen with this display ID, if connected.
pub fn screen_for(mtm: MainThreadMarker, id: i64) -> Option<Retained<NSScreen>> {
    NSScreen::screens(mtm).iter().find(|s| screen_display_id(s) == id)
}

/// Height macOS reserves at the bottom of this display for an always-shown Dock.
pub fn reserved_bottom(mtm: MainThreadMarker, id: i64) -> f64 {
    screen_for(mtm, id).map(|s| s.visibleFrame().origin.y - s.frame().origin.y).unwrap_or(0.0)
}
