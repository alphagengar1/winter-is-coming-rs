//! Seasons: the new settings, the calendar, pieces that are not snow, a season's own weather, and
//! rain splashes. (Winter itself is checked by the other test files and by the pinned state in winter-app.)
mod common;
use common::*;
use std::collections::{BTreeSet, HashMap};
use winter_core::*;

const DT: f64 = 1.0 / 60.0;

// Settings

/// A settings file as the app wrote it before seasons existed: every old key, no new one.
const OLD_FILE: &str = r#"{"weather":"storm","density":1.4,"flakeSize":1.2,"fallSpeed":0.8,"wind":1.5,"accumulation":false,
    "accumulationSpeed":2.0,"maxHeight":0.5,"melting":true,"snowInFront":false,"windowSnow":false,"cursorStir":0.5,
    "companion":"hat","companionSize":1.3,"animation":0.7,"trail":"gold","trailIntensity":1.6,"bells":true,
    "bellVolume":0.3,"windAmbience":true,"ambientVolume":0.6,"muted":true,"lights":"multi","lightBrightness":1.2,
    "lightSpacing":30.0,"frost":0.4,"flyoverGap":600.0,"events":true,"characters":true,"frameRate":30,
    "particleBudget":0.5,"batterySaver":false,"pauseOnBattery":true,"pauseOnLowPower":true,
    "respectReduceMotion":false,"claudeCards":false,"claudeSounds":false,"claudeHotkeys":false,
    "claudeSnowman":false,"claudePet":"robot","claudePetSize":120.0,"claudeTrayFolded":true,
    "claudeLimitsOpen":true,"claudePetHover":false}"#;

const NEW_KEYS: [&str; 5] = ["season", "seasonFollowsCalendar", "seasonTuning", "birthdayMonth", "birthdayDay"];

#[test]
fn the_old_file_in_this_test_has_every_old_key_and_no_new_one() {
    let old: serde_json::Value = serde_json::from_str(OLD_FILE).unwrap();
    let old: BTreeSet<&str> = old.as_object().unwrap().keys().map(String::as_str).collect();
    let now: serde_json::Value = serde_json::from_slice(&AppSettings::default().encoded()).unwrap();
    let now: BTreeSet<&str> = now.as_object().unwrap().keys().map(String::as_str).collect();
    for key in NEW_KEYS {
        assert!(now.contains(key), "missing {key}");
        assert!(!old.contains(key));
    }
    let now_without_new: BTreeSet<&str> = now.iter().copied().filter(|k| !NEW_KEYS.contains(k)).collect();
    assert_eq!(old, now_without_new);
}

#[test]
fn an_old_settings_file_loads_as_before_and_as_winter_picked_by_hand() {
    let s = AppSettings::decode(Some(OLD_FILE.as_bytes()));
    let expected = AppSettings {
        weather: SnowPreset::Storm,
        density: 1.4,
        flake_size: 1.2,
        fall_speed: 0.8,
        wind: 1.5,
        accumulation: false,
        accumulation_speed: 2.0,
        max_height: 0.5,
        melting: true,
        snow_in_front: false,
        window_snow: false,
        cursor_stir: 0.5,
        companion: CursorPreset::Hat,
        companion_size: 1.3,
        animation: 0.7,
        trail: TrailStyle::Gold,
        trail_intensity: 1.6,
        bells: true,
        bell_volume: 0.3,
        wind_ambience: true,
        ambient_volume: 0.6,
        muted: true,
        lights: LightMode::Multi,
        light_brightness: 1.2,
        light_spacing: 30.0,
        frost: 0.4,
        flyover_gap: 600.0,
        events: true,
        characters: true,
        frame_rate: 30,
        particle_budget: 0.5,
        battery_saver: false,
        pause_on_battery: true,
        pause_on_low_power: true,
        respect_reduce_motion: false,
        claude_cards: false,
        claude_sounds: false,
        claude_hotkeys: false,
        claude_snowman: false,
        claude_pet: "robot".to_string(),
        claude_pet_size: 120.0,
        claude_tray_folded: true,
        claude_limits_open: true,
        claude_pet_hover: false,
        // What a file without the new keys must give
        season: Season::Winter,
        season_follows_calendar: false,
        season_tuning: SeasonTunings::default(),
        birthday_month: 0,
        birthday_day: 0,
    };
    assert_eq!(s, expected);
    assert_eq!(s.birthday(), None);
    assert_eq!(s.season_tuning.get(Season::Autumn), SeasonTuning { amount: 1.0, size: 1.0, speed: 1.0, wind: 1.0, piles: true, lights: false });
}

