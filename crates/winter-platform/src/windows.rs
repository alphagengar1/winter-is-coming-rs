//! Window list filtering, change detection and vanish classification (`WindowSource.swift`).

use crate::displays::flip_top_left;
use winter_core::{VanishDecision, WindowInfo};

/// How long a vanished window's snow is held while waiting to learn why it vanished (seconds).
pub const DECISION_WINDOW: f64 = 0.6;
/// A window that vanishes this soon after an active-Space change is taken to be on another Space.
pub const SPACE_CHANGE_GRACE: f64 = 1.5;

/// Where the model learns about other apps' windows. The real source asks the window server; the
/// snapshot tool or tests can supply a scripted one.
pub trait WindowSource {
    /// Read the window list now. Returns true when it differs from the previous poll.
    fn poll(&mut self) -> bool;
    /// Normal windows on screen at the last [`poll`](Self::poll), front to back, in global coordinates.
    fn windows(&self) -> &[WindowInfo];
    /// A window left the screen `elapsed` seconds ago: what should happen to its snow?
    fn classify(&self, id: i64, elapsed: f64) -> VanishDecision;
    /// Does this window still exist anywhere (another Space, minimized)?
    fn still_exists(&self, id: i64) -> bool;
}

/// One entry of `CGWindowListCopyWindowInfo`, as read from the window server.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RawWindow {
    pub id: i64,
    pub pid: i32,
    pub layer: i32,
    pub alpha: f64,
    /// Window-server bounds: origin top-left of the primary display, y down
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl RawWindow {
    /// Keep only normal app windows (layer 0) of other processes that are visible and big enough to
    /// carry snow, converted to global coordinates.
    pub fn accept(&self, my_pid: i32, primary_height: f64) -> Option<WindowInfo> {
        if self.layer != 0 || self.pid == my_pid {
            return None;
        }
        if self.alpha < 0.05 || self.width < 80.0 || self.height < 40.0 {
            return None;
        }
        Some(WindowInfo::new(self.id, flip_top_left(self.x, self.y, self.width, self.height, primary_height)))
    }
}

/// A double-buffered window list. A poll fills the back buffer; [`commit`](Self::commit) swaps it in
/// only when it differs. After the buffers have grown once, nothing allocates.
#[derive(Clone, Debug, Default)]
pub struct WindowList {
    front: Vec<WindowInfo>,
    back: Vec<WindowInfo>,
}

impl WindowList {
    pub fn with_capacity(n: usize) -> Self {
        Self { front: Vec::with_capacity(n), back: Vec::with_capacity(n) }
    }

    /// Start a new poll.
    #[inline]
    pub fn begin(&mut self) {
        self.back.clear();
    }

    #[inline]
    pub fn push(&mut self, w: WindowInfo) {
        self.back.push(w);
    }

    /// Push a raw entry if it passes the filter.
    #[inline]
    pub fn push_raw(&mut self, raw: &RawWindow, my_pid: i32, primary_height: f64) {
        if let Some(w) = raw.accept(my_pid, primary_height) {
            self.back.push(w);
        }
    }

    /// Finish the poll. Returns true when the list changed (order, membership or geometry).
    pub fn commit(&mut self) -> bool {
        if self.back == self.front {
            false
        } else {
            std::mem::swap(&mut self.front, &mut self.back);
            true
        }
    }

    /// The current list, front to back.
    #[inline]
    pub fn as_slice(&self) -> &[WindowInfo] {
        &self.front
    }
}

/// macOS does not say why a window left the screen, so this infers it:
/// - the window no longer exists: closed, the snow falls;
/// - the active Space changed around the same moment: it is on another Space, keep the snow;
/// - otherwise, after a short wait: minimized or its app was hidden, the snow falls.
///
/// `since_space_change`: seconds since the last active-Space change.
pub fn classify_vanish(exists: bool, since_space_change: f64, elapsed: f64) -> VanishDecision {
    if !exists {
        VanishDecision::Drop
    } else if since_space_change < SPACE_CHANGE_GRACE {
        VanishDecision::Keep
    } else if elapsed < DECISION_WINDOW {
        VanishDecision::Wait
    } else {
        VanishDecision::Drop
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use winter_core::Rect;

    fn raw(id: i64) -> RawWindow {
        RawWindow { id, pid: 100, layer: 0, alpha: 1.0, x: 0.0, y: 0.0, width: 400.0, height: 300.0 }
    }

    #[test]
    fn filter_rules() {
        let h = 1000.0;
        assert_eq!(raw(1).accept(1, h), Some(WindowInfo::new(1, Rect::new(0.0, 700.0, 400.0, 300.0))));
        assert!(RawWindow { layer: 25, ..raw(1) }.accept(1, h).is_none(), "menu bar layer");
        assert!(raw(1).accept(100, h).is_none(), "own window");
        assert!(RawWindow { alpha: 0.01, ..raw(1) }.accept(1, h).is_none(), "invisible");
        assert!(RawWindow { width: 79.0, ..raw(1) }.accept(1, h).is_none(), "too narrow");
        assert!(RawWindow { height: 39.0, ..raw(1) }.accept(1, h).is_none(), "too short");
        assert!(RawWindow { alpha: 0.05, width: 80.0, height: 40.0, ..raw(1) }.accept(1, h).is_some());
    }

    #[test]
    fn list_reports_changes_only() {
        let mut l = WindowList::with_capacity(8);
        let fill = |l: &mut WindowList, ids: &[i64], x: f64| {
            l.begin();
            for &id in ids {
                l.push_raw(&RawWindow { x, ..raw(id) }, 1, 1000.0);
            }
            l.commit()
        };
        assert!(fill(&mut l, &[1, 2], 0.0));
        assert!(!fill(&mut l, &[1, 2], 0.0));
        assert!(fill(&mut l, &[2, 1], 0.0), "order change");
        assert!(fill(&mut l, &[2, 1], 5.0), "moved");
        assert!(fill(&mut l, &[2], 5.0), "closed");
        assert_eq!(l.as_slice().len(), 1);
        assert_eq!(l.as_slice()[0].id, 2);
    }

    #[test]
    fn unchanged_polls_do_not_allocate() {
        let mut l = WindowList::with_capacity(4);
        for _ in 0..2 {
            l.begin();
            l.push(WindowInfo::new(1, Rect::new(0.0, 0.0, 100.0, 100.0)));
            l.commit();
        }
        let (a, b) = (l.front.as_ptr(), l.back.as_ptr());
        for _ in 0..10 {
            l.begin();
            l.push(WindowInfo::new(1, Rect::new(0.0, 0.0, 100.0, 100.0)));
            assert!(!l.commit());
        }
        assert_eq!((a, b), (l.front.as_ptr(), l.back.as_ptr()));
    }

    #[test]
    fn vanish_classification() {
        assert_eq!(classify_vanish(false, 0.0, 0.0), VanishDecision::Drop);
        assert_eq!(classify_vanish(true, 0.5, 0.0), VanishDecision::Keep);
        assert_eq!(classify_vanish(true, 0.5, 10.0), VanishDecision::Keep);
        assert_eq!(classify_vanish(true, 5.0, 0.3), VanishDecision::Wait);
        assert_eq!(classify_vanish(true, 5.0, 0.6), VanishDecision::Drop);
    }
}
