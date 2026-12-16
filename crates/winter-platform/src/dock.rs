//! Where snow can sit on the Dock (`DockTracker.snowRect`).

use winter_core::{DisplayInfo, Rect};

/// Extra width of the Dock pile on each side of the icon area.
pub const DOCK_PAD: f64 = 4.0;
/// Lower it if the snow floats above the Dock, raise it if it sinks in.
pub const DOCK_TOP_OFFSET: f64 = -1.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DockEdge {
    Bottom,
    Left,
    Right,
}

/// Result of locating the Dock.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DockPlacement {
    /// The Dock is on screen: snow lies along the top of `rect` (global coordinates).
    Found { rect: Rect, edge: DockEdge, display: i64 },
    /// The Dock is tucked away by auto-hide (reported beyond the screen edge).
    Hidden,
}

impl DockPlacement {
    pub fn rect(&self) -> Option<Rect> {
        match *self {
            DockPlacement::Found { rect, .. } => Some(rect),
            DockPlacement::Hidden => None,
        }
    }
}

/// Turn the Dock's AX frame (window-server coordinates, origin top-left) into the rectangle snow sits
/// on. Works for a Dock on the bottom, left or right of any display: snow lies along the top edge of
/// the icon area, which is a long ledge for a bottom Dock and a short cap on a side Dock.
///
/// `reserved_bottom(display_id)`: height macOS reserves at the bottom of that display for an
/// always-shown Dock (`visibleFrame.minY - frame.minY`), 0 when unknown.
pub fn dock_snow_rect(
    frame_x: f64,
    frame_y: f64,
    frame_w: f64,
    frame_h: f64,
    primary_height: f64,
    displays: &[DisplayInfo],
    reserved_bottom: impl Fn(i64) -> f64,
) -> DockPlacement {
    let mut r = Rect::new(frame_x - DOCK_PAD, primary_height - (frame_y + frame_h), frame_w + 2.0 * DOCK_PAD, frame_h);
    // The display the Dock is on is the one it overlaps most. A Dock tucked away by auto-hide is
    // reported beyond the screen edge, so it overlaps none of them enough to count.
    let mut best: Option<&DisplayInfo> = None;
    let mut best_overlap = 0.0;
    for d in displays {
        let w = r.max_x().min(d.rect.max_x()) - r.min_x.max(d.rect.min_x);
        let h = r.max_y().min(d.rect.max_y()) - r.min_y.max(d.rect.min_y);
        if w > 0.0 && h > 0.0 && w * h > best_overlap {
            best_overlap = w * h;
            best = Some(d);
        }
    }
    let Some(d) = best else { return DockPlacement::Hidden };
    if best_overlap < 0.6 * r.width * r.height {
        return DockPlacement::Hidden;
    }
    let bottom = r.width >= r.height;
    if bottom {
        // The AX frame can reach a bit above the visible Dock shelf. When the Dock is always shown, the
        // space macOS reserves for it (bottom of visibleFrame) is a better top edge.
        let reserved = reserved_bottom(d.id);
        if reserved > 10.0 && d.rect.min_y + reserved < r.max_y() {
            r.height = d.rect.min_y + reserved - r.min_y;
        }
    }
    r.height += DOCK_TOP_OFFSET;
    let edge = if bottom {
        DockEdge::Bottom
    } else if r.min_x - d.rect.min_x < d.rect.max_x() - r.max_x() {
        DockEdge::Left
    } else {
        DockEdge::Right
    };
    DockPlacement::Found { rect: r, edge, display: d.id }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one() -> Vec<DisplayInfo> {
        vec![DisplayInfo::new(1, Rect::new(0.0, 0.0, 1440.0, 900.0))]
    }

    #[test]
    fn bottom_dock() {
        // Icon area 600 x 70 at the bottom centre, window-server y = 830
        let p = dock_snow_rect(420.0, 830.0, 600.0, 70.0, 900.0, &one(), |_| 0.0);
        assert_eq!(
            p,
            DockPlacement::Found { rect: Rect::new(416.0, 0.0, 608.0, 69.0), edge: DockEdge::Bottom, display: 1 }
        );
    }

    #[test]
    fn bottom_dock_uses_reserved_space() {
        let p = dock_snow_rect(420.0, 830.0, 600.0, 70.0, 900.0, &one(), |_| 60.0);
        assert_eq!(p.rect().unwrap().height, 59.0);
        // A reservation taller than the frame is ignored
        let p = dock_snow_rect(420.0, 830.0, 600.0, 70.0, 900.0, &one(), |_| 80.0);
        assert_eq!(p.rect().unwrap().height, 69.0);
    }

    #[test]
    fn side_docks() {
        let p = dock_snow_rect(0.0, 200.0, 70.0, 500.0, 900.0, &one(), |_| 0.0);
        assert!(matches!(p, DockPlacement::Found { edge: DockEdge::Left, .. }));
        let p = dock_snow_rect(1370.0, 200.0, 70.0, 500.0, 900.0, &one(), |_| 0.0);
        assert!(matches!(p, DockPlacement::Found { edge: DockEdge::Right, .. }));
    }

    #[test]
    fn auto_hidden_dock_is_hidden() {
        // Reported just below the screen edge
        let p = dock_snow_rect(420.0, 898.0, 600.0, 70.0, 900.0, &one(), |_| 0.0);
        assert_eq!(p, DockPlacement::Hidden);
    }

    #[test]
    fn picks_display_it_overlaps_most() {
        let ds = vec![
            DisplayInfo::new(1, Rect::new(0.0, 0.0, 1440.0, 900.0)),
            DisplayInfo::new(2, Rect::new(1440.0, 0.0, 1920.0, 1080.0)),
        ];
        // Bottom of display 2 (window-server y of its bottom is 900 - 0 ... its top is -180)
        let p = dock_snow_rect(2000.0, 1080.0 - 180.0 - 70.0, 600.0, 70.0, 900.0, &ds, |_| 0.0);
        assert!(matches!(p, DockPlacement::Found { display: 2, edge: DockEdge::Bottom, .. }));
    }
}
