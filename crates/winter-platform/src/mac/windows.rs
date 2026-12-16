//! The window server as a [`WindowSource`] (`WindowSource.swift`).

use std::ffi::c_void;
use std::rc::Rc;

use objc2_core_foundation::{CFDictionary, CFNumber, CFRetained, CFString, CFType, CGRect};
use objc2_core_graphics::{
    kCGNullWindowID, kCGWindowAlpha, kCGWindowBounds, kCGWindowLayer, kCGWindowNumber, kCGWindowOwnerPID,
    CGRectMakeWithDictionaryRepresentation, CGWindowListCopyWindowInfo, CGWindowListOption,
};
use winter_core::{VanishDecision, WindowInfo};

use super::events::{Shared, SystemEvents};
use crate::windows::{classify_vanish, RawWindow, WindowList, WindowSource};

/// Reads other apps' windows from the window server. Poll it at the rate given by
/// [`PollScheduler`](crate::PollScheduler).
pub struct SystemWindowSource {
    my_pid: i32,
    list: WindowList,
    events: Rc<Shared>,
}

impl SystemWindowSource {
    /// `events` supplies the time of the last Space change, which tells "moved to another Space" from
    /// "minimized".
    pub fn new(events: &SystemEvents) -> Self {
        Self { my_pid: std::process::id() as i32, list: WindowList::with_capacity(64), events: events.shared() }
    }
}

#[inline]
unsafe fn get<'a>(dict: &'a CFDictionary, key: &CFString) -> Option<&'a CFType> {
    let v = dict.value((key as *const CFString).cast::<c_void>());
    (!v.is_null()).then(|| &*v.cast::<CFType>())
}

#[inline]
unsafe fn number<'a>(dict: &'a CFDictionary, key: &CFString) -> Option<&'a CFNumber> {
    get(dict, key)?.downcast_ref::<CFNumber>()
}

impl WindowSource for SystemWindowSource {
    // Read all window frames (the window server's origin is top-left, ours is bottom-left, so flip y)
    fn poll(&mut self) -> bool {
        self.list.begin();
        let opts = CGWindowListOption::OptionOnScreenOnly | CGWindowListOption::ExcludeDesktopElements;
        if let Some(info) = CGWindowListCopyWindowInfo(opts, kCGNullWindowID) {
            let h = super::displays::primary_display_height();
            for i in 0..info.count() {
                let d = unsafe { info.value_at_index(i) };
                if d.is_null() {
                    continue;
                }
                let d: &CFType = unsafe { &*d.cast() };
                let Some(d) = d.downcast_ref::<CFDictionary>() else { continue };
                if let Some(raw) = unsafe { read_raw(d) } {
                    self.list.push_raw(&raw, self.my_pid, h);
                }
            }
        }
        self.list.commit()
    }

    fn windows(&self) -> &[WindowInfo] {
        self.list.as_slice()
    }

    fn classify(&self, id: i64, elapsed: f64) -> VanishDecision {
        classify_vanish(self.still_exists(id), self.events.since_space_change(), elapsed)
    }

    fn still_exists(&self, id: i64) -> bool {
        let Ok(wid) = u32::try_from(id) else { return false };
        CGWindowListCopyWindowInfo(CGWindowListOption::OptionIncludingWindow, wid)
            .is_some_and(|a: CFRetained<_>| a.count() > 0)
    }
}

unsafe fn read_raw(d: &CFDictionary) -> Option<RawWindow> {
    let layer = number(d, kCGWindowLayer)?.as_i32()?;
    if layer != 0 {
        return None; // cheap early exit before reading the rest
    }
    let pid = number(d, kCGWindowOwnerPID)?.as_i32()?;
    let id = number(d, kCGWindowNumber)?.as_i64()?;
    let bounds = get(d, kCGWindowBounds)?.downcast_ref::<CFDictionary>()?;
    let mut b = CGRect::default();
    if !CGRectMakeWithDictionaryRepresentation(Some(bounds), &mut b) {
        return None;
    }
    let alpha = number(d, kCGWindowAlpha).and_then(|n| n.as_f64()).unwrap_or(1.0);
    Some(RawWindow { id, pid, layer, alpha, x: b.origin.x, y: b.origin.y, width: b.size.width, height: b.size.height })
}
