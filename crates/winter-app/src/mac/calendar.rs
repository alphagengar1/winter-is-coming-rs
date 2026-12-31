//! The calendar: today's date on this Mac's clock, and the season that date asks for.
//!
//! The date is read from the C library that every Mac program is linked with, so no extra code is
//! pulled in for it. `season_change` is the whole decision and touches nothing, so it is tested
//! with made-up dates.

use std::ffi::{c_char, c_int, c_long};

use winter_core::{AppSettings, Season};

/// The C library's broken-down time, laid out as macOS declares it (`struct tm` in `<time.h>`)
#[repr(C)]
struct Tm {
    tm_sec: c_int,
    tm_min: c_int,
    tm_hour: c_int,
    tm_mday: c_int,
    /// Months since January: 0...11
    tm_mon: c_int,
    tm_year: c_int,
    tm_wday: c_int,
    tm_yday: c_int,
    tm_isdst: c_int,
    tm_gmtoff: c_long,
    tm_zone: *const c_char,
}

extern "C" {
    /// Seconds since 1970; `time_t` is a `long` on macOS
    fn time(out: *mut c_long) -> c_long;
    /// Fills `out` with the local date and time of `t`; gives back null when it cannot
    fn localtime_r(t: *const c_long, out: *mut Tm) -> *mut Tm;
}

/// A day on the local clock
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Today {
    /// 1...12
    pub month: u32,
    /// 1...31
    pub day: u32,
    /// 0...23
    pub hour: u32,
}

/// Now, in the time zone this Mac is set to. `None` when the C library cannot say.
pub fn today() -> Option<Today> {
    let mut tm = Tm {
        tm_sec: 0,
        tm_min: 0,
        tm_hour: 0,
        tm_mday: 0,
        tm_mon: 0,
        tm_year: 0,
        tm_wday: 0,
        tm_yday: 0,
        tm_isdst: 0,
        tm_gmtoff: 0,
        tm_zone: std::ptr::null(),
    };
    // SAFETY: both calls only write through the pointers given, which point at live values of the
    // types the C library expects
    let filled = unsafe {
        let now = time(std::ptr::null_mut());
        !localtime_r(&now, &mut tm).is_null()
    };
    if !filled {
        return None;
    }
    from_parts(tm.tm_mon, tm.tm_mday, tm.tm_hour)
}

/// The C library's numbers (month counted from 0) as a `Today`; `None` when one is out of range
fn from_parts(mon: c_int, mday: c_int, hour: c_int) -> Option<Today> {
    if !(0..=11).contains(&mon) || !(1..=31).contains(&mday) || !(0..=23).contains(&hour) {
        return None;
    }
    Some(Today { month: mon as u32 + 1, day: mday as u32, hour: hour as u32 })
}

/// The season the app should switch to on this day, if any: only while "Follow the Calendar" is
/// on, and only when the calendar's season (`Season::for_date`, with the user's birthday) is not
/// the one already showing.
pub fn season_change(settings: &AppSettings, today: Today) -> Option<Season> {
    if !settings.season_follows_calendar {
        return None;
    }
    let wanted = Season::for_date(today.month, today.day, settings.birthday());
    (wanted != settings.season).then_some(wanted)
}

/// A season picked by hand (the menu, or the Preferences popup): it shows, and the calendar no
/// longer decides
pub fn pick(settings: &mut AppSettings, season: Season) {
    settings.season = season;
    settings.season_follows_calendar = false;
}

