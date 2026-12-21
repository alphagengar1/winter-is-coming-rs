//! Port of SettingsAndTuningTests.swift
mod common;
use common::*;
use std::collections::HashSet;
use winter_core::*;

fn win1() -> WindowInfo {
    WindowInfo::new(1, Rect::new(200.0, 200.0, 600.0, 300.0))
}

// Settings persistence

#[test]
fn settings_round_trip_through_a_file() {
    let dir = std::env::temp_dir().join(format!("wic-tests-{}", std::process::id()));
    let path = dir.join(AppSettings::FILE_NAME);
    let s = AppSettings {
        weather: SnowPreset::Storm,
        density: 1.7,
        companion: CursorPreset::Hat,
        trail: TrailStyle::Gold,
        bells: true,
        bell_volume: 0.2,
        lights: LightMode::Multi,
        frost: 0.6,
        frame_rate: 30,
        ..AppSettings::default()
    };
    s.save(&path).unwrap();
    assert_eq!(AppSettings::load(&path), s);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn json_keys_match_the_swift_app() {
    let v: serde_json::Value = serde_json::from_slice(&AppSettings::default().encoded()).unwrap();
    for key in ["weather", "flakeSize", "snowInFront", "cursorStir", "trailIntensity", "bellVolume", "windAmbience",
                "lightSpacing", "flyoverGap", "frameRate", "particleBudget", "pauseOnLowPower", "respectReduceMotion"] {
        assert!(v.get(key).is_some(), "missing {key}");
    }
    assert_eq!(v["weather"], "gentle");
    assert_eq!(v["companion"], "none");
}

#[test]
fn defaults_are_natural_winter_and_silent() {
    let s = AppSettings::default();
    assert_eq!(s.weather, SnowPreset::Gentle);
    assert_eq!(s.companion, CursorPreset::None);
    assert_eq!(s.trail, TrailStyle::None);
    assert!(!s.bells);
    assert!(!s.wind_ambience);
    assert_eq!(s.lights, LightMode::Off);
    assert_eq!(s.frost, 0.0);
    assert_eq!(s.flyover_gap, 0.0);
    assert!(!s.events);
    assert!(!s.characters);
}

#[test]
fn missing_keys_keep_defaults_and_unknown_keys_are_ignored() {
    let s = AppSettings::decode(Some(br#"{"weather":"storm","bells":true,"someFutureSetting":3}"#));
    assert_eq!(s.weather, SnowPreset::Storm);
    assert!(s.bells);
    assert_eq!(s.bell_volume, AppSettings::default().bell_volume);
    assert_eq!(s.frame_rate, 60);
}

#[test]
fn corrupt_or_wrong_typed_data_falls_back_to_defaults() {
    assert_eq!(AppSettings::decode(Some(b"not json")), AppSettings::default());
    assert_eq!(AppSettings::decode(None), AppSettings::default());
    assert_eq!(AppSettings::decode(Some(br#"{"weather":"hail"}"#)), AppSettings::default());
    assert_eq!(AppSettings::decode(Some(br#"[1,2]"#)), AppSettings::default());
}

#[test]
fn out_of_range_values_are_clamped() {
    let s = AppSettings::decode(Some(br#"{"density":50,"bellVolume":-3,"maxHeight":0,"frameRate":240,"flyoverGap":5}"#));
    assert_eq!(s.density, 2.0);
    assert_eq!(s.bell_volume, 0.0);
    assert_eq!(s.max_height, 0.25);
    assert_eq!(s.frame_rate, 60);
    assert_eq!(s.flyover_gap, 120.0);
    let n = AppSettings { wind: f64::NAN, ..AppSettings::default() };
    assert_eq!(n.clamped().wind, 0.0);
}

// Themes

#[test]
fn themes_keep_sound_and_performance_choices() {
    let s = AppSettings { bells: true, bell_volume: 0.9, muted: true, frame_rate: 30, pause_on_battery: true, ..AppSettings::default() };
    for theme in Theme::ALL {
        let t = theme.apply(&s);
        assert!(t.bells, "{}", theme.display_name());
        assert_eq!(t.bell_volume, 0.9);
        assert!(t.muted);
        assert_eq!(t.frame_rate, 30);
        assert!(t.pause_on_battery);
        assert_eq!(t, t.clamped(), "{} must stay within the tuned ranges", theme.display_name());
    }
}

#[test]
fn themes_keep_the_season_choices() {
    // Themes only restyle winter: the season, the calendar switch, each season's tuning and the birthday stay
    let mut s = AppSettings { season: Season::Autumn, season_follows_calendar: true, birthday_month: 3, birthday_day: 9, ..AppSettings::default() };
    s.season_tuning.rain.amount = 1.6;
    s.season_tuning.autumn.lights = true;
    for theme in Theme::ALL {
        let t = theme.apply(&s);
        assert_eq!(t.season, Season::Autumn, "{}", theme.display_name());
        assert!(t.season_follows_calendar);
        assert_eq!(t.season_tuning, s.season_tuning);
        assert_eq!((t.birthday_month, t.birthday_day), (3, 9));
    }
}

#[test]
fn themes_are_distinct_and_coherent() {
    let all: HashSet<Vec<u8>> = Theme::ALL.iter().map(|t| t.apply(&AppSettings::default()).encoded()).collect();
    assert_eq!(all.len(), Theme::ALL.len());
    let quiet = Theme::QuietWinter.apply(&AppSettings::default());
    assert_eq!(quiet.companion, CursorPreset::None);
    assert_eq!(quiet.lights, LightMode::Off);
    assert_eq!(quiet.flyover_gap, 0.0);
    let workshop = Theme::SantasWorkshop.apply(&AppSettings::default());
    assert_eq!(workshop.companion, CursorPreset::Sleigh);
    assert_ne!(workshop.lights, LightMode::Off);
    assert!(workshop.flyover_gap > 0.0);
}

// Weather tuning

#[test]
fn wind_tuning_scales_and_can_stop_the_wind() {
    let mut w = Weather::new(SnowPreset::Storm, 1);
    w.step(1.0);
    let normal = w.effective().wind_mean;
    w.tuning.wind = 0.0;
    assert_eq!(w.effective().wind_mean, 0.0);
    assert_eq!(w.effective().gust, 0.0);
    w.tuning.wind = 2.0;
    close(w.effective().wind_mean, normal * 2.0, 1e-9);
}

#[test]
fn accumulation_off_leaves_no_snow() {
    let mut world = World::new(1200.0, 800.0, SnowPreset::Storm);
    world.weather.tuning.accumulation = 0.0;
    world.run_windows(30.0, &[win1()]);
    assert_eq!(world.surfaces.total_area(), 0.0);
    assert!(world.flakes.count() > 0);
}

#[test]
fn faster_accumulation_builds_more_snow() {
    let area = |speed: f64| {
        let mut world = World::new(1200.0, 800.0, SnowPreset::Gentle);
        world.weather.tuning.accumulation = speed;
        world.run_windows(20.0, &[win1()]);
        world.surfaces.total_area()
    };
    assert!(area(2.5) > area(1.0) * 1.8);
}

#[test]
fn flake_size_tuning_scales_flakes() {
    let mean_size = |k: f64| {
        let mut world = World::new(1200.0, 800.0, SnowPreset::Gentle);
        world.weather.tuning.flake_size = k;
        world.run(8.0);
        let f = world.flakes.flakes();
        f.iter().map(|f| f.size).sum::<f64>() / f.len().max(1) as f64
    };
    close(mean_size(1.5) / mean_size(1.0), 1.5, 0.15);
}

// Particle budget

#[test]
fn particle_budget_scales_the_flake_count() {
    let mut full = World::new(1500.0, 950.0, SnowPreset::Storm);
    let mut half = World::new(1500.0, 950.0, SnowPreset::Storm);
    half.env.density_scale = 0.5;
    full.run(15.0);
    half.run(15.0);
    let ratio = half.flakes.count() as f64 / full.flakes.count() as f64;
    close(ratio, 0.5, 0.15);
    let target = half.flakes.target_count(&half.env, &half.weather.effective());
    assert!(half.flakes.count() as f64 <= target * 1.1 + 5.0);
}

#[test]
fn budget_never_exceeds_capacity_even_when_over_driven() {
    let mut world = World::with(1500.0, 950.0, SnowPreset::Storm, 42, 300);
    world.weather.tuning.density = 2.0;
    world.env.density_scale = 3.0;
    for _ in 0..20 {
        world.run(0.5);
        assert!(world.flakes.count() <= 300);
    }
}

// Maximum pile height

fn max_of(v: &[f64]) -> f64 {
    v.iter().copied().fold(0.0, f64::max)
}

#[test]
fn lowering_maximum_height_trims_every_pile() {
    let mut world = World::new(1200.0, 800.0, SnowPreset::Storm);
    world.run_windows(120.0, &[win1()]);
    let before = max_of(world.surfaces.surface(1).expect("no window pile").field.h());
    assert!(before > SurfaceManager::WINDOW_PILE_MAX * 0.3);
    world.surfaces.set_height_scale(0.25);
    assert!(max_of(world.surfaces.surface(1).unwrap().field.h()) <= SurfaceManager::WINDOW_PILE_MAX * 0.25 + 1e-9);
    for g in world.surfaces.grounds() {
        assert!(max_of(g.field.h()) <= SurfaceManager::GROUND_PILE_MAX * 0.25 + 1e-9);
    }
    world.run_windows(1.0, &[win1(), WindowInfo::new(2, Rect::new(850.0, 100.0, 200.0, 200.0))]);
    close(world.surfaces.surface(2).map_or(0.0, |s| s.field.max_h()), SurfaceManager::WINDOW_PILE_MAX * 0.25, 1e-9);
}

// Characters and sound

#[test]
fn wanderer_stays_in_bounds_and_does_everything() {
    let mut w = Wanderer::new(500.0, 9);
    let mut modes = HashSet::new();
    for _ in 0..60 * 600 {
        w.step(1.0 / 60.0, 100.0, 900.0);
        assert!(w.x >= 100.0 && w.x <= 900.0);
        modes.insert(w.mode);
    }
    assert_eq!(modes, HashSet::from([WandererMode::Walk, WandererMode::Pause, WandererMode::Slide]));
}

#[test]
fn wind_loop_is_quiet_bounded_and_seamless() {
    let lp = synth::wind_loop(4.0);
    assert_eq!(lp.len(), (4.0 * synth::SAMPLE_RATE) as usize);
    assert!(lp.iter().fold(0f32, |m, s| m.max(s.abs())) <= 0.5 + 1e-4);
    assert!(lp.iter().all(|s| s.is_finite()));
    let biggest = lp.windows(2).fold(0f32, |m, w| m.max((w[1] - w[0]).abs()));
    assert!((lp[0] - lp[lp.len() - 1]).abs() <= biggest * 1.5);
}

#[test] fn pet_settings_default_and_clamp() {
    let s = AppSettings::default();
    assert_eq!((s.claude_pet.as_str(), s.claude_pet_size, s.claude_tray_folded), ("clawd", 96.0, false));
    let mut t = s.clone(); t.claude_pet_size = 500.0;
    assert_eq!(t.clamped().claude_pet_size, 160.0);
    t.claude_pet_size = 1.0;
    assert_eq!(t.clamped().claude_pet_size, 64.0);
}

#[test]
fn the_limits_card_is_closed_by_default_and_its_state_is_stored() {
    let s = AppSettings::default();
    assert!(!s.claude_limits_open);
    let open = AppSettings { claude_limits_open: true, ..s.clone() };
    let bytes = open.encoded();
    let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(v.get("claudeLimitsOpen"), Some(&serde_json::Value::Bool(true)));
    assert_eq!(AppSettings::decode(Some(&bytes)), open);
    // Settings saved before the gauge existed: closed
    assert!(!AppSettings::decode(Some(br#"{"claudeTrayFolded": true}"#)).claude_limits_open);
}
