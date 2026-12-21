//! Every user choice, persistence, and ready-made themes.

use crate::companion::CursorPreset;
use crate::season::{Season, SeasonTunings};
use crate::weather::SnowPreset;
use serde::{Deserialize, Deserializer, Serialize};
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum LightMode {
    #[default]
    Off,
    Warm,
    Multi,
    // The colours that go with the other seasons. They are never offered for winter and are not
    // meant to be saved in the `lights` key.
    /// Orange, purple and green
    Harvest,
    /// Pink, red and white
    Hearts,
    /// Gold and white
    Gala,
    /// Soft pink, white and pale green
    Blossom,
}

impl LightMode {
    /// The choices offered for winter's Christmas lights
    pub const ALL: [LightMode; 3] = [LightMode::Off, LightMode::Warm, LightMode::Multi];
    /// The colours that belong to the other seasons
    pub const SEASONAL: [LightMode; 4] = [LightMode::Harvest, LightMode::Hearts, LightMode::Gala, LightMode::Blossom];

    pub fn display_name(self) -> &'static str {
        match self {
            LightMode::Off => "Off",
            LightMode::Warm => "Warm White",
            LightMode::Multi => "Multicolored",
            LightMode::Harvest => "Orange and Purple",
            LightMode::Hearts => "Pink and Red",
            LightMode::Gala => "Gold and White",
            LightMode::Blossom => "Blossom",
        }
    }
}

/// What the cursor (or its companion) leaves behind
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum TrailStyle {
    #[default]
    None,
    Snow,
    Gold,
    Festive,
}

impl TrailStyle {
    pub const ALL: [TrailStyle; 4] = [TrailStyle::None, TrailStyle::Snow, TrailStyle::Gold, TrailStyle::Festive];

    pub fn display_name(self) -> &'static str {
        match self {
            TrailStyle::None => "None",
            TrailStyle::Snow => "Snowflakes",
            TrailStyle::Gold => "Golden Sparkles",
            TrailStyle::Festive => "Festive Mix",
        }
    }
}

/// Every user choice, in one value. The defaults are Natural Winter: snow only, no sound, no decorations.
///
/// Stored as JSON with the same keys as the Swift app, so a settings file can move between the two.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AppSettings {
    // Snow
    pub weather: SnowPreset,
    /// Multipliers on the chosen weather
    pub density: f64,
    pub flake_size: f64,
    pub fall_speed: f64,
    pub wind: f64,
    pub accumulation: bool,
    pub accumulation_speed: f64,
    /// Fraction of the built-in maximum pile height
    pub max_height: f64,
    pub melting: bool,
    pub snow_in_front: bool,
    /// Snow lands and piles on top of app windows (off: it falls past them to the ground)
    pub window_snow: bool,
    /// How strongly the cursor stirs falling snow: 0 off, 1 normal, 2 strong
    pub cursor_stir: f64,

    // Cursor
    pub companion: CursorPreset,
    pub companion_size: f64,
    pub animation: f64,
    pub trail: TrailStyle,
    pub trail_intensity: f64,

    // Audio: nothing sounds until the user turns it on
    pub bells: bool,
    pub bell_volume: f64,
    pub wind_ambience: bool,
    pub ambient_volume: f64,
    pub muted: bool,

    // Decorations
    pub lights: LightMode,
    pub light_brightness: f64,
    /// Distance between bulbs (px)
    pub light_spacing: f64,
    /// 0 off ... 1 heavy
    pub frost: f64,
    /// Mean seconds between Santa flyovers; 0 = never
    pub flyover_gap: f64,
    pub events: bool,
    pub characters: bool,

    // Performance
    pub frame_rate: i64,
    /// Fraction of the full flake budget
    pub particle_budget: f64,
    /// On battery: 30 fps and thinner snow
    pub battery_saver: bool,
    pub pause_on_battery: bool,
    pub pause_on_low_power: bool,
    pub respect_reduce_motion: bool,

    // Claude Code session status
    /// Show cards for permission requests and finished sessions
    pub claude_cards: bool,
    /// A short system sound when a request arrives or a session is done (Mute All Sound mutes it)
    pub claude_sounds: bool,
    /// Control-Shift-Y / Control-Shift-N answer the newest permission card
    pub claude_hotkeys: bool,
    /// The Claude pet in the bottom-right corner that shows what Claude is doing (the name is kept
    /// from the snowman it replaced, so saved settings still load)
    pub claude_snowman: bool,
    /// Which pet is shown (the id of a pet folder; "clawd" is the built-in one)
    pub claude_pet: String,
    /// Pet height in points (64 to 160)
    pub claude_pet_size: f64,
    /// The tray of session rows is folded away (a click on the pet toggles it)
    pub claude_tray_folded: bool,
    /// The numbers card beside the limits gauge is open (a click on the gauge toggles it)
    pub claude_limits_open: bool,
    /// The pointer on the pet or the gauge turns them solid and they take clicks. Off: they let
    /// clicks through and stay see-through until something needs attention.
    pub claude_pet_hover: bool,

    // Seasons. All of these are new keys: a file saved before seasons existed has none of them and
    // loads as Winter, picked by hand.
    /// The season showing now. Text this version does not know (a season added later) reads as Winter.
    #[serde(deserialize_with = "season_or_default")]
    pub season: Season,
    /// The app sets `season` from the date. Picking a season by hand turns this off.
    pub season_follows_calendar: bool,
    /// The user's adjustments to each season other than winter
    pub season_tuning: SeasonTunings,
    /// Month (1...12) and day (1...31) of the user's birthday; 0 and 0 mean not set. On that day the
    /// calendar gives Confetti.
    pub birthday_month: i64,
    pub birthday_day: i64,
}

