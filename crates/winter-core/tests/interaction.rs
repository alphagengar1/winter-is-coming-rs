//! Port of InteractionTests.swift: windows, the Dock, several displays and the cursor.
mod common;
use common::*;
use std::f64::consts::PI;
use winter_core::*;

const W: f64 = 1500.0;
const H: f64 = 950.0;
const DT: f64 = 1.0 / 60.0;

fn win1(x: f64) -> [WindowInfo; 1] {
    [WindowInfo::new(1, Rect::new(x, 300.0, 600.0, 300.0))]
}

/// A manager with one window carrying a full-ish pile, built by depositing directly
fn loaded(width: f64, corner: f64) -> (SurfaceManager, PowderSystem) {
    let mut m = SurfaceManager::single(W, H, 21);
    m.corner_radius = corner;
    let mut powder = PowderSystem::new(2400, 21);
    m.update(&[WindowInfo::new(1, Rect::new(300.0, 300.0, width, 300.0))], DT, 0.0, &mut powder, keep);
    let mut rng = SeededRng::new(4);
    for _ in 0..6000 {
        let x = rng.range(300.0, 300.0 + width);
        m.surface_mut(1).unwrap().field.deposit(x, 4.0);
    }
    (m, powder)
}

/// Move window 1 along `path(t)` for `seconds`, returning the fraction of snow left
fn drive(m: &mut SurfaceManager, powder: &mut PowderSystem, seconds: f64, path: impl Fn(f64) -> f64) -> f64 {
    let start = m.surface(1).unwrap().field.area();
    let mut t = 0.0;
    while t < seconds {
        t += DT;
        m.update(&win1(300.0 + path(t)), DT, t, powder, keep);
    }
    m.surface(1).unwrap().field.area() / start
}

/// Smooth start and stop, like a hand on a trackpad
fn eased(distance: f64, seconds: f64) -> impl Fn(f64) -> f64 {
    move |t| {
        let u = (t / seconds).min(1.0);
        distance * (u * u * (3.0 - 2.0 * u))
    }
}

// Window movement

#[test]
fn slow_movement_keeps_everything() {
    let (mut m, mut powder) = loaded(600.0, 0.0);
    let left = drive(&mut m, &mut powder, 2.5, eased(400.0, 2.0));
    assert!(left > 0.99);
    assert_eq!(powder.count(), 0);
}

#[test]
fn moderate_movement_trickles_a_little_powder() {
    let (mut m, mut powder) = loaded(600.0, 0.0);
    let left = drive(&mut m, &mut powder, 1.6, eased(1000.0, 1.2));
    assert!(left < 0.995, "some powder should come off");
    assert!(left > 0.75, "but most of the pile stays");
    assert!(powder.count() > 0);
}

#[test]
fn sudden_acceleration_breaks_some_away() {
    let (mut m, mut powder) = loaded(600.0, 0.0);
    let left = drive(&mut m, &mut powder, 0.5, |t| 900.0 * t);
    assert!(left < 0.9);
    assert!(left > 0.35, "one jolt does not clear the pile");
}

#[test]
fn repeated_shaking_scatters_more_each_time() {
    let mut k = WindowKinematics::new();
    let jolt = |k: &mut WindowKinematics| {
        let mut total = k.update(12.0, 0.0, DT).fraction;
        for _ in 0..12 {
            total += k.update(0.0, 0.0, DT).fraction;
        }
        total
    };
    let first = jolt(&mut k);
    let second = jolt(&mut k);
    let third = jolt(&mut k);
    assert!(first > 0.0);
    assert!(second > first * 1.05);
    assert!(third >= second);
    for _ in 0..240 {
        k.update(0.0, 0.0, DT);
    }
    assert!(k.looseness() < 0.01);
    close(jolt(&mut k), first, first * 0.05);

    let (mut m, mut powder) = loaded(600.0, 0.0);
    let left = drive(&mut m, &mut powder, 1.0, |t| 60.0 * (t * 2.0 * PI * 4.0).sin());
    assert!(left < 0.1, "a second of shaking clears nearly everything");
}

#[test]
fn jerk_makes_snow_slide_opposite_to_the_motion() {
    let mut k = WindowKinematics::new();
    let right = k.update(10.0, 0.0, DT);
    assert!(right.slide < 0.0, "window jerks right, snow lags to the left");
    assert!(right.slide_fraction > 0.0);
    k.reset();
    assert!(k.update(-10.0, 0.0, DT).slide > 0.0);
    k.reset();
    assert_eq!(k.update(2.0, 0.0, DT).slide, 0.0, "a gentle start slides nothing");
}

