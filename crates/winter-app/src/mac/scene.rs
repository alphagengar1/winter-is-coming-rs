//! What one display shows of the season: the things in the air, the loose bits, the piles.
//! `App::frame` and the snapshot tool both draw through here, so they cannot drift apart.

use winter_render::looks::FireflyLook;
use winter_render::{Frame, SeasonLook};

use crate::model::SnowModel;

/// Draw everything that falls and piles on display `id`. `look` is the season's
/// (`winter_seasons::look`); `None` is winter, drawn exactly as it always was.
pub fn draw_falling(f: &mut Frame, model: &SnowModel, id: i64, look: Option<&SeasonLook>, light: bool) {
    match look {
        None => {
            if let Some(d) = model.display(id) {
                f.flakes(d.flakes.flakes(), light);
            }
            f.powder(model.powder.grains(), light);
            f.piles(&model.surfaces, light);
        }
        Some(look) => {
            if let Some(d) = model.display(id) {
                f.pieces(d.flakes.flakes(), look, light);
            }
            f.loose(model.powder.grains(), look, light);
            // A season with no pile look never draws one (rain); the renderer then drops any pile
            if let Some(pile) = &look.pile {
                f.piles_as(&model.surfaces, light, pile);
            }
        }
    }
}

/// Draw the fireflies on display `id`, over what falls. Only called in a season that has them.
pub fn draw_fireflies(f: &mut Frame, model: &SnowModel, id: i64, look: &FireflyLook, light: bool) {
    f.fireflies(model.fireflies(id), look, light);
}
