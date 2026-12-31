//! The seasons: for each one, what falls, how it looks, and the hat the corner pet wears.
//!
//! One file per season. Each has its numbers (`SPEC`: what falls, the weather it falls in, how high
//! it piles, which lights go with it) and its pictures (`look`: the pieces, drawn in code, and how
//! they are drawn in the air and in a pile). Winter is the one exception: it keeps the snow code it
//! always had, so its spec says "the snow path" and it has no look here.
//!
//! Nothing here touches Metal or AppKit.

use winter_core::{AppSettings, CursorPreset, FallSpec, LightMode, Season, TrailStyle, WeatherParams};
use winter_render::looks::SeasonLook;
use winter_render::SpriteSink;

pub mod hats;

mod art;
mod autumn;
mod confetti;
mod halloween;
mod new_year;
mod rain;
mod spring;
mod summer;
mod valentines;

/// How summer's fireflies are drawn, and the side of their glow picture in pixels
pub use summer::{firefly_look, GLOW_SIDE};

/// A season's numbers
#[derive(Debug)]
pub struct SeasonSpec {
    pub season: Season,
    /// What falls. `None`: the snow path (Winter), or nothing falls
    pub fall: Option<&'static FallSpec>,
    /// The weather it falls in. `None`: the snow presets
    pub weather: Option<WeatherParams>,
    /// How high it piles, as a share of the snow maximum; 0 = it never piles
    pub pile_height: f64,
    /// The colours this season's lights use
    pub lights: LightMode,
    /// Fireflies come out after dark
    pub fireflies: bool,
}

static NONE: SeasonSpec =
    SeasonSpec { season: Season::None, fall: None, weather: None, pile_height: 0.0, lights: LightMode::Warm, fireflies: false };
static WINTER: SeasonSpec =
    SeasonSpec { season: Season::Winter, fall: None, weather: None, pile_height: 1.0, lights: LightMode::Multi, fireflies: false };

/// The numbers for a season
pub fn spec(s: Season) -> &'static SeasonSpec {
    match s {
        Season::None => &NONE,
        Season::Winter => &WINTER,
        Season::Autumn => &autumn::SPEC,
        Season::Spring => &spring::SPEC,
        Season::Summer => &summer::SPEC,
        Season::Rain => &rain::SPEC,
        Season::Confetti => &confetti::SPEC,
        Season::Halloween => &halloween::SPEC,
        Season::Valentines => &valentines::SPEC,
        Season::NewYear => &new_year::SPEC,
    }
}

/// The pictures for a season and how they are drawn. The pictures go into the atlas the first time
/// a season is asked for, so winter's atlas holds nothing extra until another season is shown.
/// `None` for Winter (it draws as it always did) and for no season.
pub fn look(s: Season, sink: &mut dyn SpriteSink) -> Option<SeasonLook> {
    match s {
        Season::None | Season::Winter => None,
        Season::Autumn => autumn::look(sink),
        Season::Spring => spring::look(sink),
        Season::Summer => summer::look(sink),
        Season::Rain => rain::look(sink),
        Season::Confetti => confetti::look(sink),
        Season::Halloween => halloween::look(sink),
        Season::Valentines => valentines::look(sink),
        Season::NewYear => new_year::look(sink),
    }
}

/// The hat the corner pet wears in a season. No season, no hat.
pub fn hat(s: Season) -> Option<hats::Hat> {
    Some(match s {
        Season::None => return None,
        Season::Winter => hats::SANTA,
        Season::Autumn => hats::ACORN,
        Season::Spring => hats::FLOWERS,
        Season::Summer => hats::STRAW,
        Season::Rain => hats::RAIN,
        Season::Confetti => hats::PARTY,
        Season::Halloween => hats::WITCH,
        Season::Valentines => hats::HEARTS,
        Season::NewYear => hats::TOP_HAT,
    })
}

/// The settings the model and the festive code are given for the season in `user.season`.
///
/// For Winter these are the user's settings, unchanged. For any other season the amount, size,
/// speed and wind come from that season's own tuning, piling follows its `piles` switch, the lights
/// use the season's colours when its `lights` switch is on, and everything that belongs to winter
/// (frost, Santa, the penguin, events, the cursor companion, its trail and bells) is off.
pub fn effective_settings(user: &AppSettings) -> AppSettings {
    let season = user.season;
    if season == Season::Winter {
        return user.clone();
    }
    let sp = spec(season);
    let t = user.season_tuning.get(season).clamped();
    let mut s = user.clone();
    s.density = t.amount;
    s.flake_size = t.size;
    s.fall_speed = t.speed;
    s.wind = t.wind;
    s.accumulation = t.piles && sp.pile_height > 0.0;
    s.accumulation_speed = 1.0;
    s.max_height = 1.0;
    s.melting = false;
    s.companion = CursorPreset::None;
    s.trail = TrailStyle::None;
    s.bells = false;
    s.frost = 0.0;
    s.flyover_gap = 0.0;
    s.events = false;
    s.characters = false;
    s.lights = if t.lights && season != Season::None { sp.lights } else { LightMode::Off };
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_season_has_its_own_spec_and_winter_is_the_snow_path() {
        for s in Season::ALL {
            assert_eq!(spec(s).season, s);
        }
        let w = spec(Season::Winter);
        assert!(w.fall.is_none() && w.weather.is_none());
        assert_eq!(w.pile_height, 1.0);
    }

    #[test]
    fn every_season_but_none_has_a_hat_and_winter_wears_the_santa_cap() {
        assert!(hat(Season::None).is_none());
        assert_eq!(hat(Season::Winter), Some(hats::SANTA));
        let mut names: Vec<&str> = Season::ALL.iter().filter_map(|s| hat(*s)).map(|h| h.name).collect();
        assert_eq!(names.len(), 9);
        names.sort();
        names.dedup();
        assert_eq!(names.len(), 9, "two seasons share a hat");
    }

    #[test]
    fn winter_settings_pass_through_untouched() {
        let user = AppSettings { frost: 0.7, lights: LightMode::Warm, characters: true, density: 1.4, ..AppSettings::default() };
        assert_eq!(effective_settings(&user), user);
    }

    #[test]
    fn another_season_uses_its_own_tuning_and_drops_winter_things() {
        let mut user = AppSettings {
            season: Season::Autumn,
            frost: 0.7,
            lights: LightMode::Warm,
            characters: true,
            flyover_gap: 300.0,
            events: true,
            companion: CursorPreset::Sleigh,
            trail: TrailStyle::Gold,
            density: 1.9,
            ..AppSettings::default()
        };
        let t = user.season_tuning.get_mut(Season::Autumn).unwrap();
        t.amount = 0.5;
        t.wind = 1.5;
        t.lights = true;
        let s = effective_settings(&user);
        assert_eq!((s.density, s.wind), (0.5, 1.5));
        assert_eq!(s.lights, spec(Season::Autumn).lights);
        assert_eq!((s.frost, s.flyover_gap, s.events, s.characters), (0.0, 0.0, false, false));
        assert_eq!((s.companion, s.trail), (CursorPreset::None, TrailStyle::None));
        // What is not the season's business is kept
        assert_eq!((s.frame_rate, s.claude_pet_size, s.season), (user.frame_rate, user.claude_pet_size, Season::Autumn));
        // The user's own winter choices are not lost: they are still in the user's settings
        assert_eq!(user.lights, LightMode::Warm);
        // Lights off in the tuning means no lights
        user.season_tuning.get_mut(Season::Autumn).unwrap().lights = false;
        assert_eq!(effective_settings(&user).lights, LightMode::Off);
    }
}
