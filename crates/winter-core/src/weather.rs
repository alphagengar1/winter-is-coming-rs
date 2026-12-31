//! Weather presets, user tuning, and slow natural variation.

use crate::random::noise;
use crate::wind::WindParams;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum SnowPreset {
    Light,
    #[default]
    Gentle,
    Storm,
}

impl SnowPreset {
    pub const ALL: [SnowPreset; 3] = [SnowPreset::Light, SnowPreset::Gentle, SnowPreset::Storm];

    pub fn display_name(self) -> &'static str {
        match self {
            SnowPreset::Light => "Light Snow",
            SnowPreset::Gentle => "Gentle Snowfall",
            SnowPreset::Storm => "Snowstorm",
        }
    }
}

/// Everything about the weather that the particle systems read.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WeatherParams {
    /// Airborne flakes per reference area
    pub density: f64,
    /// Mix of flake kinds; the four weights sum to 1
    pub speck: f64,
    pub tuft: f64,
    pub large: f64,
    pub crystal: f64,
    /// Fall speed multiplier
    pub fall_speed: f64,
    /// Prevailing wind speed (px/s, magnitude)
    pub wind_mean: f64,
    pub turbulence: f64,
    pub gust: f64,
    /// How much snow one landing flake contributes
    pub accumulation: f64,
    /// Flake radius multiplier (a user preference; presets leave it at 1)
    pub size_scale: f64,
}

impl WeatherParams {
    /// Screen area (px²) that `density` refers to
    pub const REFERENCE_AREA: f64 = 1_500_000.0;

    #[allow(clippy::too_many_arguments)]
    const fn make(density: f64, speck: f64, tuft: f64, large: f64, crystal: f64, fall_speed: f64,
                  wind_mean: f64, turbulence: f64, gust: f64, accumulation: f64) -> Self {
        Self { density, speck, tuft, large, crystal, fall_speed, wind_mean, turbulence, gust, accumulation, size_scale: 1.0 }
    }

    /// Weather for a season other than winter, written out as numbers (usable in a `static`).
    /// The mix of snowflake kinds is not used by those seasons and is left at "all specks".
    pub const fn new(density: f64, fall_speed: f64, wind_mean: f64, turbulence: f64, gust: f64, accumulation: f64) -> Self {
        Self::make(density, 1.0, 0.0, 0.0, 0.0, fall_speed, wind_mean, turbulence, gust, accumulation)
    }

    pub fn preset(p: SnowPreset) -> Self {
        match p {
            SnowPreset::Light => Self::make(140.0, 0.62, 0.335, 0.04, 0.005, 0.8, 6.0, 9.0, 4.0, 0.8),
            SnowPreset::Gentle => Self::make(340.0, 0.50, 0.41, 0.075, 0.015, 1.0, 14.0, 16.0, 14.0, 1.0),
            // A storm is dense, fine and fast, not big and fluffy
            SnowPreset::Storm => Self::make(800.0, 0.64, 0.32, 0.036, 0.004, 1.55, 70.0, 38.0, 75.0, 1.35),
        }
    }

    pub fn lerp(a: &Self, b: &Self, t: f64) -> Self {
        let m = |x: f64, y: f64| x + (y - x) * t;
        Self::make(m(a.density, b.density), m(a.speck, b.speck), m(a.tuft, b.tuft), m(a.large, b.large),
                   m(a.crystal, b.crystal), m(a.fall_speed, b.fall_speed), m(a.wind_mean, b.wind_mean),
                   m(a.turbulence, b.turbulence), m(a.gust, b.gust), m(a.accumulation, b.accumulation))
    }
}

/// The user's adjustments on top of the chosen weather; all 1 means "as designed"
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WeatherTuning {
    pub density: f64,
    pub flake_size: f64,
    pub fall_speed: f64,
    pub wind: f64,
    /// 0 switches accumulation off
    pub accumulation: f64,
}

impl Default for WeatherTuning {
    fn default() -> Self {
        Self { density: 1.0, flake_size: 1.0, fall_speed: 1.0, wind: 1.0, accumulation: 1.0 }
    }
}

/// Eases between presets and adds slow natural variation on top, so the snowfall is never static.
#[derive(Clone, Debug)]
pub struct Weather {
    preset: SnowPreset,
    /// A season's own base weather, used in place of the snow preset while it is set
    override_params: Option<WeatherParams>,
    current: WeatherParams,
    time: f64,
    /// Seconds for a preset change to be about two-thirds complete
    pub transition_tau: f64,
    /// Calm mode (Reduce Motion): little wind, no gusts, sparser snow
    pub calm: bool,
    calm_blend: f64,
    gust_boost: f64,
    intensity_shift: f64,
    pub tuning: WeatherTuning,
    pub seed: u64,
}