fn centroid(f: &SnowField) -> f64 {
    let (mut m, mut mx) = (0.0, 0.0);
    for i in 0..f.count() {
        m += f.h()[i];
        mx += f.h()[i] * f.col_x(i);
    }
    mx / m
}

#[test]
fn slide_conserves_snow() {
    let mut f = SnowField::new(0.0, 100.0, 600.0, 16.0, 3, 0.0);
    let mut rng = SeededRng::new(1);
    for _ in 0..3000 {
        f.deposit(rng.range(0.0, 600.0), 4.0);
    }
    let before = f.area();
    let centre_before = centroid(&f);
    let mut cut = 0.0;
    f.slide(5, 0.5, |_, _, a| cut += a);
    close(f.area() + cut, before, 1e-6);
    assert!(centroid(&f) > centre_before, "snow moved toward +x");
    for i in 0..f.count() {
        assert!(f.h()[i] <= f.caps()[i] + 1e-9);
    }
}

#[test]
fn every_snowflake_is_accounted_for_while_moving() {
    let (mut m, mut powder) = loaded(600.0, 0.0);
    let start = m.surface(1).unwrap().field.area();
    drive(&mut m, &mut powder, 1.2, |t| 80.0 * (t * 2.0 * PI * 3.0).sin() + 300.0 * t);
    close(m.surface(1).unwrap().field.area() + powder.emitted_mass(), start, 1e-6);
}

// Leaving the screen

#[test]
fn vanished_window_waits_then_drops_or_keeps() {
    let (mut m, mut powder) = loaded(600.0, 0.0);
    let area = m.surface(1).unwrap().field.area();

    m.update(&[], DT, 1.0, &mut powder, wait);
    assert_eq!(m.limbo_count(), 1);
    assert_eq!(m.window_count(), 0);
    assert_eq!(powder.count(), 0);
    if let Contact::Landed(_) = m.contact(600.0, 700.0, 590.0, 1.0, true, true, i64::MIN, 1.0, Some(0)) {
        panic!("a window in limbo should not catch snow");
    }

    m.update(&win1(300.0), DT, 1.1, &mut powder, wait);
    assert_eq!(m.limbo_count(), 0);
    close(m.surface(1).unwrap().field.area(), area, 1e-9);

    let mut asked = vec![];
    m.update(&[], DT, 2.0, &mut powder, |_, e| {
        asked.push(e);
        VanishDecision::Wait
    });
    m.update(&[], DT, 2.5, &mut powder, |_, e| {
        asked.push(e);
        if e > 0.4 { VanishDecision::Drop } else { VanishDecision::Wait }
    });
    close(asked[0], 0.0, 1e-9);
    close(asked[1], 0.5, 1e-9);
    assert!(m.surface(1).is_none());
    close(powder.emitted_mass(), area, 1e-6);
}

#[test]
fn unchanged_window_list_costs_nothing() {
    let (mut m, mut powder) = loaded(600.0, 0.0);
    let layout = m.layout_version();
    let before = m.skipped_updates();
    for i in 0..100 {
        m.update(&win1(300.0), DT, i as f64 * DT, &mut powder, keep);
    }
    assert_eq!(m.skipped_updates() - before, 100);
    assert_eq!(m.layout_version(), layout);
    for i in 0..120 {
        m.update(&win1(340.0), DT, 2.0 + i as f64 * DT, &mut powder, keep);
    }
    assert!(m.skipped_updates() - before > 150);
}

// Edges and corners

#[test]
fn snow_follows_rounded_corners() {
    let square = SnowField::new(0.0, 100.0, 600.0, 16.0, 3, 0.0);
    let round = SnowField::new(0.0, 100.0, 600.0, 16.0, 3, 16.0);
    let min = |v: &[f64]| v.iter().copied().fold(f64::MAX, f64::min);
    assert_eq!(min(square.base()), 0.0);
    let n = round.count();
    assert!(round.base()[1] < -1.0);
    assert!(round.base()[n - 2] < -1.0);
    assert_eq!(round.base()[n / 2], 0.0);
    assert!(min(round.base()) >= -16.0 * 0.45 - 1e-9);
    assert_eq!(round.caps()[0], 0.0);
    assert!(round.caps()[4] > 0.0);
    for i in 0..n {
        assert!(round.surface(i) <= 100.0 + round.base()[i] + round.caps()[i] + 1e-9);
    }
    close(round.caps()[100], square.caps()[100], 1e-9);
}