/// "Follow the Calendar" switched on or off. Switched on, the date decides at once; switched off,
/// the season showing stays. `today` is `None` when the date could not be read: then only the
/// switch changes, and the next look at the clock sets the season.
pub fn follow(settings: &mut AppSettings, on: bool, today: Option<Today>) {
    settings.season_follows_calendar = on;
    if let Some(season) = today.and_then(|t| season_change(settings, t)) {
        settings.season = season;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(month: u32, day: u32) -> Today {
        Today { month, day, hour: 12 }
    }

    fn following(season: Season) -> AppSettings {
        AppSettings { season, season_follows_calendar: true, ..AppSettings::default() }
    }

    #[test]
    fn nothing_changes_while_the_calendar_is_not_followed() {
        // A season picked by hand stays, whatever the date
        let s = AppSettings { season: Season::Rain, season_follows_calendar: false, ..AppSettings::default() };
        for (m, d) in [(1, 1), (2, 14), (4, 10), (7, 4), (10, 31), (12, 25)] {
            assert_eq!(season_change(&s, day(m, d)), None);
        }
    }

    #[test]
    fn the_calendar_gives_the_season_of_the_date() {
        let s = following(Season::Winter);
        assert_eq!(season_change(&s, day(4, 10)), Some(Season::Spring));
        assert_eq!(season_change(&s, day(7, 4)), Some(Season::Summer));
        assert_eq!(season_change(&s, day(9, 1)), Some(Season::Autumn));
        assert_eq!(season_change(&s, day(10, 31)), Some(Season::Halloween));
        assert_eq!(season_change(&s, day(2, 14)), Some(Season::Valentines));
        assert_eq!(season_change(&s, day(12, 31)), Some(Season::NewYear));
        assert_eq!(season_change(&s, day(1, 1)), Some(Season::NewYear));
    }

    #[test]
    fn nothing_changes_when_the_right_season_already_shows() {
        assert_eq!(season_change(&following(Season::Winter), day(12, 20)), None);
        assert_eq!(season_change(&following(Season::Autumn), day(11, 30)), None);
        assert_eq!(season_change(&following(Season::Halloween), day(10, 25)), None);
        // So a second look on the same day asks for nothing more
        let mut s = following(Season::Winter);
        s.season = season_change(&s, day(5, 5)).unwrap();
        assert_eq!(season_change(&s, day(5, 5)), None);
    }

    #[test]
    fn the_day_after_a_holiday_goes_back_to_the_plain_season() {
        assert_eq!(season_change(&following(Season::Halloween), day(11, 1)), Some(Season::Autumn));
        assert_eq!(season_change(&following(Season::NewYear), day(1, 2)), Some(Season::Winter));
        assert_eq!(season_change(&following(Season::Valentines), day(2, 15)), Some(Season::Winter));
    }

    #[test]
    fn the_birthday_gives_confetti_and_only_on_that_day() {
        let mut s = following(Season::Summer);
        s.birthday_month = 7;
        s.birthday_day = 4;
        assert_eq!(season_change(&s, day(7, 4)), Some(Season::Confetti));
        assert_eq!(season_change(&s, day(7, 5)), None);
        s.season = Season::Confetti;
        assert_eq!(season_change(&s, day(7, 5)), Some(Season::Summer));
        // A birthday on a holiday wins over the holiday
        s.birthday_month = 10;
        s.birthday_day = 31;
        s.season = Season::Autumn;
        assert_eq!(season_change(&s, day(10, 31)), Some(Season::Confetti));
    }

    #[test]
    fn a_half_set_birthday_counts_as_none() {
        let mut s = following(Season::Summer);
        s.birthday_month = 7; // no day
        assert_eq!(season_change(&s, day(7, 4)), None);
    }

    #[test]
    fn rain_and_no_season_are_left_by_the_calendar_too() {
        // Following the calendar means the date decides, also over these two
        assert_eq!(season_change(&following(Season::Rain), day(4, 10)), Some(Season::Spring));
        assert_eq!(season_change(&following(Season::None), day(12, 20)), Some(Season::Winter));
    }

    #[test]
    fn a_season_picked_by_hand_stops_the_calendar() {
        let mut s = following(Season::Winter);
        pick(&mut s, Season::Rain);
        assert_eq!((s.season, s.season_follows_calendar), (Season::Rain, false));
        // and the date no longer moves it
        assert_eq!(season_change(&s, day(7, 4)), None);
        // Picking the season that already shows also stops it
        let mut s = following(Season::Winter);
        pick(&mut s, Season::Winter);
        assert_eq!((s.season, s.season_follows_calendar), (Season::Winter, false));
    }

    #[test]
    fn following_the_calendar_sets_the_season_at_once() {
        let mut s = AppSettings { season: Season::Rain, ..AppSettings::default() };
        follow(&mut s, true, Some(day(10, 28)));
        assert_eq!((s.season, s.season_follows_calendar), (Season::Halloween, true));
        // Switched off again: the season stays where the calendar left it
        follow(&mut s, false, Some(day(7, 4)));
        assert_eq!((s.season, s.season_follows_calendar), (Season::Halloween, false));
        // With no date to read, only the switch changes
        let mut s = AppSettings { season: Season::Rain, ..AppSettings::default() };
        follow(&mut s, true, None);
        assert_eq!((s.season, s.season_follows_calendar), (Season::Rain, true));
    }

    #[test]
    fn the_c_library_numbers_become_a_day() {
        assert_eq!(from_parts(0, 1, 0), Some(Today { month: 1, day: 1, hour: 0 }));
        assert_eq!(from_parts(11, 31, 23), Some(Today { month: 12, day: 31, hour: 23 }));
        assert_eq!(from_parts(12, 1, 0), None);
        assert_eq!(from_parts(-1, 1, 0), None);
        assert_eq!(from_parts(3, 0, 0), None);
        assert_eq!(from_parts(3, 32, 0), None);
        assert_eq!(from_parts(3, 5, 24), None);
    }

    #[test]
    fn the_clock_can_be_read() {
        // Whatever today is, the C library answers and the numbers are a real date
        let t = today().expect("the local date");
        assert!((1..=12).contains(&t.month) && (1..=31).contains(&t.day) && t.hour <= 23);
    }

    #[test]
    fn the_copy_of_struct_tm_has_the_size_macos_gives_it() {
        // Nine ints (36 bytes), 4 bytes of padding, a long and a pointer: 56 bytes on a 64-bit Mac
        assert_eq!(std::mem::size_of::<Tm>(), 56);
    }
}
