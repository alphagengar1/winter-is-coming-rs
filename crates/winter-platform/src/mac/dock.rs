//! Find the Dock through the Accessibility API (`DockTracker.swift`). Needs Accessibility permission;
//! without it the Dock simply carries no snow.

use std::ptr::NonNull;

use objc2::MainThreadMarker;
use objc2_app_kit::NSRunningApplication;
use objc2_application_services::{
    kAXTrustedCheckOptionPrompt, AXError, AXIsProcessTrusted, AXIsProcessTrustedWithOptions, AXUIElement, AXValue,
    AXValueType,
};
use objc2_core_foundation::{CFArray, CFBoolean, CFDictionary, CFRetained, CFString, CFType, CGPoint, CGSize};
use objc2_foundation::ns_string;
use winter_core::{DisplayInfo, Rect};

use crate::dock::{dock_snow_rect, DockPlacement};

/// Why the Dock could not be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DockError {
    NoPermission,
    ProcessNotFound,
    ChildrenUnreadable(i32),
    NoList,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Status {
    Unknown,
    Found(DockPlacement),
    Hidden,
    Failed(DockError),
}

pub struct DockTracker {
    trusted: bool,
    warned: bool,
    status: Status,
    k_children: CFRetained<CFString>,
    k_role: CFRetained<CFString>,
    k_list: CFRetained<CFString>,
    k_position: CFRetained<CFString>,
    k_size: CFRetained<CFString>,
}

/// Ask macOS whether this process may use Accessibility; with `prompt`, macOS shows its dialog.
pub fn accessibility_trusted(prompt: bool) -> bool {
    let key: &CFString = unsafe { kAXTrustedCheckOptionPrompt };
    let val: &CFBoolean = CFBoolean::new(prompt);
    let dict = CFDictionary::<CFString, CFBoolean>::from_slices(&[key], &[val]);
    unsafe { AXIsProcessTrustedWithOptions(Some(dict.as_opaque())) }
}

impl DockTracker {
    /// `prompt`: show the system permission dialog if not yet granted. The Swift app never prompts at
    /// launch; Preferences calls [`request_access`](Self::request_access) instead.
    pub fn new(prompt: bool) -> Self {
        Self {
            trusted: accessibility_trusted(prompt),
            warned: false,
            status: Status::Unknown,
            k_children: CFString::from_static_str("AXChildren"),
            k_role: CFString::from_static_str("AXRole"),
            k_list: CFString::from_static_str("AXList"),
            k_position: CFString::from_static_str("AXPosition"),
            k_size: CFString::from_static_str("AXSize"),
        }
    }

    /// Accessibility permission is granted.
    pub fn has_access() -> bool {
        unsafe { AXIsProcessTrusted() }
    }

    /// Show the system dialog asking for Accessibility permission.
    pub fn request_access() {
        accessibility_trusted(true);
    }

    unsafe fn copy(&self, el: &AXUIElement, attr: &CFString) -> Result<CFRetained<CFType>, AXError> {
        let mut out: *const CFType = std::ptr::null();
        let err = el.copy_attribute_value(attr, NonNull::from(&mut out));
        if err != AXError::Success {
            return Err(err);
        }
        NonNull::new(out.cast_mut()).map(|p| CFRetained::from_raw(p)).ok_or(AXError::NoValue)
    }

