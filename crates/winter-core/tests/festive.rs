//! Port of FestiveTests.swift
mod common;
use common::*;
use std::collections::HashSet;
use winter_core::*;

const DT: f64 = 1.0 / 60.0;

// Companion

#[test]
fn companion_follows_with_a_delay_and_no_overshoot() {
    let mut c = CursorCompanion::new();
    for _ in 0..60 {
        c.update(DT, 100.0, 100.0, 0.0, 0.0, 7.0);
    }
    close(c.x, 100.0, 0.5);
    let (mut max_x, mut x_after_tenth) = (0.0f64, 0.0);
    for i in 0..180 {
        c.update(DT, 400.0, 100.0, 0.0, 0.0, 7.0);
        if i == 5 {
            x_after_tenth = c.x;
        }
        max_x = max_x.max(c.x);
    }
    assert!(x_after_tenth < 200.0, "it should lag behind, not teleport");
    assert!(max_x <= 401.0, "critically damped: no overshoot");
    close(c.x, 400.0, 1.0);
}

#[test]
fn companion_faces_its_direction_of_travel_and_tilts_when_climbing() {
    let mut c = CursorCompanion::new();
    let (mut x, mut y) = (0.0, 0.0);
    for _ in 0..90 {
        x += 500.0 * DT;
        c.update(DT, x, y, 40.0, 10.0, 7.0);
    }
    assert!(c.facing > 0.9);
    assert!(c.stride > 0.8, "fast movement means a full gallop");
    assert!(c.x < x, "it rides behind the cursor");
    let level_tilt = c.tilt;
    for _ in 0..60 {
        x += 300.0 * DT;
        y += 400.0 * DT;
        c.update(DT, x, y, 40.0, 10.0, 7.0);
    }
    assert!(c.tilt > level_tilt + 0.1);
    assert!(c.tilt.abs() <= 0.36, "tilt stays subtle");
    for _ in 0..90 {
        x -= 500.0 * DT;
        c.update(DT, x, y, 40.0, 10.0, 7.0);
    }
    assert!(c.facing < -0.9);
    assert!(c.x > x, "after turning round it is behind the cursor on the other side");
}

#[test]
fn small_jitters_do_not_flip_the_companion() {
    let mut c = CursorCompanion::new();
    let mut x = 0.0;
    for _ in 0..60 {
        x += 400.0 * DT;
        c.update(DT, x, 0.0, 40.0, 0.0, 7.0);
    }
    for i in 0..120 {
        c.update(DT, x + if i % 2 == 0 { 1.5 } else { -1.5 }, 0.0, 40.0, 0.0, 7.0);
    }
    assert!(c.facing > 0.9);
}

#[test]
fn companion_idles_when_the_cursor_stops() {
    let mut c = CursorCompanion::new();
    let mut x = 0.0;
    for _ in 0..60 {
        x += 500.0 * DT;
        c.update(DT, x, 0.0, 40.0, 0.0, 7.0);
    }
    let mut hovers = vec![];
    let phase = c.gallop;
    for _ in 0..240 {
        c.update(DT, x, 0.0, 40.0, 0.0, 7.0);
        hovers.push(c.hover);
    }
    assert!(c.idle_time > 2.0);
    assert!(c.stride < 0.2);
    assert!(c.stride > 0.05, "the team still shifts its feet");
    assert!(c.gallop > phase);
    let (lo, hi) = hovers.iter().fold((f64::MAX, f64::MIN), |(l, h), &v| (l.min(v), h.max(v)));
    assert!(hi - lo > 2.0, "a gentle hover");
    assert!(hi < 3.0);
}

#[test]
fn companion_appears_at_the_cursor_after_a_jump() {
    let mut c = CursorCompanion::new();
    c.update(DT, 100.0, 100.0, 0.0, 0.0, 7.0);
    c.update(DT, 6000.0, 100.0, 0.0, 0.0, 7.0);
    close(c.x, 6000.0, 1.0);
}

// Bells

#[test]
fn silent_while_the_cursor_rests() {
    let mut s = BellSequencer::new(8, 1);
    for _ in 0..600 {
        assert!(s.step(DT, 0.0, 0.0).is_none());
    }
    assert_eq!(s.shimmer_gain(), 0.0);
    for _ in 0..600 {
        assert!(s.step(DT, 40.0, 0.0).is_none(), "a slow drift rings nothing");
    }
    assert_eq!(s.shimmer_gain(), 0.0);
}