#[test]
fn window_partly_off_screen_only_collects_where_visible() {
    let mut m = SurfaceManager::single(W, H, 2);
    let mut powder = PowderSystem::new(100, 2);
    m.update(&[WindowInfo::new(1, Rect::new(-200.0, 300.0, 600.0, 300.0))], DT, 0.0, &mut powder, keep);
    let f = &m.surface(1).unwrap().field;
    assert!(!f.visible()[f.col(-100.0).unwrap()]);
    assert!(f.visible()[f.col(100.0).unwrap()]);
    m.update(&[WindowInfo::new(1, Rect::new(100.0, 800.0, 600.0, 300.0))], DT, 1.0, &mut powder, keep);
    assert!(!m.surface(1).unwrap().field.visible().contains(&true));
}

// Dock

#[test]
fn dock_on_any_edge_hidden_and_resized() {
    let mut m = SurfaceManager::single(W, H, 2);
    let mut powder = PowderSystem::new(2400, 2);

    m.set_dock(Some(Rect::new(400.0, 0.0, 700.0, 70.0)), &mut powder, 0.0);
    for k in 0..400 {
        m.contact(400.0 + k as f64 * 1.7, 200.0, 60.0, 3.0, false, false, i64::MIN, 1.0, Some(0));
    }
    let area = m.dock().unwrap().field.area();
    assert!(area > 100.0);

    m.set_dock(None, &mut powder, 1.0);
    assert!(!m.dock().unwrap().on_screen());
    if let Contact::Landed(_) = m.contact(700.0, 200.0, 60.0, 3.0, false, false, i64::MIN, 1.0, Some(0)) {
        panic!("a hidden Dock should not catch snow");
    }
    m.set_dock(Some(Rect::new(400.0, 0.0, 700.0, 70.0)), &mut powder, 2.0);
    close(m.dock().unwrap().field.area(), area, 1e-9);

    m.set_dock(Some(Rect::new(365.0, 0.0, 770.0, 70.0)), &mut powder, 3.0);
    assert!(m.dock().unwrap().field.area() > area * 0.9);
    close(m.dock().unwrap().field.area() + powder.emitted_mass(), area, 1e-6);

    m.set_dock(Some(Rect::new(0.0, 200.0, 72.0, 500.0)), &mut powder, 4.0);
    assert_eq!(m.dock().unwrap().field.top_y(), 700.0);
    assert_eq!(m.dock().unwrap().field.width(), 72.0);
    match m.contact(30.0, 760.0, 695.0, 3.0, false, false, i64::MIN, 1.0, Some(0)) {
        Contact::Landed(stuck) => assert!(stuck >= 0.0),
        _ => panic!("snow should land on top of a side Dock"),
    }
    m.set_dock(Some(Rect::new(W - 72.0, 200.0, 72.0, 500.0)), &mut powder, 5.0);
    assert_eq!(m.dock().unwrap().field.min_x(), W - 72.0);
}

// Displays

fn two_displays() -> [DisplayInfo; 2] {
    [
        DisplayInfo::new(1, Rect::new(0.0, 0.0, 1500.0, 950.0)),
        DisplayInfo::new(2, Rect::new(-1280.0, 300.0, 1280.0, 720.0)),
    ]
}

#[test]
fn each_display_has_its_own_ground() {
    let mut m = SurfaceManager::new(&two_displays(), 6);
    assert_eq!(m.grounds().len(), 2);
    assert_eq!(m.grounds()[1].field.min_x(), -1280.0);
    assert_eq!(m.grounds()[1].field.top_y(), 300.0);
    assert_eq!(m.bounds(), Rect::new(-1280.0, 0.0, 2780.0, 1020.0));

    assert!(matches!(m.contact(-600.0, 302.0, 299.0, 3.0, true, true, i64::MIN, 1.0, Some(1)), Contact::Landed(_)));
    assert!(m.grounds()[1].field.area() > 0.0);
    assert_eq!(m.grounds()[0].field.area(), 0.0);
    assert!(matches!(m.contact(700.0, 2.0, -1.0, 3.0, true, false, i64::MIN, 1.0, None), Contact::Landed(_)));
    assert!(m.grounds()[0].field.area() > 0.0);
}