/// Read a season, taking anything this version cannot read as the default instead of failing, so a
/// file written by a newer version with a season added later keeps the rest of its settings.
fn season_or_default<'de, D: Deserializer<'de>>(d: D) -> Result<Season, D::Error> {
    let value = serde_json::Value::deserialize(d)?;
    Ok(serde_json::from_value(value).unwrap_or_default())
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            weather: SnowPreset::Gentle,
            density: 1.0,
            flake_size: 1.0,
            fall_speed: 1.0,
            wind: 1.0,
            accumulation: true,
            accumulation_speed: 1.0,
            max_height: 1.0,
            melting: false,
            snow_in_front: true,
            cursor_stir: 1.0,
            companion: CursorPreset::None,
            companion_size: 1.0,
            animation: 1.0,
            trail: TrailStyle::None,
            trail_intensity: 1.0,
            bells: false,
            bell_volume: 0.5,
            wind_ambience: false,
            ambient_volume: 0.4,
            muted: false,
            lights: LightMode::Off,
            light_brightness: 1.0,
            light_spacing: 26.0,
            frost: 0.0,
            flyover_gap: 0.0,
            events: false,
            characters: false,
            frame_rate: 60,
            particle_budget: 1.0,
            battery_saver: true,
            pause_on_battery: false,
            pause_on_low_power: false,
            respect_reduce_motion: true,
            claude_cards: true,
            claude_sounds: true,
            claude_hotkeys: true,
            claude_snowman: true,
            claude_pet: "clawd".to_string(),
            claude_pet_size: 96.0,
            claude_tray_folded: false,
            claude_limits_open: false,
            claude_pet_hover: true,
            window_snow: true,
            season: Season::Winter,
            season_follows_calendar: false,
            season_tuning: SeasonTunings::default(),
            birthday_month: 0,
            birthday_day: 0,
        }
    }
}

impl AppSettings {
    /// File name used by the app inside its Application Support folder
    pub const FILE_NAME: &'static str = "settings.v3.json";

    /// Keep every number inside the range the simulation was tuned for
    pub fn clamped(&self) -> Self {
        fn c(v: f64, lo: f64, hi: f64) -> f64 {
            if v.is_finite() { v.max(lo).min(hi) } else { lo }
        }
        let mut s = self.clone();
        s.density = c(s.density, 0.3, 2.0);
        s.flake_size = c(s.flake_size, 0.6, 1.6);
        s.fall_speed = c(s.fall_speed, 0.5, 1.8);
        s.wind = c(s.wind, 0.0, 2.0);
        s.accumulation_speed = c(s.accumulation_speed, 0.25, 3.0);
        s.max_height = c(s.max_height, 0.25, 1.0);
        s.cursor_stir = c(s.cursor_stir, 0.0, 2.0);
        s.companion_size = c(s.companion_size, 0.6, 1.6);
        s.animation = c(s.animation, 0.0, 1.5);
        s.trail_intensity = c(s.trail_intensity, 0.25, 2.0);
        s.bell_volume = c(s.bell_volume, 0.0, 1.0);
        s.ambient_volume = c(s.ambient_volume, 0.0, 1.0);
        s.light_brightness = c(s.light_brightness, 0.4, 1.5);
        s.light_spacing = c(s.light_spacing, 16.0, 44.0);
        s.frost = c(s.frost, 0.0, 1.0);
        s.flyover_gap = if s.flyover_gap <= 0.0 || s.flyover_gap.is_nan() { 0.0 } else { c(s.flyover_gap, 120.0, 7200.0) };
        s.frame_rate = if s.frame_rate <= 30 { 30 } else { 60 };
        s.particle_budget = c(s.particle_budget, 0.25, 1.0);
        s.claude_pet_size = c(s.claude_pet_size, 64.0, 160.0);
        s.season_tuning = s.season_tuning.clamped();
        if !(1..=12).contains(&s.birthday_month) || !(1..=31).contains(&s.birthday_day) {
            // Not a date: the same as not set
            s.birthday_month = 0;
            s.birthday_day = 0;
        }
        s
    }

