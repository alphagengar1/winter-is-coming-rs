//! WinterIsComing simulation core.
//!
//! Pure Rust with no platform code: flakes, wind, snow piles, loose powder, weather, cursor companion,
//! bell timing and synthesis, atmospheric events, settings and themes, and the seasons other than
//! winter (what falls in them, and the user's choices for them). The macOS shell feeds it the
//! window list, the Dock, the displays and the cursor, and draws what it produces.
//!
//! Every particle system has a fixed capacity and allocates nothing per frame.

// Constants such as 6.283 are random ranges copied from the Swift app, not TAU. Negated comparisons
// and min/max chains are deliberate: they treat NaN the way the Swift code does.
#![allow(clippy::approx_constant, clippy::neg_cmp_op_on_partial_ord, clippy::manual_clamp, clippy::needless_range_loop)]

pub mod atmosphere;
pub mod bells;
pub mod companion;
pub mod fall;
pub mod fireflies;
pub mod flakes;
pub mod geometry;
pub mod kinematics;
pub mod powder;
pub mod quality;
pub mod random;
pub mod season;
pub mod settings;
pub mod snow_field;
pub mod surfaces;
pub mod weather;
pub mod wind;

pub use atmosphere::{lights, AtmosEvent, EventDirector, Happening, Wanderer, WandererMode};
pub use bells::{synth, BellEvent, BellSequencer};
pub use companion::{CursorCompanion, CursorPreset};
pub use fall::{FallSpec, Landing, PieceSpec};
pub use fireflies::{Firefly, FireflySystem};
pub use flakes::{Flake, FlakeEnvironment, FlakeKind, FlakeSystem};
pub use geometry::{Rect, WindowInfo};
pub use kinematics::{ShedResult, WindowKinematics};
pub use powder::{Grain, PowderSystem};
pub use quality::QualityGovernor;
pub use random::{noise, SeededRng};
pub use season::{Season, SeasonTuning, SeasonTunings};
pub use settings::{AppSettings, LightMode, Theme, TrailStyle};
pub use snow_field::SnowField;
pub use surfaces::{Contact, DisplayInfo, Surface, SurfaceKind, SurfaceManager, SurfaceState, VanishDecision};
pub use weather::{SnowPreset, Weather, WeatherParams, WeatherTuning};
pub use wind::{WindField, WindParams};
