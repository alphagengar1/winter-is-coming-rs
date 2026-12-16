//! Rectangles and window descriptions in scene coordinates (origin bottom-left, y up).

/// Axis-aligned rectangle.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Rect {
    pub min_x: f64,
    pub min_y: f64,
    pub width: f64,
    pub height: f64,
}

impl Rect {
    pub const fn new(x: f64, y: f64, width: f64, height: f64) -> Self {
        Self { min_x: x, min_y: y, width, height }
    }

    #[inline(always)]
    pub fn max_x(&self) -> f64 {
        self.min_x + self.width
    }

    #[inline(always)]
    pub fn max_y(&self) -> f64 {
        self.min_y + self.height
    }

    #[inline(always)]
    pub fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.min_x && x < self.min_x + self.width && y >= self.min_y && y < self.min_y + self.height
    }
}

/// One on-screen window as seen by the simulation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WindowInfo {
    pub id: i64,
    pub rect: Rect,
}

impl WindowInfo {
    pub const fn new(id: i64, rect: Rect) -> Self {
        Self { id, rect }
    }
}