#[test]
fn gentle_movement_gives_shimmer_only_and_it_fades_in_and_out() {
    let mut s = BellSequencer::new(8, 1);
    let mut last = 0.0;
    for _ in 0..120 {
        assert!(s.step(DT, 220.0, 0.0).is_none());
        assert!(s.shimmer_gain() - last < 0.02, "no step change in level");
        last = s.shimmer_gain();
    }
    assert!(s.shimmer_gain() > 0.02);
    assert!(s.shimmer_gain() < 0.2, "gentle movement stays very quiet");
    for _ in 0..30 {
        s.step(DT, 0.0, 0.0);
    }
    assert!(s.shimmer_gain() > 0.0, "release is gradual");
    for _ in 0..300 {
        s.step(DT, 0.0, 0.0);
    }
    assert_eq!(s.shimmer_gain(), 0.0);
}

#[test]
fn bells_are_rate_limited_varied_and_not_one_per_event() {
    let mut s = BellSequencer::new(8, 3);
    let (mut events, mut times) = (vec![], vec![]);
    for i in 0..3600 {
        if let Some(e) = s.step(DT, 2400.0, (i as f64 / 200.0).sin()) {
            events.push(e);
            times.push(i as f64 * DT);
        }
    }
    assert!(events.len() > 20);
    assert!(events.len() < 60, "the budget allows well under one bell a second");
    for i in 1..events.len() {
        assert_ne!(events[i].variant, events[i - 1].variant, "never the same bell twice running");
        assert!(times[i] - times[i - 1] >= 0.15);
    }
    let gaps: Vec<f64> = times.windows(2).map(|w| w[1] - w[0]).collect();
    let (lo, hi) = gaps.iter().fold((f64::MAX, f64::MIN), |(l, h), &v| (l.min(v), h.max(v)));
    assert!(hi - lo > 0.1, "irregular spacing");
    for e in &events {
        assert!(e.gain > 0.0 && e.gain <= 0.86);
        assert!((-1.0..=1.0).contains(&e.pan));
    }
    assert!(events.iter().map(|e| e.variant).collect::<HashSet<_>>().len() > 4);
    s.reset();
    assert_eq!(s.shimmer_gain(), 0.0, "switching off silences at once");
}

#[test]
fn synthesized_sounds_are_clean_and_distinct() {
    let lp = synth::shimmer_loop(4.0);
    assert_eq!(lp.len(), (4.0 * synth::SAMPLE_RATE) as usize);
    assert!(lp.iter().fold(0f32, |m, s| m.max(s.abs())) <= 0.3001);
    assert!((lp[0] - lp[lp.len() - 1]).abs() < 0.05, "the loop point has no click");
    let mut previous: Vec<f32> = vec![];
    for v in 0..8 {
        let b = synth::bell(v);
        assert!(b.iter().all(|s| s.is_finite()));
        assert!((b.iter().fold(0f32, |m, s| m.max(s.abs())) - 0.5).abs() <= 0.001);
        assert!(b[b.len() - 1].abs() <= 1e-4, "the tail ends in silence");
        assert!(b[0].abs() < 0.02, "no click at the start");
        let early: f32 = b[..(0.25 * synth::SAMPLE_RATE) as usize].iter().map(|s| s * s).sum();
        let total: f32 = b.iter().map(|s| s * s).sum();
        assert!(early / total > 0.9);
        assert_ne!(b, previous);
        previous = b;
    }
}

// Trail

#[test]
fn trail_particles_fade_quickly_and_never_become_snow() {
    let mut powder = PowderSystem::new(400, 2);
    let mut surfaces = SurfaceManager::single(1500.0, 950.0, 2);
    let mut wind = WindField::new(1500.0, 950.0, 2);
    wind.update(0.0, 0.0, WindParams::new(40.0, 0.0, 0.0));
    let kinds = [PowderSystem::SPARKLE_KIND, PowderSystem::TRAIL_FLAKE_KIND, PowderSystem::GLOW_KIND];
    for k in 0..300 {
        powder.emit_trail(kinds[k % 3], 700.0, 3.0, 0.0, 0.0);
    }
    assert_eq!(powder.count(), 300);
    for step in 0..30 {
        powder.step(DT, step as f64 * DT, &wind, &mut surfaces);
        if powder.count() > 0 {
            let o = powder.opacity(0);
            assert!((0.0..=1.0).contains(&o));
        }
    }
    let mean_vx = powder.grains().iter().map(|g| g.vx).sum::<f64>() / powder.count() as f64;
    assert!(mean_vx > 20.0, "the trail drifts with the wind");
    for step in 30..90 {
        powder.step(DT, step as f64 * DT, &wind, &mut surfaces);
    }
    assert_eq!(powder.count(), 0, "gone within a second and a half");
    assert_eq!(surfaces.ground().field.area(), 0.0, "trail particles carry no snow");
    assert_eq!(powder.emitted_mass(), 0.0);
    for _ in 0..1000 {
        powder.emit_trail(PowderSystem::SPARKLE_KIND, 0.0, 500.0, 0.0, 0.0);
    }
    assert_eq!(powder.count(), 400);
}