    /// The birthday as (month, day), or `None` when it is not set; the form `Season::for_date` takes
    pub fn birthday(&self) -> Option<(u32, u32)> {
        if (1..=12).contains(&self.birthday_month) && (1..=31).contains(&self.birthday_day) {
            Some((self.birthday_month as u32, self.birthday_day as u32))
        } else {
            None
        }
    }

    // MARK: Persistence

    pub fn encoded(&self) -> Vec<u8> {
        serde_json::to_vec(self).unwrap_or_default()
    }

    /// Decode stored settings. Keys missing from `data` (settings added by a newer version) keep
    /// their defaults, unknown keys are ignored, and unreadable data gives the defaults instead of failing.
    pub fn decode(data: Option<&[u8]>) -> Self {
        let Some(data) = data else { return Self::default() };
        let Ok(value) = serde_json::from_slice::<serde_json::Value>(data) else { return Self::default() };
        if !value.is_object() {
            return Self::default();
        }
        match serde_json::from_value::<Self>(value) {
            Ok(s) => s.clamped(),
            Err(_) => Self::default(),
        }
    }

    pub fn load(path: &Path) -> Self {
        Self::decode(std::fs::read(path).ok().as_deref())
    }

    /// Write atomically: a crash mid-write never leaves a half-written file.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, self.encoded())?;
        std::fs::rename(&tmp, path)
    }
}

/// Ready-made combinations. Choosing one rewrites the look (snow, cursor, decorations); sound and
/// performance choices are left as the user set them, and everything can be adjusted afterwards.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Theme {
    QuietWinter,
    ChristmasEve,
    SantasWorkshop,
    WinterNight,
    WinterPlayground,
}

impl Theme {
    pub const ALL: [Theme; 5] =
        [Theme::QuietWinter, Theme::ChristmasEve, Theme::SantasWorkshop, Theme::WinterNight, Theme::WinterPlayground];

    pub fn display_name(self) -> &'static str {
        match self {
            Theme::QuietWinter => "Quiet Winter",
            Theme::ChristmasEve => "Christmas Eve",
            Theme::SantasWorkshop => "Santa's Workshop",
            Theme::WinterNight => "Winter Night",
            Theme::WinterPlayground => "Winter Playground",
        }
    }

    pub fn apply(self, old: &AppSettings) -> AppSettings {
        let mut s = AppSettings {
            // Not part of a theme: sound and performance
            bells: old.bells,
            bell_volume: old.bell_volume,
            wind_ambience: old.wind_ambience,
            ambient_volume: old.ambient_volume,
            muted: old.muted,
            frame_rate: old.frame_rate,
            particle_budget: old.particle_budget,
            battery_saver: old.battery_saver,
            pause_on_battery: old.pause_on_battery,
            pause_on_low_power: old.pause_on_low_power,
            respect_reduce_motion: old.respect_reduce_motion,
            // Not part of a theme either: themes only restyle winter, so the season choices stay
            season: old.season,
            season_follows_calendar: old.season_follows_calendar,
            season_tuning: old.season_tuning,
            birthday_month: old.birthday_month,
            birthday_day: old.birthday_day,
            ..AppSettings::default()
        };
        match self {
            Theme::QuietWinter => {
                s.weather = SnowPreset::Light;
                s.wind = 0.7;
                s.melting = true;
                s.cursor_stir = 0.5;
            }
            Theme::ChristmasEve => {
                s.weather = SnowPreset::Gentle;
                s.lights = LightMode::Warm;
                s.frost = 0.6;
                s.flyover_gap = 1200.0;
                s.events = true;
            }
            Theme::SantasWorkshop => {
                s.weather = SnowPreset::Gentle;
                s.companion = CursorPreset::Sleigh;
                s.trail = TrailStyle::Festive;
                s.lights = LightMode::Multi;
                s.light_brightness = 1.3;
                s.light_spacing = 20.0;
                s.flyover_gap = 300.0;
                s.events = true;
                s.characters = true;
            }
            Theme::WinterNight => {
                s.weather = SnowPreset::Gentle;
                s.density = 0.8;
                s.fall_speed = 0.8;
                s.wind = 0.6;
                s.frost = 1.0;
                s.events = true;
                s.trail = TrailStyle::Gold;
                s.trail_intensity = 0.6;
            }
            Theme::WinterPlayground => {
                s.weather = SnowPreset::Gentle;
                s.density = 1.3;
                s.flake_size = 1.2;
                s.accumulation_speed = 2.5;
                s.companion = CursorPreset::Hat;
                s.trail = TrailStyle::Snow;
                s.characters = true;
            }
        }
        s
    }
}