#[test]
fn window_straddling_two_displays_is_visible_on_both() {
    let mut m = SurfaceManager::new(&two_displays(), 6);
    let mut powder = PowderSystem::new(100, 6);
    m.update(&[WindowInfo::new(1, Rect::new(-300.0, 500.0, 600.0, 300.0))], DT, 0.0, &mut powder, keep);
    let f = &m.surface(1).unwrap().field;
    assert!(f.visible()[f.col(-200.0).unwrap()]);
    assert!(f.visible()[f.col(200.0).unwrap()]);
    m.update(&[WindowInfo::new(1, Rect::new(-300.0, 50.0, 600.0, 200.0))], DT, 1.0, &mut powder, keep);
    let f = &m.surface(1).unwrap().field;
    assert!(!f.visible()[f.col(-200.0).unwrap()]);
    assert!(f.visible()[f.col(200.0).unwrap()]);
}

#[test]
fn snow_falls_on_every_display_in_its_own_bounds() {
    let displays = two_displays();
    let mut m = SurfaceManager::new(&displays, 6);
    let mut wind = WindField::new(10.0, 10.0, 6);
    let b = m.bounds();
    wind.resize_region(b.min_x, b.min_y, b.width, b.height);
    let mut weather = Weather::new(SnowPreset::Gentle, 6);
    let mut systems = [FlakeSystem::new(1200, 1), FlakeSystem::new(1200, 2)];
    let envs: Vec<FlakeEnvironment> = displays
        .iter()
        .enumerate()
        .map(|(k, d)| {
            let mut e = FlakeEnvironment::new(d.rect.width, d.rect.height);
            e.min_x = d.rect.min_x;
            e.min_y = d.rect.min_y;
            e.display = k;
            e
        })
        .collect();
    let mut t = 0.0;
    for _ in 0..60 * 60 {
        t += DT;
        weather.step(DT);
        wind.update(t, DT, weather.wind());
        let eff = weather.effective();
        for k in 0..2 {
            systems[k].step(DT, &envs[k], &wind, &mut m, &eff);
        }
    }
    for (k, d) in displays.iter().enumerate() {
        assert!(systems[k].count() > 50);
        for f in systems[k].flakes() {
            assert!(f.x >= d.rect.min_x - 41.0 && f.x <= d.rect.max_x() + 41.0);
            assert!(f.y >= d.rect.min_y - 21.0 && f.y <= d.rect.max_y() + 121.0);
        }
        assert!(m.grounds()[k].field.area() > 10.0);
    }
    assert!(systems[1].count() < systems[0].count());
}

#[test]
fn display_changes_keep_ground_snow() {
    let mut m = SurfaceManager::new(&two_displays(), 6);
    for k in 0..300 {
        m.contact(k as f64 * 4.0, 2.0, -1.0, 4.0, false, false, i64::MIN, 1.0, Some(0));
        m.contact(-1200.0 + k as f64 * 4.0, 302.0, 299.0, 4.0, false, false, i64::MIN, 1.0, Some(1));
    }
    let (a0, a1) = (m.grounds()[0].field.area(), m.grounds()[1].field.area());
    assert!(a0 > 100.0 && a1 > 100.0);

    m.set_displays(&[
        DisplayInfo::new(1, Rect::new(0.0, 0.0, 1500.0, 950.0)),
        DisplayInfo::new(2, Rect::new(1500.0, 0.0, 1280.0, 720.0)),
    ]);
    close(m.grounds()[1].field.area(), a1, 1e-9);
    assert_eq!(m.grounds()[1].field.min_x(), 1500.0);

    m.set_displays(&[DisplayInfo::new(1, Rect::new(0.0, 0.0, 1500.0, 950.0))]);
    assert_eq!(m.grounds().len(), 1);
    close(m.grounds()[0].field.area(), a0, 1e-9);
    m.set_displays(&two_displays());
    assert_eq!(m.grounds()[1].field.area(), 0.0);

    m.set_displays(&[DisplayInfo::new(1, Rect::new(0.0, 0.0, 1800.0, 1100.0))]);
    assert!(m.grounds()[0].field.area() > a0 * 0.9);
}

// Cursor

struct Sky {
    surfaces: SurfaceManager,
    wind: WindField,
    weather: Weather,
    flakes: FlakeSystem,
    env: FlakeEnvironment,
    t: f64,
}