impl Weather {
    pub fn new(preset: SnowPreset, seed: u64) -> Self {
        Self {
            preset,
            override_params: None,
            current: WeatherParams::preset(preset),
            time: 0.0,
            transition_tau: 3.5,
            calm: false,
            calm_blend: 0.0,
            gust_boost: 0.0,
            intensity_shift: 0.0,
            tuning: WeatherTuning::default(),
            seed,
        }
    }

    pub fn preset(&self) -> SnowPreset {
        self.preset
    }
    /// Preset values after easing, before natural variation
    pub fn current(&self) -> &WeatherParams {
        &self.current
    }
    pub fn time(&self) -> f64 {
        self.time
    }
    /// A passing gust (atmospheric event): 1 at its peak, gone within seconds
    pub fn gust_boost(&self) -> f64 {
        self.gust_boost
    }
    /// A spell of heavier or lighter snow: eases back over about a minute
    pub fn intensity_shift(&self) -> f64 {
        self.intensity_shift
    }

    /// The season's base weather set with `set_override`, if any
    pub fn override_params(&self) -> Option<&WeatherParams> {
        self.override_params.as_ref()
    }

    /// What `current` eases toward: the season's own weather if one is set, otherwise the snow preset
    fn target(&self) -> WeatherParams {
        match self.override_params {
            Some(p) => p,
            None => WeatherParams::preset(self.preset),
        }
    }

    pub fn set_preset(&mut self, p: SnowPreset, immediate: bool) {
        self.preset = p;
        if immediate {
            self.current = self.target();
        }
    }

    /// Give a season its own base weather in place of the snow preset; `None` goes back to the
    /// preset. The change eases in like a preset change unless `immediate`. Slow variation, calm
    /// mode and the user's tuning apply on top as they do for snow.
    pub fn set_override(&mut self, p: Option<WeatherParams>, immediate: bool) {
        self.override_params = p;
        if immediate {
            self.current = self.target();
        }
    }

    /// A brief gust sweeps through
    pub fn trigger_gust(&mut self) {
        self.gust_boost = 1.0;
    }

    /// The snowfall thickens (positive) or thins (negative) for a while
    pub fn shift_intensity(&mut self, amount: f64) {
        self.intensity_shift = amount.clamp(-0.4, 0.5);
    }

    pub fn step(&mut self, dt: f64) {
        self.time += dt;
        self.gust_boost *= (-dt / 2.5).exp();
        self.intensity_shift *= (-dt / 45.0).exp();
        let k = 1.0 - (-dt / self.transition_tau).exp();
        self.current = WeatherParams::lerp(&self.current, &self.target(), k);
        self.calm_blend += ((if self.calm { 1.0 } else { 0.0 }) - self.calm_blend) * k;
    }

    /// Slow drift of overall intensity, about ±30% over a few minutes
    pub fn intensity(&self) -> f64 {
        1.0 + 0.22 * noise::value1(self.time / 95.0, self.seed)
            + 0.09 * noise::value1(self.time / 31.0, self.seed ^ 0x11)
            + self.intensity_shift
    }

    /// Prevailing wind direction and strength in -1...1; turns around slowly and passes through calm
    pub fn wind_direction(&self) -> f64 {
        let d = noise::value1(self.time / 180.0 + 0.37, self.seed ^ 0x22) * 2.6;
        d.clamp(-1.0, 1.0)
    }

    /// Parameters for this moment: eased preset, natural variation, calm mode
    pub fn effective(&self) -> WeatherParams {
        let mut p = self.current;
        let cb = self.calm_blend;
        let gb = self.gust_boost;
        p.density *= self.intensity() * (1.0 - 0.4 * cb);
        p.wind_mean *= 1.0 - 0.7 * cb;
        p.turbulence *= 1.0 - 0.7 * cb;
        p.gust *= 1.0 - cb;
        p.wind_mean *= 1.0 + 1.2 * gb;
        p.turbulence *= 1.0 + 0.8 * gb;
        p.gust = p.gust * (1.0 + 1.5 * gb) + 25.0 * gb * (1.0 - cb);
        p.density *= self.tuning.density;
        p.size_scale = self.tuning.flake_size;
        p.fall_speed *= self.tuning.fall_speed;
        p.wind_mean *= self.tuning.wind;
        p.turbulence *= 0.5 + 0.5 * self.tuning.wind;
        p.gust *= self.tuning.wind;
        p.accumulation *= self.tuning.accumulation;
        p
    }

    pub fn wind(&self) -> WindParams {
        let p = self.effective();
        WindParams { mean: p.wind_mean * self.wind_direction(), turbulence: p.turbulence, gust: p.gust }
    }
}
