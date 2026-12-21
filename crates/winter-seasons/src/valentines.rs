//! Valentine's Day: not built yet. Nothing falls.

use crate::SeasonSpec;
use winter_core::{LightMode, Season};
use winter_render::looks::SeasonLook;
use winter_render::SpriteSink;

pub static SPEC: SeasonSpec =
    SeasonSpec { season: Season::Valentines, fall: None, weather: None, pile_height: 0.0, lights: LightMode::Hearts, fireflies: false };

pub fn look(_sink: &mut dyn SpriteSink) -> Option<SeasonLook> {
    None
}