impl Sky {
    fn new(seed: u64) -> Self {
        Self {
            surfaces: SurfaceManager::single(1500.0, 950.0, seed),
            wind: WindField::new(1500.0, 950.0, seed),
            weather: Weather::new(SnowPreset::Gentle, seed),
            flakes: FlakeSystem::new(1600, seed),
            env: FlakeEnvironment::new(1500.0, 950.0),
            t: 0.0,
        }
    }

    fn run(&mut self, seconds: f64) {
        for _ in 0..(seconds / DT).round() as usize {
            self.t += DT;
            self.weather.step(DT);
            self.wind.update(self.t, DT, self.weather.wind());
            let eff = self.weather.effective();
            self.flakes.step(DT, &self.env, &self.wind, &mut self.surfaces, &eff);
        }
    }
}

/// Mean speed difference between a disturbed sky and an identical undisturbed one, near the cursor
fn disturbance(strength: f64, cursor_speed: f64, settle: f64) -> f64 {
    let (mut calm, mut stirred) = (Sky::new(31), Sky::new(31));
    calm.run(10.0);
    stirred.run(10.0);
    stirred.env.cursor_active = true;
    stirred.env.cursor_strength = strength;
    stirred.env.cursor_x = 750.0;
    stirred.env.cursor_y = 500.0;
    stirred.env.cursor_vx = cursor_speed;
    calm.run(0.15);
    stirred.run(0.15);
    stirred.env.cursor_vx = 0.0;
    calm.run(settle);
    stirred.run(settle);
    assert_eq!(calm.flakes.count(), stirred.flakes.count());
    let (mut sum, mut n) = (0.0, 0.0);
    for (a, b) in calm.flakes.flakes().iter().zip(stirred.flakes.flakes()) {
        if (a.x - 750.0).hypot(a.y - 500.0) < 120.0 {
            sum += (a.vx - b.vx).hypot(a.vy - b.vy);
            n += 1.0;
        }
    }
    if n > 0.0 { sum / n } else { 0.0 }
}

#[test]
fn faster_cursor_disturbs_more_and_strength_scales_it() {
    let slow = disturbance(1.0, 300.0, 0.0);
    let fast = disturbance(1.0, 1800.0, 0.0);
    assert!(slow > 0.0);
    assert!(fast > slow * 2.0);
    assert_eq!(disturbance(0.0, 1800.0, 0.0), 0.0, "strength 0 switches the effect off");
    assert!(disturbance(2.0, 1800.0, 0.0) > fast * 1.5);
    assert!(disturbance(0.5, 1800.0, 0.0) < fast * 0.75);
}

#[test]
fn disturbance_fades_and_flakes_return_to_natural_motion() {
    let during = disturbance(1.0, 1800.0, 0.0);
    let half_second = disturbance(1.0, 1800.0, 0.5);
    let later = disturbance(1.0, 1800.0, 2.5);
    assert!(half_second < during * 0.6);
    assert!(later < during * 0.05);
}

#[test]
fn disturbance_is_subtle() {
    let mut sky = Sky::new(8);
    sky.run(10.0);
    sky.env.cursor_active = true;
    sky.env.cursor_strength = 2.0;
    sky.env.cursor_x = 750.0;
    sky.env.cursor_y = 500.0;
    sky.env.cursor_vx = 4000.0;
    sky.env.cursor_vy = 3000.0;
    sky.run(0.5);
    for f in sky.flakes.flakes() {
        assert!(f.vx.hypot(f.vy) < 1200.0);
    }
}

// Adaptive quality

#[test]
fn governor_thins_under_load_and_recovers() {
    let mut g = QualityGovernor::new();
    for _ in 0..600 {
        g.report(9.0, DT, false);
    }
    assert!(g.scale() < 0.5);
    assert!(g.scale() >= QualityGovernor::MINIMUM_SCALE);
    for _ in 0..3600 {
        g.report(0.5, DT, false);
    }
    close(g.scale(), 1.0, 1e-9);
    for _ in 0..300 {
        g.report(0.5, DT, true);
    }
    close(g.scale(), QualityGovernor::CONSTRAINED_SCALE, 1e-9);
    let mut steady = QualityGovernor::new();
    for _ in 0..600 {
        steady.report(3.0, DT, false);
    }
    assert_eq!(steady.scale(), 1.0);
}

#[test]
fn density_scale_reduces_flake_count() {
    let (mut full, mut thin) = (Sky::new(5), Sky::new(5));
    thin.env.density_scale = 0.4;
    full.run(60.0);
    thin.run(60.0);
    assert!((thin.flakes.count() as f64) < full.flakes.count() as f64 * 0.6);
}
