//! WinterIsComing renderer: one transparent Metal layer per display, drawing every flake, grain,
//! pile and festive sprite from one shared texture atlas in three draw calls.
//!
//! Pure parts (atlas packing, sprite batching, pile encoding, procedural textures, particle-to-sprite
//! mapping) build and test on any OS. The Metal wrapper lives in [`metal`] and builds on macOS only.

pub mod atlas;
pub mod batch;
pub mod sprite;
pub mod textures;
pub mod particles;
pub mod piles;
pub mod looks;
pub mod png;

#[cfg(target_os = "macos")]
pub mod metal;
#[cfg(target_os = "macos")]
pub use metal::{DisplayRenderer, Frame, FrameStats, Gpu, Image};

pub use atlas::{builtin, Atlas, SlotRect, NO_SLOT};
pub use batch::SpriteBatch;
pub use looks::{PieceLook, PileLook, SeasonLook};
pub use sprite::{flags, layer, RecordingSink, Sprite, SpriteSink};
