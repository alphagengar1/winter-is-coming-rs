//! Seasons: which one is showing, what the calendar picks, and each season's own small set of settings.
//!
//! Winter is the snow the app has always had and keeps all of its own settings. Every other season
//! has one `SeasonTuning`. What falls in a season, and how it looks, is described elsewhere; this
//! file only names the seasons and stores the user's choices for them.

use serde::{Deserialize, Serialize};

/// The seasons, in menu order. `None` means nothing falls.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum Season {
    None,
    #[default]
    Winter,
    Autumn,
    Spring,
    Summer,
    Rain,
    Confetti,
    Halloween,
    Valentines,
    NewYear,
}

impl Season {
    pub const ALL: [Season; 10] = [
        Season::None,
        Season::Winter,
        Season::Autumn,
        Season::Spring,
        Season::Summer,
        Season::Rain,
        Season::Confetti,
        Season::Halloween,
        Season::Valentines,
        Season::NewYear,
    ];

    pub fn display_name(self) -> &'static str {
        match self {
            Season::None => "None",
            Season::Winter => "Winter",
            Season::Autumn => "Autumn",
            Season::Spring => "Spring",
            Season::Summer => "Summer",
            Season::Rain => "Rain",
            Season::Confetti => "Confetti",
            Season::Halloween => "Halloween",
            Season::Valentines => "Valentine's Day",
            Season::NewYear => "New Year",
        }
    }

    /// Position in `ALL`
    pub fn index(self) -> usize {
        self as usize
    }

    /// The season the calendar gives for a date (northern half of the world). `birthday` is (month, day).
    ///
    /// In order: the birthday gives Confetti; December 31 and January 1 give New Year; February 14
    /// gives Valentine's Day; October 25 to 31 give Halloween; otherwise December to February is
    /// Winter, March to May Spring, June to August Summer, September to November Autumn. Rain is
    /// never picked. A month outside 1...12 gives Winter.
    pub fn for_date(month: u32, day: u32, birthday: Option<(u32, u32)>) -> Season {
        if birthday == Some((month, day)) {
            return Season::Confetti;
        }
        match (month, day) {
            (12, 31) | (1, 1) => Season::NewYear,
            (2, 14) => Season::Valentines,
            (10, 25..=31) => Season::Halloween,
            (3..=5, _) => Season::Spring,
            (6..=8, _) => Season::Summer,
            (9..=11, _) => Season::Autumn,
            _ => Season::Winter,
        }
    }
}

/// The user's adjustments to one season; the numbers are multipliers and 1 means "as designed"
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SeasonTuning {
    /// How much falls
    pub amount: f64,
    pub size: f64,
    /// Fall speed
    pub speed: f64,
    pub wind: f64,
    /// What lands builds up on windows and the ground
    pub piles: bool,
    /// The season's string under the menu bar is shown (its "Christmas lights"); on to begin with
    pub lights: bool,
}

impl Default for SeasonTuning {
    fn default() -> Self {
        Self { amount: 1.0, size: 1.0, speed: 1.0, wind: 1.0, piles: true, lights: true }
    }
}

impl SeasonTuning {
    /// Keep every number inside the range the simulation was tuned for (the same ranges as winter's)
    pub fn clamped(&self) -> Self {
        fn c(v: f64, lo: f64, hi: f64) -> f64 {
            if v.is_finite() { v.max(lo).min(hi) } else { lo }
        }
        Self {
            amount: c(self.amount, 0.3, 2.0),
            size: c(self.size, 0.6, 1.6),
            speed: c(self.speed, 0.5, 1.8),
            wind: c(self.wind, 0.0, 2.0),
            piles: self.piles,
            lights: self.lights,
        }
    }
}

/// One `SeasonTuning` for every season except Winter and None
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct SeasonTunings {
    pub autumn: SeasonTuning,
    pub spring: SeasonTuning,
    pub summer: SeasonTuning,
    pub rain: SeasonTuning,
    pub confetti: SeasonTuning,
    pub halloween: SeasonTuning,
    pub valentines: SeasonTuning,
    pub new_year: SeasonTuning,
}

impl SeasonTunings {
    /// The tuning for a season. Winter and None have none of their own and give the default.
    pub fn get(&self, s: Season) -> SeasonTuning {
        match s {
            Season::None | Season::Winter => SeasonTuning::default(),
            Season::Autumn => self.autumn,
            Season::Spring => self.spring,
            Season::Summer => self.summer,
            Season::Rain => self.rain,
            Season::Confetti => self.confetti,
            Season::Halloween => self.halloween,
            Season::Valentines => self.valentines,
            Season::NewYear => self.new_year,
        }
    }

    /// The stored tuning for a season, to change it. Winter and None give `None`.
    pub fn get_mut(&mut self, s: Season) -> Option<&mut SeasonTuning> {
        match s {
            Season::None | Season::Winter => None,
            Season::Autumn => Some(&mut self.autumn),
            Season::Spring => Some(&mut self.spring),
            Season::Summer => Some(&mut self.summer),
            Season::Rain => Some(&mut self.rain),
            Season::Confetti => Some(&mut self.confetti),
            Season::Halloween => Some(&mut self.halloween),
            Season::Valentines => Some(&mut self.valentines),
            Season::NewYear => Some(&mut self.new_year),
        }
    }

    pub fn clamped(&self) -> Self {
        Self {
            autumn: self.autumn.clamped(),
            spring: self.spring.clamped(),
            summer: self.summer.clamped(),
            rain: self.rain.clamped(),
            confetti: self.confetti.clamped(),
            halloween: self.halloween.clamped(),
            valentines: self.valentines.clamped(),
            new_year: self.new_year.clamped(),
        }
    }
}
