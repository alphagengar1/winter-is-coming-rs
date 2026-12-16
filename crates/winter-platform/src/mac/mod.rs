//! Thin macOS wrappers. Each reads the system and hands the result to the pure logic in the parent
//! modules.

pub mod cursor;
pub mod displays;
pub mod dock;
pub mod events;
pub mod power;
pub mod windows;

use std::sync::OnceLock;
use std::time::Instant;

/// Monotonic seconds since the first call (stands in for `CACurrentMediaTime`).
pub(crate) fn now() -> f64 {
    static EPOCH: OnceLock<Instant> = OnceLock::new();
    EPOCH.get_or_init(Instant::now).elapsed().as_secs_f64()
}
