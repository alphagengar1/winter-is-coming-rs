//! macOS platform tracking for WinterIsComing.
//!
//! Ports `WindowSource.swift`, `DockTracker.swift`, `Power.swift`, `Festive/CursorTracker.swift` and the
//! display, Space and suspend logic of `AppDelegate.swift` / `OverlayController.swift`.
//!
//! Every coordinate this crate hands out is in winter-core global coordinates: origin at the bottom-left
//! of the primary display, y up, in points.
//!
//! The crate has two layers:
//! - pure logic (`poll`, `windows`, `dock`, `cursor`, `power`, `displays`) that builds and is tested on
//!   any OS;
//! - thin macOS wrappers in [`mac`] (only on `target_os = "macos"`) that read the system and feed the
//!   pure logic.

pub mod cursor;
pub mod displays;
pub mod dock;
pub mod poll;
pub mod power;
pub mod windows;

#[cfg(target_os = "macos")]
pub mod mac;

pub use cursor::CursorMotion;
pub use displays::flip_top_left;
pub use dock::{dock_snow_rect, DockEdge, DockPlacement};
pub use poll::PollScheduler;
pub use power::{PowerState, SuspendReasons, ThermalState};
pub use windows::{classify_vanish, RawWindow, WindowList, WindowSource, DECISION_WINDOW, SPACE_CHANGE_GRACE};

pub use winter_core::{DisplayInfo, Rect, VanishDecision, WindowInfo};

#[cfg(target_os = "macos")]
pub use mac::{
    cursor::CursorTracker, displays::displays, displays::displays_into, displays::primary_display_height,
    dock::DockTracker, events::SystemEvent, events::SystemEvents, power::read_power,
    windows::SystemWindowSource,
};
