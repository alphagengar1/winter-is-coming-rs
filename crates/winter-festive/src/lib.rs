//! Festive visuals for WinterIsComing: the cursor companion (sleigh and reindeer, or Santa hat) and its
//! trail, Christmas lights, window frost, Santa flyovers, shooting stars and other rare events, and the
//! wandering penguin.
//!
//! - [`Festive`] holds the shared festive state and steps it with the simulation (pure logic).
//! - [`FestiveArt`] draws the artwork once in code and registers it with the renderer's atlas.
//! - [`FestiveArt::draw`] turns the state into [`winter_render::Sprite`]s for one display.
//!
//! Nothing here touches Metal or AppKit.

pub mod art;
pub mod controller;
pub mod draw;
pub mod garland;
pub mod raster;
pub mod xform;

pub use controller::{companion_offset, CursorState, Festive, FestiveAudio, World, BASE_SCALE, BELL_VARIANTS, FLYOVER_SIZE};
pub use garland::{garland_for, Garland, GarlandArt, Link, Ornament};
pub use draw::{DisplayView, FestiveArt, StatusBulb, StatusGlow, DONE_BLINK, STATUS_STRAND};
