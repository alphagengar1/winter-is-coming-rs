//! Cursor tracking (`Festive/CursorTracker.swift`).
//!
//! It only reads state (`NSEvent.mouseLocation`, pressed buttons, time since the last key press). It
//! installs no event tap or monitor, needs no permission, and cannot delay or swallow an event.

use crate::cursor::{CursorMotion, TYPING_HOLD};
use objc2_app_kit::NSEvent;
use objc2_core_graphics::{CGEventSource, CGEventSourceStateID, CGEventType};

pub struct CursorTracker {
    motion: CursorMotion,
    typing: bool,
    typing_acc: f64,
}

impl Default for CursorTracker {
    fn default() -> Self {
        Self::new()
    }
}

impl CursorTracker {
    pub fn new() -> Self {
        let p = NSEvent::mouseLocation();
        Self { motion: CursorMotion::at(p.x, p.y), typing: false, typing_acc: 0.0 }
    }

    /// Read the mouse and update velocity. Call once per frame.
    pub fn update(&mut self, dt: f64) {
        let p = NSEvent::mouseLocation();
        self.typing_acc += dt;
        if self.typing_acc >= 0.1 {
            self.typing_acc = 0.0;
            let since = CGEventSource::seconds_since_last_event_type(
                CGEventSourceStateID::CombinedSessionState,
                CGEventType::KeyDown,
            );
            self.typing = since < TYPING_HOLD;
        }
        self.motion.update(dt, p.x, p.y);
    }

    /// Feed a scripted position instead of the real cursor (snapshot tool).
    pub fn update_scripted(&mut self, dt: f64, x: f64, y: f64) {
        self.motion.update(dt, x, y);
    }

    /// Position and smoothed velocity, global coordinates.
    pub fn motion(&self) -> CursorMotion {
        self.motion
    }
    pub fn x(&self) -> f64 {
        self.motion.x
    }
    pub fn y(&self) -> f64 {
        self.motion.y
    }
    pub fn speed(&self) -> f64 {
        self.motion.speed()
    }

    /// True for a moment after each key press, so effects can step back while the user types.
    pub fn typing(&self) -> bool {
        self.typing
    }

    /// Any mouse button is down (a window may be dragged).
    pub fn mouse_down() -> bool {
        NSEvent::pressedMouseButtons() != 0
    }
}