#[test]
fn the_new_settings_round_trip_with_their_json_names() {
    let mut s = AppSettings { season: Season::NewYear, season_follows_calendar: true, birthday_month: 7, birthday_day: 19, ..AppSettings::default() };
    s.season_tuning.autumn = SeasonTuning { amount: 1.5, size: 0.8, speed: 1.2, wind: 0.4, piles: false, lights: true };
    s.season_tuning.new_year.lights = true;
    let bytes = s.encoded();
    assert_eq!(AppSettings::decode(Some(&bytes)), s);

    let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(v["season"], "newYear");
    assert_eq!(v["seasonFollowsCalendar"], true);
    assert_eq!(v["birthdayMonth"], 7);
    assert_eq!(v["birthdayDay"], 19);
    assert_eq!(v["seasonTuning"]["autumn"]["amount"], 1.5);
    assert_eq!(v["seasonTuning"]["autumn"]["piles"], false);
    assert_eq!(v["seasonTuning"]["newYear"]["lights"], true);
    let names: BTreeSet<&str> = v["seasonTuning"].as_object().unwrap().keys().map(String::as_str).collect();
    assert_eq!(names, BTreeSet::from(["autumn", "confetti", "halloween", "newYear", "rain", "spring", "summer", "valentines"]));
    assert_eq!(s.birthday(), Some((7, 19)));

    // Through a real file too
    let dir = std::env::temp_dir().join(format!("wic-season-tests-{}", std::process::id()));
    let path = dir.join(AppSettings::FILE_NAME);
    s.save(&path).unwrap();
    assert_eq!(AppSettings::load(&path), s);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_tuning_with_keys_missing_keeps_the_defaults_for_the_rest() {
    let s = AppSettings::decode(Some(br#"{"season":"rain","seasonTuning":{"rain":{"amount":1.8},"someFutureSeason":{"amount":2}}}"#));
    assert_eq!(s.season, Season::Rain);
    assert_eq!(s.season_tuning.rain, SeasonTuning { amount: 1.8, ..SeasonTuning::default() });
    assert_eq!(s.season_tuning.autumn, SeasonTuning::default());
}

#[test]
fn a_season_this_version_does_not_know_reads_as_winter_and_keeps_the_rest() {
    let s = AppSettings::decode(Some(br#"{"season":"monsoon","density":1.7,"seasonFollowsCalendar":true}"#));
    assert_eq!(s.season, Season::Winter);
    assert_eq!(s.density, 1.7);
    assert!(s.season_follows_calendar);
    // Not text at all: still no failure, still the default
    for odd in [&br#"{"season":7,"bells":true}"#[..], br#"{"season":null,"bells":true}"#, br#"{"season":["autumn"],"bells":true}"#, br#"{"season":"","bells":true}"#] {
        let s = AppSettings::decode(Some(odd));
        assert_eq!(s.season, Season::Winter);
        assert!(s.bells);
    }
    // A tuning of the wrong shape is unreadable data like any other: the defaults, not a failure
    assert_eq!(AppSettings::decode(Some(br#"{"seasonTuning":"lots"}"#)), AppSettings::default());
}

#[test]
fn season_numbers_and_impossible_birthdays_are_put_right() {
    let s = AppSettings::decode(Some(
        br#"{"seasonTuning":{"spring":{"amount":50,"size":0.1,"speed":9,"wind":-4},"rain":{"amount":0}},"birthdayMonth":13,"birthdayDay":5}"#,
    ));
    assert_eq!(s.season_tuning.spring, SeasonTuning { amount: 2.0, size: 0.6, speed: 1.8, wind: 0.0, piles: true, lights: false });
    assert_eq!(s.season_tuning.rain.amount, 0.3);
    assert_eq!((s.birthday_month, s.birthday_day), (0, 0));

    let with = |m: i64, d: i64| {
        let s = AppSettings { birthday_month: m, birthday_day: d, ..AppSettings::default() }.clamped();
        (s.birthday_month, s.birthday_day)
    };
    assert_eq!(with(2, 29), (2, 29));
    assert_eq!(with(12, 31), (12, 31));
    assert_eq!(with(1, 1), (1, 1));
    assert_eq!(with(0, 12), (0, 0));
    assert_eq!(with(6, 0), (0, 0));
    assert_eq!(with(6, 32), (0, 0));
    assert_eq!(with(-3, 4), (0, 0));
    let nan = SeasonTuning { wind: f64::NAN, ..SeasonTuning::default() };
    assert_eq!(nan.clamped().wind, 0.0);
    assert_eq!(AppSettings::default(), AppSettings::default().clamped());
}

#[test]
fn seasons_have_their_names_order_and_tunings() {
    let names: Vec<&str> = Season::ALL.iter().map(|s| s.display_name()).collect();
    assert_eq!(names, ["None", "Winter", "Autumn", "Spring", "Summer", "Rain", "Confetti", "Halloween", "Valentine's Day", "New Year"]);
    let json: Vec<String> = Season::ALL.iter().map(|s| serde_json::to_string(s).unwrap()).collect();
    assert_eq!(json, ["\"none\"", "\"winter\"", "\"autumn\"", "\"spring\"", "\"summer\"", "\"rain\"", "\"confetti\"", "\"halloween\"",
                      "\"valentines\"", "\"newYear\""]);
    for (i, s) in Season::ALL.iter().enumerate() {
        assert_eq!(s.index(), i);
        assert_eq!(serde_json::from_str::<Season>(&json[i]).unwrap(), *s);
    }
    assert_eq!(Season::default(), Season::Winter);

    // Each season other than Winter and None has its own tuning
    let mut t = SeasonTunings::default();
    for (i, s) in Season::ALL.iter().enumerate() {
        match t.get_mut(*s) {
            Some(tuning) => tuning.amount = 1.0 + i as f64 * 0.01,
            None => assert!(matches!(s, Season::None | Season::Winter)),
        }
    }
    for (i, s) in Season::ALL.iter().enumerate() {
        let want = if matches!(s, Season::None | Season::Winter) { 1.0 } else { 1.0 + i as f64 * 0.01 };
        assert_eq!(t.get(*s).amount, want, "{}", s.display_name());
    }
}

#[test]
fn the_other_seasons_have_their_own_light_colours() {
    assert_eq!(LightMode::ALL, [LightMode::Off, LightMode::Warm, LightMode::Multi]);
    assert_eq!(LightMode::SEASONAL, [LightMode::Harvest, LightMode::Hearts, LightMode::Gala, LightMode::Blossom]);
    let names: Vec<&str> = LightMode::SEASONAL.iter().map(|m| m.display_name()).collect();
    assert_eq!(names, ["Orange and Purple", "Pink and Red", "Gold and White", "Blossom"]);
    let s = AppSettings { lights: LightMode::Harvest, ..AppSettings::default() };
    assert_eq!(AppSettings::decode(Some(&s.encoded())).lights, LightMode::Harvest);
}

// Calendar

#[test]
fn the_calendar_picks_the_season_for_every_day_of_the_year() {
    let days = [31u32, 29, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    for (m, &n) in days.iter().enumerate() {
        let month = m as u32 + 1;
        for day in 1..=n {
            let want = match (month, day) {
                (12, 31) | (1, 1) => Season::NewYear,
                (2, 14) => Season::Valentines,
                (10, d) if d >= 25 => Season::Halloween,
                (12, _) | (1, _) | (2, _) => Season::Winter,
                (3, _) | (4, _) | (5, _) => Season::Spring,
                (6, _) | (7, _) | (8, _) => Season::Summer,
                _ => Season::Autumn,
            };
            assert_eq!(Season::for_date(month, day, None), want, "{month}/{day}");
            assert_ne!(Season::for_date(month, day, None), Season::Rain);
            assert_ne!(Season::for_date(month, day, None), Season::None);
            // Someone else's birthday changes nothing
            let other = if (month, day) == (7, 19) { (7, 20) } else { (7, 19) };
            assert_eq!(Season::for_date(month, day, Some(other)), want);
            // The birthday itself is Confetti, whatever else the day is
            assert_eq!(Season::for_date(month, day, Some((month, day))), Season::Confetti, "{month}/{day}");
        }
    }
    // The edges of each rule, written out
    assert_eq!(Season::for_date(10, 24, None), Season::Autumn);
    assert_eq!(Season::for_date(10, 25, None), Season::Halloween);
    assert_eq!(Season::for_date(10, 31, None), Season::Halloween);
    assert_eq!(Season::for_date(11, 1, None), Season::Autumn);
    assert_eq!(Season::for_date(11, 30, None), Season::Autumn);
    assert_eq!(Season::for_date(12, 1, None), Season::Winter);
    assert_eq!(Season::for_date(12, 30, None), Season::Winter);
    assert_eq!(Season::for_date(12, 31, None), Season::NewYear);
    assert_eq!(Season::for_date(1, 1, None), Season::NewYear);
    assert_eq!(Season::for_date(1, 2, None), Season::Winter);
    assert_eq!(Season::for_date(2, 13, None), Season::Winter);
    assert_eq!(Season::for_date(2, 14, None), Season::Valentines);
    assert_eq!(Season::for_date(2, 15, None), Season::Winter);
    assert_eq!(Season::for_date(2, 29, None), Season::Winter);
    assert_eq!(Season::for_date(3, 1, None), Season::Spring);
    assert_eq!(Season::for_date(5, 31, None), Season::Spring);
    assert_eq!(Season::for_date(6, 1, None), Season::Summer);
    assert_eq!(Season::for_date(8, 31, None), Season::Summer);
    assert_eq!(Season::for_date(9, 1, None), Season::Autumn);
    // A birthday on a holiday wins over the holiday
    assert_eq!(Season::for_date(12, 31, Some((12, 31))), Season::Confetti);
    assert_eq!(Season::for_date(10, 31, Some((10, 31))), Season::Confetti);
    // The settings hand their birthday over in the form the calendar takes
    let s = AppSettings { birthday_month: 4, birthday_day: 2, ..AppSettings::default() };
    assert_eq!(Season::for_date(4, 2, s.birthday()), Season::Confetti);
    assert_eq!(Season::for_date(4, 3, s.birthday()), Season::Spring);
    // Dates that do not exist do not fail
    assert_eq!(Season::for_date(0, 0, None), Season::Winter);
    assert_eq!(Season::for_date(13, 40, None), Season::Winter);
}

// Pieces that are not snow

/// Two leaves: a common one and a rarer, bigger one. They glide from side to side and pile up.
static LEAF_PIECES: [PieceSpec; 2] = [
    PieceSpec {
        weight: 3.0,
        radius: [5.0, 10.0],
        alpha: [0.55, 0.95],
        terminal: [45.0, 90.0],
        response: 3.0,
        sway: [40.0, 110.0],
        sway_freq: [1.6, 3.0],
        lift: 0.6,
        spin: [0.0, 0.6],
        rock: 0.7,
        variants: 4,
        tints: 5,
    },
    PieceSpec {
        weight: 1.0,
        radius: [8.0, 14.0],
        alpha: [0.6, 0.95],
        terminal: [55.0, 100.0],
        response: 2.5,
        sway: [50.0, 120.0],
        sway_freq: [1.2, 2.4],
        lift: 0.5,
        spin: [0.0, 0.4],
        rock: 0.9,
        variants: 2,
        tints: 3,
    },
];
static LEAVES: FallSpec = FallSpec { pieces: &LEAF_PIECES, landing: Landing::Pile, area: 1.5, front: 0.2 };

/// Rain: one fast, straight piece that splashes and never piles.
static RAIN_PIECES: [PieceSpec; 1] = [PieceSpec {
    weight: 1.0,
    radius: [0.8, 1.6],
    alpha: [0.25, 0.6],
    terminal: [520.0, 900.0],
    response: 12.0,
    sway: [0.0, 0.0],
    sway_freq: [0.0, 0.0],
    lift: 0.0,
    spin: [0.0, 0.0],
    rock: 0.0,
    variants: 1,
    tints: 1,
}];
static RAIN: FallSpec = FallSpec { pieces: &RAIN_PIECES, landing: Landing::Splash, area: 2.0, front: 0.25 };
/// The same rain, except that it is simply gone when it lands
static DRIZZLE: FallSpec = FallSpec { pieces: &RAIN_PIECES, landing: Landing::Vanish, area: 2.0, front: 0.25 };

/// Still air with `density` pieces per reference area
const fn still(density: f64) -> WeatherParams {
    WeatherParams::new(density, 1.0, 0.0, 0.0, 0.0, 1.0)
}
static STILL_AIR: WeatherParams = still(400.0);

fn win1() -> WindowInfo {
    WindowInfo::new(1, Rect::new(200.0, 200.0, 600.0, 300.0))
}

fn world_of(spec: &'static FallSpec, weather: WeatherParams, seed: u64) -> World {
    let mut w = World::with(1500.0, 1000.0, SnowPreset::Gentle, seed, 1600);
    w.weather.set_override(Some(weather), true);
    w.flakes.set_fall(Some(spec));
    w
}

fn same_flakes(a: &FlakeSystem, b: &FlakeSystem) -> bool {
    a.count() == b.count() && a.flakes().iter().zip(b.flakes()).all(|(x, y)| format!("{x:?}") == format!("{y:?}"))
}

#[test]
fn a_fall_spec_can_be_set_and_taken_away() {
    let mut w = World::new(1500.0, 1000.0, SnowPreset::Gentle);
    assert!(w.flakes.fall().is_none());
    w.run(2.0);
    assert!(w.flakes.count() > 0);
    w.flakes.set_fall(Some(&LEAVES));
    assert_eq!(w.flakes.count(), 0, "switching clears what is in the air");
    assert!(std::ptr::eq(w.flakes.fall().unwrap(), &LEAVES));
    w.run(2.0);
    assert!(w.flakes.count() > 0);
    w.flakes.set_fall(None);
    assert_eq!(w.flakes.count(), 0);
    assert!(w.flakes.fall().is_none());
}

#[test]
fn the_mix_follows_the_weights() {
    let mut w = world_of(&LEAVES, still(1500.0), 5);
    let eff = w.weather.effective();
    w.flakes.populate(&w.env, &eff, &w.surfaces);
    let n = w.flakes.count();
    assert!(n > 1200, "{n}");
    let common = w.flakes.flakes().iter().filter(|f| f.kind == 0).count();
    close(common as f64 / n as f64, 0.75, 0.05);
    assert!(w.flakes.flakes().iter().all(|f| f.kind <= 1));
}

#[test]
fn a_piece_with_no_weight_is_never_picked_and_an_empty_mix_spawns_nothing() {
    static PIECES: [PieceSpec; 3] = [
        PieceSpec { weight: 0.0, ..LEAF_PIECES[0] },
        PieceSpec { weight: 2.0, ..LEAF_PIECES[1] },
        PieceSpec { weight: 0.0, ..LEAF_PIECES[0] },
    ];
    static ONLY_SECOND: FallSpec = FallSpec { pieces: &PIECES, landing: Landing::Pile, area: 1.5, front: 0.2 };
    static NOTHING: FallSpec = FallSpec { pieces: &[], landing: Landing::Pile, area: 1.5, front: 0.2 };
    let mut w = world_of(&ONLY_SECOND, STILL_AIR, 5);
    w.run(5.0);
    assert!(w.flakes.count() > 50);
    assert!(w.flakes.flakes().iter().all(|f| f.kind == 1));

    let mut w = world_of(&NOTHING, STILL_AIR, 5);
    w.run(5.0);
    assert_eq!(w.flakes.count(), 0);
    assert_eq!(w.flakes.spawned(), 0);
}

#[test]
fn only_the_first_four_pieces_are_used() {
    static PIECES: [PieceSpec; 6] = [LEAF_PIECES[0]; 6];
    static SIX: FallSpec = FallSpec { pieces: &PIECES, landing: Landing::Vanish, area: 0.0, front: 0.0 };
    assert_eq!(SIX.used_pieces().len(), 4);
    let mut w = world_of(&SIX, still(1500.0), 9);
    let eff = w.weather.effective();
    w.flakes.populate(&w.env, &eff, &w.surfaces);
    let kinds: BTreeSet<u8> = w.flakes.flakes().iter().map(|f| f.kind).collect();
    assert_eq!(kinds, BTreeSet::from([0, 1, 2, 3]));
}

#[test]
fn pieces_take_their_numbers_from_the_spec() {
    let mut w = world_of(&LEAVES, STILL_AIR, 11);
    w.env.foreground_fraction = LEAVES.front;
    w.weather.tuning.flake_size = 1.0;
    w.run(20.0);
    assert!(w.flakes.count() > 150);
    let mut tints = BTreeSet::new();
    let mut variants = BTreeSet::new();
    let (mut near_size, mut near_n, mut far_size, mut far_n, mut front) = (0.0, 0, 0.0, 0, 0);
    for f in w.flakes.flakes() {
        let p = &LEAF_PIECES[f.kind as usize];
        assert!(f.variant < p.variants && f.tint < p.tints, "{f:?}");
        assert!(f.size >= p.radius[0] * 0.85 - 1e-9 && f.size <= p.radius[1] * 1.15 + 1e-9, "{f:?}");
        assert!(f.alpha >= p.alpha[0] - 0.05 - 1e-9 && f.alpha <= 0.98, "{f:?}");
        assert!(f.terminal >= p.terminal[0] * 0.9 - 1e-9 && f.terminal <= p.terminal[1] * 1.1 + 1e-9, "{f:?}");
        assert!(f.flutter_freq >= p.sway_freq[0] && f.flutter_freq <= p.sway_freq[1]);
        assert!(f.flutter_amp >= p.sway[0] && f.flutter_amp <= p.sway[1]);
        assert!(f.rot_speed.abs() >= p.spin[0] && f.rot_speed.abs() <= p.spin[1]);
        assert_eq!(f.response, p.response);
        assert!(f.band <= 2);
        assert!(!f.front || f.band <= 1, "only far pieces fall in front of windows");
        front += f.front as usize;
        if f.kind == 0 {
            tints.insert(f.tint);
            variants.insert(f.variant);
            if f.band == 2 {
                near_size += f.size;
                near_n += 1;
            } else if f.band == 0 {
                far_size += f.size;
                far_n += 1;
            }
        }
    }
    assert_eq!(tints, BTreeSet::from([0, 1, 2, 3, 4]), "every colour turns up");
    assert_eq!(variants, BTreeSet::from([0, 1, 2, 3]), "every picture turns up");
    assert!(near_size / near_n as f64 > far_size / far_n as f64 * 1.3, "near pieces are bigger");
    assert!(front > 0, "some far pieces fall in front of windows");
    assert!(w.flakes.flakes().iter().any(|f| f.rot_speed > 0.0) && w.flakes.flakes().iter().any(|f| f.rot_speed < 0.0));

    // The user's size setting scales pieces as it scales snowflakes
    let mean = |k: f64| {
        let mut w = world_of(&LEAVES, STILL_AIR, 11);
        w.weather.tuning.flake_size = k;
        w.run(8.0);
        w.flakes.flakes().iter().map(|f| f.size).sum::<f64>() / w.flakes.count() as f64
    };
    close(mean(1.5) / mean(1.0), 1.5, 0.1);

    // No pieces in front when the share is zero
    let mut w = world_of(&LEAVES, STILL_AIR, 11);
    w.env.foreground_fraction = 0.0;
    w.run(8.0);
    assert!(w.flakes.flakes().iter().all(|f| !f.front));
}

#[test]
fn leaves_sway_and_sink_slower_than_their_terminal_speed() {
    let mut w = world_of(&LEAVES, STILL_AIR, 3);
    w.run(10.0);
    // Averaged over many leaves and three seconds: the share of its terminal speed a leaf sinks at
    let (mut share, mut n) = (0.0, 0usize);
    let mut widest: f64 = 0.0;
    // A flake's terminal speed is a random number of its own, so it tells flakes apart
    let before: HashMap<u64, f64> = w.flakes.flakes().iter().map(|f| (f.terminal.to_bits(), f.vx)).collect();
    for _ in 0..180 {
        w.run(DT);
        for f in w.flakes.flakes() {
            share += -f.vy / f.terminal;
            n += 1;
            widest = widest.max(f.vx.abs());
            assert!(f.vy < 0.0, "a leaf never rises in still air: {f:?}");
        }
    }
    let share = share / n as f64;
    // Lift 0.6 and 0.5: about 1 - lift / 2
    assert!(share > 0.6 && share < 0.85, "share {share}");
    assert!(widest > 60.0, "widest {widest}");
    // Side to side, not one way: three seconds later a good share of the same leaves glide the other way
    let (mut same, mut turned) = (0, 0);
    for f in w.flakes.flakes() {
        if let Some(b) = before.get(&f.terminal.to_bits()) {
            if f.vx.signum() == b.signum() { same += 1 } else { turned += 1 }
        }
    }
    assert!(same + turned > 50);
    assert!(turned * 5 > same + turned, "{turned} of {} turned round", same + turned);
    let mean_vx = w.flakes.flakes().iter().map(|f| f.vx).sum::<f64>() / w.flakes.count() as f64;
    assert!(mean_vx.abs() < 15.0, "no drift in still air: {mean_vx}");

    // Rain in the same air: straight down at its terminal speed
    let mut r = world_of(&RAIN, STILL_AIR, 3);
    r.run(3.0);
    assert!(r.flakes.count() > 50);
    for f in r.flakes.flakes() {
        close(-f.vy / f.terminal, 1.0, 1e-6);
        close(f.vx, 0.0, 1e-6);
    }
}

#[test]
fn a_leaf_sinks_slowest_while_it_glides_fastest_and_rocks_in_time() {
    // One kind of leaf with a lot of lift, so the pattern is easy to measure
    static PIECES: [PieceSpec; 1] =
        [PieceSpec { weight: 1.0, lift: 0.8, response: 8.0, spin: [0.0, 0.0], rock: 0.5, sway_freq: [2.0, 2.0], ..LEAF_PIECES[0] }];
    static GLIDER: FallSpec = FallSpec { pieces: &PIECES, landing: Landing::Vanish, area: 0.0, front: 0.0 };
    let mut w = world_of(&GLIDER, STILL_AIR, 8);
    w.run(6.0);
    let (mut fast, mut fast_n, mut slow, mut slow_n) = (0.0, 0, 0.0, 0);
    let (mut lean, mut lean_n) = (0.0, 0);
    for _ in 0..240 {
        // The angle with the rocking taken out stays put, because these leaves have no steady spin
        let steady: HashMap<u64, f64> = w.flakes.flakes().iter().map(|f| (f.terminal.to_bits(), f.rot - 0.5 * f.phase.sin())).collect();
        w.run(DT);
        for f in w.flakes.flakes() {
            if let Some(s) = steady.get(&f.terminal.to_bits()) {
                lean += ((f.rot - 0.5 * f.phase.sin()) - s).abs();
                lean_n += 1;
            }
        }
        for f in w.flakes.flakes() {
            let s = f.phase.sin().abs();
            if s > 0.9 {
                fast += -f.vy / f.terminal;
                fast_n += 1;
            } else if s < 0.3 {
                slow += -f.vy / f.terminal;
                slow_n += 1;
            }
        }
    }
    let (gliding, turning) = (fast / fast_n as f64, slow / slow_n as f64);
    assert!(gliding < turning - 0.2, "sinks at {gliding} of terminal while gliding, {turning} while turning round");
    assert!(gliding > 0.15, "it never stops in the air: {gliding}");
    // The rocking follows sin(phase) to within the error of one step
    assert!(lean_n > 1000);
    assert!(lean / (lean_n as f64) < 1e-3, "{}", lean / lean_n as f64);
}

#[test]
fn the_number_in_the_air_follows_the_weather_for_slow_and_fast_pieces() {
    for (spec, name) in [(&LEAVES, "leaves"), (&RAIN, "rain")] {
        let mut w = world_of(spec, STILL_AIR, 21);
        w.run(40.0);
        let target = w.flakes.target_count(&w.env, &w.weather.effective());
        let mut mean = 0.0;
        for _ in 0..120 {
            w.run(DT * 10.0);
            mean += w.flakes.count() as f64 / 120.0;
        }
        assert!(target > 100.0);
        assert!((mean / target - 1.0).abs() < 0.25, "{name}: {mean} in the air, the weather wants {target}");
    }
    // Snow's own number, from the same formula: speeds from 22 to 92 and no lift
    static SNOWLIKE: [PieceSpec; 1] = [PieceSpec { terminal: [22.0, 92.0], lift: 0.0, ..LEAF_PIECES[0] }];
    let spec = FallSpec { pieces: &SNOWLIKE, landing: Landing::Pile, area: 2.0, front: 0.25 };
    close(spec.mean_inverse_speed(), 0.02044, 1e-5);
    // One speed: just 1 / speed; lift makes it count as slower; the mix is weighted
    static FLAT: [PieceSpec; 2] = [
        PieceSpec { weight: 1.0, terminal: [100.0, 100.0], lift: 0.0, ..LEAF_PIECES[0] },
        PieceSpec { weight: 3.0, terminal: [50.0, 50.0], lift: 1.0, ..LEAF_PIECES[0] },
    ];
    let spec = FallSpec { pieces: &FLAT, landing: Landing::Pile, area: 2.0, front: 0.25 };
    close(spec.mean_inverse_speed(), (1.0 * 0.01 + 3.0 * 0.04) / 4.0, 1e-12);
    assert!(FallSpec { pieces: &[], landing: Landing::Pile, area: 2.0, front: 0.25 }.mean_inverse_speed() > 0.0);
}

#[test]
fn leaves_pile_up_where_they_land() {
    // Start with leaves all the way down the screen, so they land from the first second on
    let start = |spec: &'static FallSpec| {
        let mut w = world_of(spec, STILL_AIR, 4);
        w.surfaces.update(&[win1()], DT, 0.0, &mut w.powder, keep);
        let eff = w.weather.effective();
        w.flakes.populate(&w.env, &eff, &w.surfaces);
        w
    };
    let mut w = start(&LEAVES);
    w.run_windows(20.0, &[win1()]);
    assert!(w.flakes.landed() > 100);
    assert!(w.surfaces.ground().field.area() > 0.0);
    assert!(w.surfaces.surface(1).expect("no window pile").field.area() > 0.0, "leaves pile on windows too");
    let first = w.surfaces.total_area();
    w.run_windows(20.0, &[win1()]);
    assert!(w.surfaces.total_area() > first * 1.5, "the pile keeps growing: {first} then {}", w.surfaces.total_area());
    assert_eq!(w.flakes.drain_landings().count(), 0, "landings are only recorded for splashes");

    // Three times the area per landing builds a much bigger pile from the same leaves
    static THICK: FallSpec = FallSpec { pieces: &LEAF_PIECES, landing: Landing::Pile, area: 4.5, front: 0.2 };
    let mut t = start(&THICK);
    t.run_windows(20.0, &[win1()]);
    assert!(t.surfaces.total_area() > first * 2.0, "{first} against {}", t.surfaces.total_area());

    // The user's "piles off" (accumulation 0) leaves nothing, as for snow
    let mut off = world_of(&LEAVES, STILL_AIR, 4);
    off.weather.tuning.accumulation = 0.0;
    off.run_windows(30.0, &[win1()]);
    assert!(off.flakes.landed() > 0);
    assert_eq!(off.surfaces.total_area(), 0.0);
}

#[test]
fn rain_never_piles_and_its_landings_are_recorded_on_the_surface_line() {
    let mut w = world_of(&RAIN, STILL_AIR, 6);
    let window = win1();
    let (mut on_ground, mut on_window, mut most) = (0u64, 0u64, 0usize);
    for _ in 0..(20 * 60) {
        w.time += DT;
        w.surfaces.update(&[window], DT, w.time, &mut w.powder, keep);
        w.weather.step(DT);
        w.wind.update(w.time, DT, w.weather.wind());
        let eff = w.weather.effective();
        let landed_before = w.flakes.landed();
        w.flakes.step(DT, &w.env, &w.wind, &mut w.surfaces, &eff);
        let landed_now = (w.flakes.landed() - landed_before) as usize;
        let landings: Vec<(f64, f64)> = w.flakes.drain_landings().collect();
        assert_eq!(landings.len(), landed_now.min(FlakeSystem::MAX_LANDINGS), "one record for each landing");
        most = most.max(landings.len());
        for (x, y) in landings {
            if y == 0.0 {
                on_ground += 1;
            } else {
                // The only other surface is the top of the window
                assert_eq!(y, window.rect.max_y(), "landing at {x}, {y}");
                assert!(x >= window.rect.min_x && x < window.rect.max_x());
                on_window += 1;
            }
        }
        assert_eq!(w.flakes.drain_landings().count(), 0, "draining empties the list");
        w.powder.step(DT, w.time, &w.wind, &mut w.surfaces);
    }
    assert!(on_ground > 500, "{on_ground}");
    assert!(on_window > 100, "{on_window}");
    assert!(most <= FlakeSystem::MAX_LANDINGS);
    assert_eq!(w.surfaces.total_area(), 0.0, "rain never piles");
    assert_eq!(w.powder.count(), 0);

    // A step empties the list even if nobody drained it
    let mut w = world_of(&RAIN, STILL_AIR, 6);
    w.run(10.0);
    assert!(w.flakes.landed() > 500);
    assert!(w.flakes.drain_landings().count() <= FlakeSystem::MAX_LANDINGS);

    // Landing::Vanish: nothing piles and nothing is recorded
    let mut v = world_of(&DRIZZLE, STILL_AIR, 6);
    for _ in 0..600 {
        v.run(DT);
        assert_eq!(v.flakes.drain_landings().count(), 0);
    }
    assert!(v.flakes.landed() > 500);
    assert_eq!(v.surfaces.total_area(), 0.0);
}

#[test]
fn no_more_than_sixty_four_landings_are_kept_from_one_step() {
    let mut w = World::with(1500.0, 1000.0, SnowPreset::Gentle, 6, 1600);
    w.weather.set_override(Some(still(3000.0)), true);
    w.flakes.set_fall(Some(&RAIN));
    w.run(5.0);
    // One long step lands a great many drops at once
    let before = w.flakes.landed();
    let eff = w.weather.effective();
    w.flakes.step(0.5, &w.env, &w.wind, &mut w.surfaces, &eff);
    assert!(w.flakes.landed() - before > 64);
    assert_eq!(w.flakes.drain_landings().count(), FlakeSystem::MAX_LANDINGS);
}

#[test]
fn the_last_landing_height_follows_the_pile() {
    let mut surfaces = SurfaceManager::single(1000.0, 800.0, 1);
    // On the bare ground: the bottom of the display
    assert!(matches!(surfaces.contact(300.0, 5.0, -1.0, 40.0, true, false, i64::MIN, 1.0, Some(0)), Contact::Landed(_)));
    assert_eq!(surfaces.last_landing_y(), 0.0);
    // The next one at the same place lands on what the first left: higher than the bare ground
    let col = surfaces.ground().field.col(300.0).unwrap();
    let top = surfaces.ground().field.surface(col);
    assert!(top > 0.0);
    assert!(matches!(surfaces.contact(300.0, top + 3.0, top - 1.0, 0.0, true, false, i64::MIN, 1.0, Some(0)), Contact::Landed(_)));
    assert_eq!(surfaces.last_landing_y(), top);
    // A miss changes nothing
    assert_eq!(surfaces.contact(300.0, 500.0, 400.0, 1.0, true, false, i64::MIN, 1.0, Some(0)), Contact::None);
    assert_eq!(surfaces.last_landing_y(), top);
    // The Dock
    let mut powder = PowderSystem::new(10, 1);
    surfaces.set_dock(Some(Rect::new(400.0, 0.0, 200.0, 60.0)), &mut powder, 0.0);
    assert!(matches!(surfaces.contact(500.0, 62.0, 58.0, 0.0, true, false, i64::MIN, 1.0, Some(0)), Contact::Landed(_)));
    assert_eq!(surfaces.last_landing_y(), 60.0);
}

#[test]
fn two_runs_with_the_same_seed_match_flake_for_flake() {
    for spec in [&LEAVES, &RAIN] {
        let mut a = world_of(spec, STILL_AIR, 77);
        let mut b = world_of(spec, STILL_AIR, 77);
        // With wind and a window too, so every part of the step is in play
        a.weather.set_override(Some(WeatherParams::new(400.0, 1.0, 30.0, 20.0, 25.0, 1.0)), true);
        b.weather.set_override(Some(WeatherParams::new(400.0, 1.0, 30.0, 20.0, 25.0, 1.0)), true);
        a.run_windows(8.0, &[win1()]);
        b.run_windows(8.0, &[win1()]);
        assert!(a.flakes.count() > 100);
        assert!(same_flakes(&a.flakes, &b.flakes));
        assert_eq!(a.surfaces.total_area(), b.surfaces.total_area());
        // A different seed gives a different run
        let mut c = world_of(spec, STILL_AIR, 78);
        c.run_windows(8.0, &[win1()]);
        assert!(!same_flakes(&a.flakes, &c.flakes));
    }
}

#[test]
fn taking_the_fall_spec_away_gives_snow_again() {
    // A system that was never anything but snow, and one that was told "snow" in so many words
    let mut plain = World::new(1500.0, 1000.0, SnowPreset::Gentle);
    let mut told = World::new(1500.0, 1000.0, SnowPreset::Gentle);
    told.flakes.set_fall(None);
    told.weather.set_override(None, true);
    plain.run_windows(8.0, &[win1()]);
    told.run_windows(8.0, &[win1()]);
    assert!(plain.flakes.count() > 100);
    assert!(same_flakes(&plain.flakes, &told.flakes));
    assert_eq!(plain.surfaces.total_area(), told.surfaces.total_area());

    // After a spell of leaves: snow again, with snow's numbers
    let mut w = world_of(&LEAVES, STILL_AIR, 42);
    w.run(5.0);
    assert!(w.flakes.flakes().iter().any(|f| f.tint > 0));
    w.flakes.set_fall(None);
    w.weather.set_override(None, true);
    w.run(10.0);
    assert!(w.flakes.count() > 100);
    let mut kinds = BTreeSet::new();
    for f in w.flakes.flakes() {
        assert_eq!(f.tint, 0);
        assert!(f.size < 7.0, "a snowflake, not a leaf: {f:?}");
        assert!(f.variant < FlakeSystem::VARIANT_COUNTS[f.kind as usize] as u8);
        assert!(f.terminal <= 92.0 * 1.15 + 1e-9);
        kinds.insert(f.kind);
    }
    assert!(kinds.contains(&(FlakeKind::Speck as u8)) && kinds.contains(&(FlakeKind::Tuft as u8)));
    assert_eq!(w.flakes.drain_landings().count(), 0);
}

#[test]
fn pieces_never_exceed_capacity_and_fade_behind_windows_like_snow() {
    let mut w = World::with(1500.0, 1000.0, SnowPreset::Gentle, 42, 300);
    w.weather.set_override(Some(still(5000.0)), true);
    w.flakes.set_fall(Some(&LEAVES));
    let windows = [win1()];
    let eff = w.weather.effective();
    w.flakes.populate(&w.env, &eff, &w.surfaces);
    assert_eq!(w.flakes.count(), 300);
    let mut faded = false;
    for _ in 0..600 {
        w.run_windows(DT, &windows);
        assert!(w.flakes.count() <= 300);
        for f in w.flakes.flakes() {
            assert!(f.fade > 0.0 && f.fade <= 1.0);
            assert!(f.x >= -40.0 - 1e-9 && f.x <= 1540.0 + 1e-9, "wraps at the sides: {}", f.x);
            faded |= f.fade < 1.0;
        }
    }
    assert!(faded, "pieces behind the window fade out");
}

// A season's own weather

#[test]
fn a_seasons_weather_eases_in_and_out() {
    let gentle = WeatherParams::preset(SnowPreset::Gentle);
    let autumn = WeatherParams::new(90.0, 1.2, 40.0, 30.0, 50.0, 0.5);
    let mut w = Weather::new(SnowPreset::Gentle, 1);
    assert!(w.override_params().is_none());

    w.set_override(Some(autumn), false);
    assert_eq!(w.override_params(), Some(&autumn));
    assert_eq!(*w.current(), gentle, "nothing jumps");
    w.step(w.transition_tau);
    // One time constant: about 63% of the way
    let part = |from: f64, to: f64, now: f64| (now - from) / (to - from);
    close(part(gentle.density, autumn.density, w.current().density), 0.632, 0.01);
    close(part(gentle.wind_mean, autumn.wind_mean, w.current().wind_mean), 0.632, 0.01);
    close(part(gentle.accumulation, autumn.accumulation, w.current().accumulation), 0.632, 0.01);
    for _ in 0..(40 * 60) {
        w.step(DT);
    }
    close(w.current().density, autumn.density, 0.01);
    close(w.current().fall_speed, autumn.fall_speed, 1e-4);
    close(w.current().turbulence, autumn.turbulence, 0.01);
    close(w.current().gust, autumn.gust, 0.01);

    // The snow preset can change underneath without showing
    w.set_preset(SnowPreset::Storm, true);
    assert_eq!(w.preset(), SnowPreset::Storm);
    assert_eq!(*w.current(), autumn);
    w.step(5.0);
    close(w.current().density, autumn.density, 1e-9);

    // The user's tuning, calm mode and slow variation still apply on top
    let base = w.effective();
    close(base.density, autumn.density * w.intensity(), 1e-6);
    w.tuning = WeatherTuning { density: 2.0, flake_size: 1.3, fall_speed: 0.5, wind: 0.0, accumulation: 0.0 };
    let tuned = w.effective();
    close(tuned.density, base.density * 2.0, 1e-9);
    assert_eq!(tuned.size_scale, 1.3);
    close(tuned.fall_speed, autumn.fall_speed * 0.5, 1e-9);
    assert_eq!(tuned.wind_mean, 0.0);
    assert_eq!(tuned.accumulation, 0.0);
    w.tuning = WeatherTuning::default();
    w.calm = true;
    for _ in 0..(40 * 60) {
        w.step(DT);
    }
    assert!(w.effective().wind_mean < autumn.wind_mean * 0.35);
    assert!(w.effective().gust < 0.01);
    w.calm = false;

    // And out again: back to the preset, eased
    w.set_override(None, false);
    assert!(w.override_params().is_none());
    close(w.current().density, autumn.density, 1e-9);
    w.step(w.transition_tau);
    let storm = WeatherParams::preset(SnowPreset::Storm);
    close(part(autumn.density, storm.density, w.current().density), 0.632, 0.01);
    for _ in 0..(40 * 60) {
        w.step(DT);
    }
    close(w.current().density, storm.density, 0.01);

    // Immediately, both ways
    w.set_override(Some(autumn), true);
    assert_eq!(*w.current(), autumn);
    w.set_override(None, true);
    assert_eq!(*w.current(), storm);
}

#[test]
fn weather_for_a_season_can_be_written_as_numbers() {
    const P: WeatherParams = WeatherParams::new(120.0, 1.1, 30.0, 20.0, 40.0, 0.6);
    assert_eq!((P.density, P.fall_speed, P.wind_mean, P.turbulence, P.gust, P.accumulation), (120.0, 1.1, 30.0, 20.0, 40.0, 0.6));
    assert_eq!(P.size_scale, 1.0);
    close(P.speck + P.tuft + P.large + P.crystal, 1.0, 1e-12);
    assert_eq!(STILL_AIR.density, 400.0);
}

// Rain splashes

#[test]
fn splash_droplets_jump_fall_back_to_the_surface_and_are_gone_in_under_half_a_second() {
    let mut powder = PowderSystem::new(400, 2);
    let mut surfaces = SurfaceManager::single(1500.0, 950.0, 2);
    let mut wind = WindField::new(1500.0, 950.0, 2);
    wind.update(0.0, 0.0, WindParams::new(80.0, 0.0, 0.0));
    let mut sizes = BTreeSet::new();
    for k in 0..60 {
        let before = powder.count();
        powder.emit_splash(100.0 + k as f64 * 20.0, 0.0);
        sizes.insert(powder.count() - before);
    }
    assert_eq!(sizes, BTreeSet::from([2, 3]), "two or three droplets a splash");
    let n = powder.count();
    let (mut left, mut right) = (0, 0);
    for g in powder.grains() {
        assert_eq!(g.kind, PowderSystem::SPLASH_KIND);
        assert_eq!(g.variant, 0);
        assert!(g.vx.abs() >= 20.0 && g.vx.abs() <= 70.0);
        assert!(g.vy >= 40.0 && g.vy <= 110.0);
        assert!(g.size >= 0.6 && g.size <= 1.1);
        assert!(g.alpha >= 0.5 && g.alpha <= 0.8);
        // It lives as long as its flight up and back down to where it started
        close(g.life, 2.0 * g.vy / 600.0, 1e-12);
        assert!(g.life > 0.1 && g.life < 0.4);
        assert_eq!(g.mass, 0.0);
        assert_eq!(g.opacity(), g.alpha);
        if g.vx < 0.0 { left += 1 } else { right += 1 }
    }
    assert!(left > n / 4 && right > n / 4, "out to both sides: {left} left, {right} right");

    // Up first, then back down to the surface they came from, without landing
    let start: Vec<(f64, f64)> = powder.grains().iter().map(|g| (g.vx, g.vy)).collect();
    for step in 0..6 {
        powder.step(DT, step as f64 * DT, &wind, &mut surfaces);
    }
    assert_eq!(powder.count(), n, "none gone after a tenth of a second");
    for (g, (vx, vy)) in powder.grains().iter().zip(&start) {
        assert!(g.y > 0.0, "it jumped");
        assert_eq!(g.vx, *vx, "the wind does not carry it");
        close(g.vy, vy - 600.0 * 6.0 * DT, 1e-9);
    }
    let mut lowest = f64::MAX;
    let mut faded = false;
    for step in 6..24 {
        powder.step(DT, step as f64 * DT, &wind, &mut surfaces);
        for i in 0..powder.count() {
            let g = &powder.grains()[i];
            let o = powder.opacity(i);
            assert!((0.0..=g.alpha).contains(&o));
            if g.age / g.life < 0.5 {
                assert_eq!(o, g.alpha, "full strength for the first half of its life");
            } else {
                close(o, g.alpha * (1.0 - (g.age / g.life - 0.5) / 0.5), 1e-9);
                faded |= o < g.alpha;
            }
            lowest = lowest.min(g.y);
        }
    }
    assert!(faded);
    // Each ends where it started: at most a step's fall (under 2 px) below the surface
    assert!(lowest > -2.0, "a droplet sank {:.1} px below the surface", -lowest);
    for step in 24..30 {
        powder.step(DT, step as f64 * DT, &wind, &mut surfaces);
    }
    assert_eq!(powder.count(), 0, "all gone within half a second");
    assert_eq!(surfaces.total_area(), 0.0, "a splash leaves no pile");
    assert_eq!(powder.emitted_mass(), 0.0);
    assert_eq!(powder.settled_mass(), 0.0);
    assert_eq!(powder.dispersed_mass(), 0.0);

    // Never more than there is room for
    for _ in 0..1000 {
        powder.emit_splash(0.0, 500.0);
    }
    assert_eq!(powder.count(), 400);
}

#[test]
fn splash_droplets_are_not_trail_particles() {
    // A trail sparkle starts fading at once and drifts with the wind; a droplet does neither
    let mut powder = PowderSystem::new(10, 2);
    let mut surfaces = SurfaceManager::single(1500.0, 950.0, 2);
    let mut wind = WindField::new(1500.0, 950.0, 2);
    wind.update(0.0, 0.0, WindParams::new(80.0, 0.0, 0.0));
    powder.emit_trail(PowderSystem::SPARKLE_KIND, 700.0, 300.0, 0.0, 0.0);
    powder.emit_splash(700.0, 300.0);
    for step in 0..6 {
        powder.step(DT, step as f64 * DT, &wind, &mut surfaces);
    }
    let sparkle = powder.grains().iter().find(|g| g.kind == PowderSystem::SPARKLE_KIND).unwrap();
    let droplet = powder.grains().iter().find(|g| g.kind == PowderSystem::SPLASH_KIND).unwrap();
    assert!(sparkle.vx > 5.0, "the sparkle rides the wind");
    assert!(droplet.vx.abs() <= 70.0);
    assert!(sparkle.opacity() < sparkle.alpha);
    assert_eq!(droplet.opacity(), droplet.alpha);
}

#[test]
fn rain_landings_can_feed_splashes() {
    // The whole chain as the app will run it: rain lands, each landing throws up a splash
    let mut w = world_of(&RAIN, STILL_AIR, 12);
    let mut splashes = 0;
    for _ in 0..(5 * 60) {
        w.time += DT;
        w.weather.step(DT);
        w.wind.update(w.time, DT, w.weather.wind());
        let eff = w.weather.effective();
        w.flakes.step(DT, &w.env, &w.wind, &mut w.surfaces, &eff);
        for (x, y) in w.flakes.drain_landings() {
            w.powder.emit_splash(x, y);
            splashes += 1;
        }
        w.powder.step(DT, w.time, &w.wind, &mut w.surfaces);
        assert!(w.powder.grains().iter().all(|g| g.kind == PowderSystem::SPLASH_KIND && g.y > -40.0 && g.y < 20.0));
    }
    assert!(splashes > 200, "{splashes}");
    assert!(w.powder.count() > 0);
    assert_eq!(w.surfaces.total_area(), 0.0);
    w.flakes.set_fall(None);
    w.run(1.0);
    assert_eq!(w.powder.count(), 0, "the last droplets are gone a moment after the rain stops");
}
