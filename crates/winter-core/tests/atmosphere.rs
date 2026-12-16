//! Port of AtmosphereTests.swift
mod common;
use common::*;
use winter_core::*;

#[test]
fn director_keeps_happenings_rare_and_apart() {
    let mut d = EventDirector::new(5);
    d.set_flyover_gap(1200.0);
    let mut times = vec![];
    let (mut flyovers, mut events) = (0, 0);
    let mut t = 0.0;
    while t < 8.0 * 3600.0 {
        t += 0.25;
        if let Some(h) = d.step(t) {
            times.push(t);
            if h == Happening::Flyover {
                flyovers += 1;
                d.hold(12.0, t);
            } else {
                events += 1;
            }
        }
    }
    for w in times.windows(2) {
        assert!(w[1] - w[0] >= EventDirector::MINIMUM_GAP);
    }
    assert!((14..=36).contains(&flyovers), "about one flyover every 20 minutes, got {flyovers}");
    assert!((90..=200).contains(&events), "a small event every few minutes, got {events}");
}

#[test]
fn director_does_nothing_when_switched_off() {
    let mut d = EventDirector::new(5);
    d.events_enabled = false;
    let mut t = 0.0;
    while t < 3600.0 {
        t += 0.5;
        assert!(d.step(t).is_none());
    }
}

#[test]
fn lights_twinkle_gently_and_independently() {
    let (mut a, mut b) = (vec![], vec![]);
    let mut last = lights::brightness(3, 0.0);
    for k in 0..1200 {
        let t = k as f64 / 60.0;
        let v = lights::brightness(3, t);
        assert!((0.55..=1.0).contains(&v));
        assert!((v - last).abs() < 0.02, "no flashing: brightness changes slowly");
        last = v;
        a.push(v);
        b.push(lights::brightness(4, t));
    }
    let (lo, hi) = a.iter().fold((f64::MAX, f64::MIN), |(l, h), &v| (l.min(v), h.max(v)));
    assert!(hi - lo > 0.15, "it does twinkle");
    let diff: f64 = a.iter().zip(&b).map(|(x, y)| (x - y).abs()).sum();
    assert!(diff / a.len() as f64 > 0.05, "neighbouring bulbs do not twinkle in unison");
    assert_eq!(lights::sag(0.0), 0.0);
    close(lights::sag(55.0), 6.0, 1e-9);
    assert_eq!(lights::count(520.0, 26.0), 20);
}

#[test]
fn frost_forms_with_the_weather_and_cracks_off_when_shaken() {
    let mut m = SurfaceManager::single(1500.0, 950.0, 3);
    let mut powder = PowderSystem::new(2400, 3);
    let wins = [WindowInfo::new(1, Rect::new(300.0, 300.0, 600.0, 300.0))];
    m.update(&wins, 1.0 / 60.0, 0.0, &mut powder, keep);
    for _ in 0..60 {
        m.settle(1.0, 0.0, 0.003);
    }
    let light = m.surface(1).unwrap().frost();
    assert!(light > 0.1);
    assert!(light < 0.3, "frost forms gradually");
    for _ in 0..600 {
        m.settle(1.0, 0.0, 0.004);
    }
    close(m.surface(1).unwrap().frost(), 1.0, 1e-9);
    for _ in 0..600 {
        m.settle(1.0, 0.03, 0.004);
    }
    close(m.surface(1).unwrap().frost(), 0.4, 0.01);
    let mut rng = SeededRng::new(1);
    for _ in 0..3000 {
        let x = rng.range(300.0, 900.0);
        m.surface_mut(1).unwrap().field.deposit(x, 4.0);
    }
    let mut t = 0.0;
    for _ in 0..30 {
        t += 1.0 / 60.0;
        let x = 300.0 + 60.0 * (t * 2.0 * std::f64::consts::PI * 4.0).sin();
        m.update(&[WindowInfo::new(1, Rect::new(x, 300.0, 600.0, 300.0))], 1.0 / 60.0, t, &mut powder, keep);
    }
    assert!(m.surface(1).unwrap().frost() < 0.25);
    for _ in 0..60 {
        m.settle(1.0, 0.0, 0.0);
    }
    assert_eq!(m.surface(1).unwrap().frost(), 0.0);
}

#[test]
fn weather_events_pass_and_leave_no_trace() {
    let mut w = Weather::new(SnowPreset::Gentle, 2);
    let mut calm = Weather::new(SnowPreset::Gentle, 2);
    w.trigger_gust();
    w.shift_intensity(0.45);
    assert!(w.effective().gust > calm.effective().gust * 2.0);
    assert!(w.effective().density > calm.effective().density * 1.2);
    for _ in 0..60 * 10 {
        w.step(1.0 / 60.0);
        calm.step(1.0 / 60.0);
    }
    close(w.effective().gust, calm.effective().gust, calm.effective().gust * 0.1);
    for _ in 0..60 * 300 {
        w.step(1.0 / 60.0);
        calm.step(1.0 / 60.0);
    }
    close(w.effective().density, calm.effective().density, calm.effective().density * 0.01);
}

#[test]
fn wind_blown_powder_takes_a_little_and_conserves_it() {
    let mut m = SurfaceManager::single(1500.0, 950.0, 3);
    let mut powder = PowderSystem::new(2400, 3);
    assert!(!m.blow_powder(30.0, 0, &mut powder, 0.0), "nothing to lift from bare ground");
    let mut rng = SeededRng::new(1);
    for _ in 0..3000 {
        let x = rng.range(0.0, 1500.0);
        m.ground_mut(0).field.deposit(x, 4.0);
    }
    let before = m.ground().field.area();
    assert!(m.blow_powder(30.0, 0, &mut powder, 0.0));
    close(m.ground().field.area(), before * 0.95, before * 0.001);
    close(m.ground().field.area() + powder.emitted_mass(), before, 1e-6);
}