    /// Frame of the Dock icon area in window-server coordinates (origin top-left): x, y, width, height.
    pub fn frame(&mut self) -> Result<(f64, f64, f64, f64), DockError> {
        if !self.trusted {
            self.trusted = Self::has_access();
            if !self.trusted {
                if !self.warned {
                    self.warned = true;
                    println!("❄︎ For snow on the Dock: System Settings → Privacy & Security → Accessibility, enable WinterIsComing (or the terminal you run it from), then restart.");
                }
                return Err(DockError::NoPermission);
            }
        }
        let apps = NSRunningApplication::runningApplicationsWithBundleIdentifier(ns_string!("com.apple.dock"));
        let Some(dock) = apps.firstObject() else { return Err(DockError::ProcessNotFound) };
        unsafe {
            let ax = AXUIElement::new_application(dock.processIdentifier());
            // This runs on the main thread; never let a busy Dock stall rendering for long
            ax.set_messaging_timeout(0.25);
            let children = self.copy(&ax, &self.k_children).map_err(|e| DockError::ChildrenUnreadable(e.0))?;
            let Some(children) = children.downcast_ref::<CFArray>() else {
                return Err(DockError::ChildrenUnreadable(0));
            };
            for i in 0..children.count() {
                let c = children.value_at_index(i);
                if c.is_null() {
                    continue;
                }
                let child: &AXUIElement = &*c.cast();
                let Ok(role) = self.copy(child, &self.k_role) else { continue };
                if role.downcast_ref::<CFString>().is_none_or(|r| *r != *self.k_list) {
                    continue;
                }
                let (Ok(pv), Ok(sv)) = (self.copy(child, &self.k_position), self.copy(child, &self.k_size)) else {
                    continue;
                };
                let (Some(pv), Some(sv)) = (pv.downcast_ref::<AXValue>(), sv.downcast_ref::<AXValue>()) else {
                    continue;
                };
                let mut pos = CGPoint::default();
                let mut sz = CGSize::default();
                if !pv.value(AXValueType::CGPoint, NonNull::from(&mut pos).cast())
                    || !sv.value(AXValueType::CGSize, NonNull::from(&mut sz).cast())
                {
                    continue;
                }
                return Ok((pos.x, pos.y, sz.width, sz.height));
            }
        }
        Err(DockError::NoList)
    }

    /// Where snow can sit on the Dock, in global coordinates; `None` while the Dock is hidden or
    /// unreadable. The Dock rarely changes; calling this twice a second is enough.
    pub fn snow_rect(&mut self, mtm: MainThreadMarker, displays: &[DisplayInfo]) -> Option<Rect> {
        let status = match self.frame() {
            Ok((x, y, w, h)) => {
                let h0 = super::displays::primary_display_height();
                match dock_snow_rect(x, y, w, h, h0, displays, |id| super::displays::reserved_bottom(mtm, id)) {
                    p @ DockPlacement::Found { .. } => Status::Found(p),
                    DockPlacement::Hidden => Status::Hidden,
                }
            }
            Err(e) => Status::Failed(e),
        };
        // Log only when the status changes, so the terminal doesn't get flooded
        if !same_kind(&status, &self.status) {
            match status {
                Status::Found(DockPlacement::Found { edge, display, .. }) => {
                    println!("❄︎ Dock found on the {edge:?} of display {display}")
                }
                Status::Hidden => println!("❄︎ Dock hidden"),
                Status::Failed(e) => println!("❄︎ Dock not found: {e:?}"),
                _ => {}
            }
        }
        self.status = status;
        match status {
            Status::Found(p) => p.rect(),
            _ => None,
        }
    }

    /// The last result of [`snow_rect`](Self::snow_rect).
    pub fn placement(&self) -> Option<DockPlacement> {
        match self.status {
            Status::Found(p) => Some(p),
            Status::Hidden => Some(DockPlacement::Hidden),
            _ => None,
        }
    }

    /// Why the last read failed, if it did.
    pub fn last_error(&self) -> Option<DockError> {
        match self.status {
            Status::Failed(e) => Some(e),
            _ => None,
        }
    }
}

fn same_kind(a: &Status, b: &Status) -> bool {
    match (a, b) {
        (Status::Found(DockPlacement::Found { edge: e1, display: d1, .. }),
         Status::Found(DockPlacement::Found { edge: e2, display: d2, .. })) => e1 == e2 && d1 == d2,
        _ => a == b,
    }
}
