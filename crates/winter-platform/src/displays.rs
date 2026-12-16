//! Display geometry helpers.

use winter_core::Rect;

/// Convert a rectangle from the window server's coordinates (origin top-left of the primary display,
/// y down) to global coordinates (origin bottom-left, y up). `primary_height` is the height of the
/// display that carries the global origin.
#[inline]
pub fn flip_top_left(x: f64, y: f64, width: f64, height: f64, primary_height: f64) -> Rect {
    Rect::new(x, primary_height - (y + height), width, height)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flips_y() {
        let r = flip_top_left(10.0, 25.0, 300.0, 200.0, 1000.0);
        assert_eq!(r, Rect::new(10.0, 775.0, 300.0, 200.0));
    }

    #[test]
    fn display_above_primary_has_negative_window_server_y() {
        // A display stacked above a 1000 pt primary starts at y = -800 in window-server coordinates
        let r = flip_top_left(0.0, -800.0, 1280.0, 800.0, 1000.0);
        assert_eq!(r, Rect::new(0.0, 1000.0, 1280.0, 800.0));
    }
}
