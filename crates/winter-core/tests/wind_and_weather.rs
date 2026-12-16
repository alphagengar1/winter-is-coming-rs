//! Port of WindAndWeatherTests.swift
use winter_core::*;

#[test]
fn noise_is_bounded_and_deterministic() {
    for i in 0..2000 {
        let (x, y, z) = (i as f64 * 0.173, i as f64 * 0.071, i as f64 * 0.013);
        let a = noise::value3(x, y, z, 7);
        assert_eq!(a, noise::value3(x, y, z, 7));
        assert!((-1.0..=1.0).contains(&a));
    }
}

#[test]
fn wind_stays_within_its_envelope() {
    let mut wind = WindField::new(1600.0, 1000.0, 3);
    let p = WindParams::new(70.0, 38.0, 75.0);
    let mut t = 0.0;
    for _ in 0..600 {
        t += 1.0 / 60.0;
        wind.update(t, 1.0 / 60.0, p);
        for k in 0..40 {
            let (u, v) = wind.sample(k as f64 * 41.0, k as f64 * 23.0);
            assert!(u.is_finite() && v.is_finite());
            assert!(u.abs() <= 70.0 + 38.0 * 1.45 + 75.0 + 1e-9);
            assert!(v.abs() <= 38.0 * 0.3 + 1e-9);
        }
    }
}

#[test]
fn wind_varies_smoothly_in_space_and_time() {
    let mut wind = WindField::new(1600.0, 1000.0, 11);
    let p = WindParams::new(14.0, 16.0, 14.0);
    let mut t = 0.0;
    let mut previous: Vec<f64> = vec![];
    for step in 0..300 {
        t += 1.0 / 60.0;
        wind.update(t, 1.0 / 60.0, p);
        let mut now = vec![];
        for k in 0..60 {
            let (x, y) = (k as f64 * 26.0, 500.0);
            let a = wind.sample(x, y).0;
            let b = wind.sample(x + 4.0, y).0;
            assert!((a - b).abs() < 1.5, "neighbouring points 4 px apart should feel nearly the same wind");
            now.push(a);
        }
        if step > 0 {
            for (n, p) in now.iter().zip(&previous) {
                assert!((n - p).abs() < 1.0, "wind must not jump between frames");
            }
        }
        previous = now;
    }
}

#[test]
fn wind_differs_across_the_screen() {
    let mut wind = WindField::new(1600.0, 1000.0, 5);
    wind.update(12.0, 1.0 / 60.0, WindParams::new(14.0, 16.0, 14.0));
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for k in 0..200 {
        let u = wind.sample((k % 20) as f64 * 80.0, (k / 20) as f64 * 100.0).0;
        lo = lo.min(u);
        hi = hi.max(u);
    }
    assert!(hi - lo > 6.0, "the field should not be one global value");
}

#[test]
fn calmer_weather_means_calmer_wind() {
    let spread = |preset| {
        let mut weather = Weather::new(preset, 9);
        let mut wind = WindField::new(1600.0, 1000.0, 9);
        let (mut sum, mut n, mut t) = (0.0, 0.0, 0.0);
        for _ in 0..1200 {
            t += 1.0 / 30.0;
            weather.step(1.0 / 30.0);
            wind.update(t, 1.0 / 30.0, weather.wind());
            for k in 0..20 {
                sum += wind.sample(k as f64 * 80.0, 400.0).0.abs();
                n += 1.0;
            }
        }
        sum / n
    };
    let (l, g, s) = (spread(SnowPreset::Light), spread(SnowPreset::Gentle), spread(SnowPreset::Storm));
    assert!(l < g);
    assert!(g < s);
}

#[test]
fn preset_transition_is_gradual() {
    let mut weather = Weather::new(SnowPreset::Light, 1);
    weather.set_preset(SnowPreset::Storm, false);
    let mut last = weather.current().density;
    let start = last;
    for _ in 0..60 * 20 {
        weather.step(1.0 / 60.0);
        let d = weather.current().density;
        assert!(d >= last);
        assert!(d - last < 5.0, "density must not jump");
        last = d;
    }
    let goal = WeatherParams::preset(SnowPreset::Storm).density;
    assert!(last > start + 0.95 * (goal - start), "should have arrived after 20 s");
    assert!(last <= goal);
}

#[test]
fn presets_are_ordered_and_mixes_sum_to_one() {
    let (l, g, s) = (
        WeatherParams::preset(SnowPreset::Light),
        WeatherParams::preset(SnowPreset::Gentle),
        WeatherParams::preset(SnowPreset::Storm),
    );
    assert!(l.density < g.density && g.density < s.density);
    assert!(l.fall_speed < g.fall_speed && g.fall_speed < s.fall_speed);
    assert!(l.accumulation < g.accumulation && g.accumulation < s.accumulation);
    for p in [l, g, s] {
        assert!((p.speck + p.tuft + p.large + p.crystal - 1.0).abs() <= 1e-9);
        assert!(p.large + p.crystal < 0.1, "large flakes stay uncommon");
    }
}

#[test]
fn calm_mode_removes_gusts() {
    let mut weather = Weather::new(SnowPreset::Storm, 4);
    weather.calm = true;
    for _ in 0..60 * 30 {
        weather.step(1.0 / 60.0);
    }
    assert!(weather.effective().gust < 0.1);
    assert!(weather.effective().wind_mean < WeatherParams::preset(SnowPreset::Storm).wind_mean * 0.35);
}
