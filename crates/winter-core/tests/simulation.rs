//! Port of SimulationTests.swift
mod common;
use common::*;
use winter_core::*;

const W: f64 = 1500.0;
const H: f64 = 950.0;

fn win(id: i64, x: f64, y: f64, w: f64, h: f64) -> WindowInfo {
    WindowInfo::new(id, Rect::new(x, y, w, h))
}

// Flake lifecycle

#[test]
fn flake_count_settles_near_target_and_stays_bounded() {
    for preset in SnowPreset::ALL {
        let mut w = World::new(W, H, preset);
        w.run(90.0);
        let target = WeatherParams::preset(preset).density * W * H / WeatherParams::REFERENCE_AREA;
        assert!(w.flakes.count() <= w.flakes.capacity());
        assert!(w.flakes.count() as f64 > target * 0.45, "{preset:?}");
        assert!((w.flakes.count() as f64) < target * 1.6, "{preset:?}");
    }
}

#[test]
fn capacity_is_a_hard_limit() {
    let mut w = World::with(W, H, SnowPreset::Storm, 42, 120);
    w.run(30.0);
    assert!(w.flakes.count() <= 120);
    assert!(w.flakes.count() > 60);
}

#[test]
fn flake_state_stays_finite_and_on_screen() {
    let mut w = World::new(W, H, SnowPreset::Storm);
    w.env.cursor_active = true;
    w.env.cursor_x = 700.0;
    w.env.cursor_y = 500.0;
    w.env.cursor_vx = 2000.0;
    w.env.cursor_vy = -900.0;
    w.run(40.0);
    for f in w.flakes.flakes() {
        assert!(f.x.is_finite() && f.y.is_finite());
        assert!(f.x >= -41.0 && f.x <= W + 41.0);
        assert!(f.alpha > 0.0 && f.alpha <= 0.95);
        assert!(f.vx.abs() < 1500.0);
    }
}

#[test]
fn flakes_do_not_move_in_unison() {
    let mut w = World::new(W, H, SnowPreset::Gentle);
    w.run(20.0);
    let vxs: Vec<f64> = w.flakes.flakes().iter().filter(|f| f.kind == FlakeKind::Tuft as u8).map(|f| f.vx).collect();
    let mean = vxs.iter().sum::<f64>() / vxs.len() as f64;
    let sd = (vxs.iter().map(|v| (v - mean) * (v - mean)).sum::<f64>() / vxs.len() as f64).sqrt();
    assert!(sd > 5.0);
}

#[test]
fn size_mix_keeps_large_flakes_uncommon() {
    let mut w = World::new(W, H, SnowPreset::Gentle);
    w.run(60.0);
    let mut counts = [0usize; 4];
    let mut max_radius = 0.0f64;
    for f in w.flakes.flakes() {
        counts[f.kind as usize] += 1;
        max_radius = max_radius.max(f.size);
    }
    let n = w.flakes.count() as f64;
    assert!(counts[0] as f64 / n > 0.3, "specks dominate");
    assert!(((counts[2] + counts[3]) as f64 / n) < 0.2, "large flakes are uncommon");
    assert!(max_radius < 7.0, "no oversized particles");
}

#[test]
fn cursor_wake_displaces_nearby_flakes_only() {
    let mut a = World::with(W, H, SnowPreset::Gentle, 7, 1600);
    let mut b = World::with(W, H, SnowPreset::Gentle, 7, 1600);
    a.run(10.0);
    b.run(10.0);
    b.env.cursor_active = true;
    b.env.cursor_x = 750.0;
    b.env.cursor_y = 500.0;
    b.env.cursor_vx = 1800.0;
    b.env.cursor_vy = 0.0;
    a.run(0.1);
    b.run(0.1);
    assert_eq!(a.flakes.count(), b.flakes.count());
    let (mut near, mut far) = (0, 0);
    for (fa, fb) in a.flakes.flakes().iter().zip(b.flakes.flakes()) {
        let moved = (fa.vx - fb.vx).abs() > 1.0;
        let d = (fa.x - 750.0).hypot(fa.y - 500.0);
        if d < 60.0 && moved {
            near += 1;
        }
        if d > 200.0 && moved {
            far += 1;
        }
    }
    assert_eq!(far, 0);
    assert!(near > 0);
}

// Landing

#[test]
fn snow_accumulates_on_windows_and_ground() {
    let mut w = World::new(W, H, SnowPreset::Gentle);
    w.run_windows(120.0, &[win(5, 300.0, 200.0, 600.0, 400.0)]);
    let pile = &w.surfaces.window(0).field;
    assert!(pile.area() > 100.0);
    assert!(w.surfaces.ground().field.area() > 100.0);
    assert!(w.flakes.landed() > 100);
    for i in 0..pile.count() {
        assert!(pile.h()[i] <= pile.caps()[i] + 1e-9);
    }
}

#[test]
fn storm_accumulates_faster_than_light_snow() {
    let area_after = |p| {
        let mut w = World::new(W, H, p);
        w.run_windows(60.0, &[win(5, 300.0, 200.0, 600.0, 400.0)]);
        w.surfaces.window(0).field.area()
    };
    let (light, gentle, storm) = (area_after(SnowPreset::Light), area_after(SnowPreset::Gentle), area_after(SnowPreset::Storm));
    assert!(light < gentle);
    assert!(gentle < storm);
}

#[test]
fn no_tunnelling_at_low_frame_rate() {
    let mut w = World::new(W, H, SnowPreset::Storm);
    w.env.foreground_fraction = 0.0;
    w.run_with(60.0, 1.0 / 20.0, Some(&[win(5, 0.0, 0.0, W, 600.0)]));
    for f in w.flakes.flakes() {
        if f.fade >= 1.0 && f.x >= 0.0 && f.x < W {
            assert!(f.y >= 560.0, "flake inside window at y={}", f.y);
        }
    }
    close(w.surfaces.ground().field.area(), 0.0, 1e-9);
}

#[test]
fn maximized_window_stops_spawning_instead_of_churning() {
    let mut w = World::new(W, H, SnowPreset::Gentle);
    w.env.foreground_fraction = 0.0;
    let wins = [win(5, 0.0, 0.0, W, H - 30.0)];
    w.run_windows(5.0, &wins);
    let before = w.flakes.spawned();
    w.run_windows(30.0, &wins);
    // Only the 40 px margins either side of the screen are open sky
    assert!(w.flakes.spawned() - before < 120);
    assert!(w.flakes.skipped_spawns() > 300);
}

#[test]
fn a_tiled_window_below_the_menu_bar_still_gets_snow() {
    // A 38 pt menu bar. A tiled window starts 12 pt below it (50 pt from the top of the display):
    // its top edge shows, so snow falls on it. A window right under the menu bar hides its edge.
    let tiled = [win(5, 0.0, 0.0, W, H - 50.0)];
    let flush = [win(5, 0.0, 0.0, W, H - 38.0)];
    let display = DisplayInfo::new(0, Rect::new(0.0, 0.0, W, H));

    let mut w = World::new(W, H, SnowPreset::Storm);
    w.env.foreground_fraction = 0.0;
    w.surfaces.set_displays(&[display.with_top_inset(38.0)]);
    w.run_windows(60.0, &tiled);
    assert!(!w.surfaces.is_sky_blocked(W / 2.0, 0), "the sky over a tiled window is open");
    let h = w.surfaces.windows().next().unwrap().field.h();
    let mean = h.iter().sum::<f64>() / h.len() as f64;
    assert!(mean > 1.0, "a minute of storm leaves a pile on a tiled window: mean height {mean:.2}");

    let mut w = World::new(W, H, SnowPreset::Storm);
    w.surfaces.set_displays(&[display.with_top_inset(38.0)]);
    w.run_windows(1.0, &flush);
    assert!(w.surfaces.is_sky_blocked(W / 2.0, 0), "right under the menu bar the top edge is hidden");

    // Without the menu bar's height the old guess stands: 60 pt from the top counts as hidden
    let mut w = World::new(W, H, SnowPreset::Storm);
    w.run_windows(1.0, &tiled);
    assert!(w.surfaces.is_sky_blocked(W / 2.0, 0));
}

#[test]
fn shedding_all_windows_turns_their_snow_into_powder() {
    let mut w = World::new(W, H, SnowPreset::Storm);
    w.env.foreground_fraction = 0.0;
    let wins = [win(5, 100.0, 0.0, 600.0, 500.0), win(6, 800.0, 0.0, 500.0, 300.0)];
    w.run_windows(60.0, &wins);
    let on_windows: f64 = w.surfaces.windows().map(|s| s.field.area()).sum();
    assert!(on_windows > 200.0, "a minute of storm piles snow on both windows: {on_windows:.0}");
    let before = w.powder.emitted_mass();
    w.surfaces.shed_windows(&mut w.powder, 60.0);
    close(w.surfaces.windows().map(|s| s.field.area()).sum::<f64>(), 0.0, 1e-9);
    close(w.powder.emitted_mass() - before, on_windows, on_windows * 0.02);
    assert!(w.powder.count() > 20, "the snow leaves as a cloud of powder");
}

// Windows

#[test]
fn occlusion_matches_brute_force() {
    let mut rng = SeededRng::new(99);
    for _ in 0..40 {
        let mut m = SurfaceManager::single(W, H, 1);
        let mut powder = PowderSystem::new(10, 1);
        let mut wins = vec![];
        for id in 1..=8 {
            let r = Rect::new(rng.range(-100.0, 1300.0), rng.range(0.0, 700.0), rng.range(120.0, 700.0), rng.range(80.0, 500.0));
            wins.push(WindowInfo::new(id, r));
        }
        m.update(&wins, 1.0 / 30.0, 0.0, &mut powder, keep);
        for i in 0..m.window_count() {
            let s = m.window(i);
            for c in 0..s.field.count() {
                let (px, py) = (s.field.col_x(c), s.field.top_y() + 1.0);
                let mut expect = px >= 0.0 && px <= W && py <= H;
                for j in 0..i {
                    if m.window(j).rect().contains(px, py) {
                        expect = false;
                    }
                }
                assert_eq!(s.field.visible()[c], expect, "window {i} column {c}");
            }
        }
    }
}

#[test]
fn reordering_and_space_switch_lose_no_snow() {
    let mut w = World::new(W, H, SnowPreset::Storm);
    let a = win(1, 200.0, 200.0, 500.0, 300.0);
    let b = win(2, 400.0, 300.0, 500.0, 300.0);
    w.run_windows(60.0, &[a, b]);
    let area_a = w.surfaces.surface(1).unwrap().field.area();
    assert!(area_a > 50.0);

    let t = w.time;
    w.surfaces.update(&[b, a], 1.0 / 30.0, t, &mut w.powder, keep);
    w.surfaces.update(&[a, b], 1.0 / 30.0, t, &mut w.powder, keep);
    close(w.surfaces.surface(1).unwrap().field.area(), area_a, 1e-9);

    w.surfaces.update(&[], 1.0 / 30.0, t, &mut w.powder, keep);
    assert_eq!(w.surfaces.window_count(), 0);
    assert_eq!(w.surfaces.hidden_count(), 2);
    assert_eq!(w.powder.count(), 0, "nothing should fall when a window merely goes off screen");
    w.surfaces.update(&[a, b], 1.0 / 30.0, t, &mut w.powder, keep);
    close(w.surfaces.surface(1).unwrap().field.area(), area_a, 1e-9);

    w.surfaces.update(&[b], 1.0 / 30.0, t, &mut w.powder, drop_it);
    assert!(w.surfaces.surface(1).is_none());
    assert!(w.powder.count() > 0);
}

#[test]
fn slow_drag_keeps_snow_and_shake_sheds_it() {
    let filled = || {
        let mut w = World::new(W, H, SnowPreset::Storm);
        w.run_windows(90.0, &[win(1, 300.0, 300.0, 600.0, 300.0)]);
        w
    };
    let dt = 1.0 / 60.0;
    let mut w = filled();
    let mut rng = SeededRng::new(5);
    let start = w.surfaces.surface(1).unwrap().field.area();
    let mut x = 300.0;
    for step in 0..90 {
        if step < 60 {
            x += 300.0 * dt + rng.range(-0.8, 0.8);
        }
        let t = w.time;
        w.surfaces.update(&[win(1, x, 300.0, 600.0, 300.0)], dt, t, &mut w.powder, keep);
    }
    let s = w.surfaces.surface(1).unwrap();
    assert!(s.field.area() >= start * 0.95);
    close(s.field.min_x(), x, 1e-9);

    let mut v = filled();
    let start2 = v.surfaces.surface(1).unwrap().field.area();
    let mut t = 0.0;
    for _ in 0..36 {
        t += dt;
        let sx = 300.0 + 70.0 * (t * 2.0 * std::f64::consts::PI * 5.0).sin();
        let now = v.time;
        v.surfaces.update(&[win(1, sx, 300.0, 600.0, 300.0)], dt, now, &mut v.powder, keep);
    }
    assert!(v.surfaces.surface(1).unwrap().field.area() < start2 * 0.25);
    assert!(v.powder.count() > 50);
}

#[test]
fn desktop_slide_carries_snow_without_shedding() {
    // A fast swipe to the next desktop: both windows move sideways together, like the recorded slide
    let mut w = World::new(W, H, SnowPreset::Storm);
    w.run_windows(90.0, &[win(1, 300.0, 300.0, 400.0, 300.0), win(2, 900.0, 200.0, 300.0, 300.0)]);
    let a0 = w.surfaces.surface(1).unwrap().field.area();
    let b0 = w.surfaces.surface(2).unwrap().field.area();
    let dt = 1.0 / 60.0;
    let mut shift = 0.0;
    for step in 0..24 {
        // Fast start, eased stop: large accelerations a single dragged window would shed snow at
        let v = 3000.0 * (1.0 - step as f64 / 24.0);
        shift -= v * dt;
        let t = w.time;
        w.surfaces.update(&[win(1, 300.0 + shift, 300.0, 400.0, 300.0), win(2, 900.0 + shift, 200.0, 300.0, 300.0)],
                          dt, t, &mut w.powder, keep);
    }
    let a = w.surfaces.surface(1).unwrap();
    close(a.field.min_x(), 300.0 + shift, 1e-9);
    assert!(a.field.area() >= a0 * 0.99, "window 1 kept its snow: {a0} -> {}", a.field.area());
    assert!(w.surfaces.surface(2).unwrap().field.area() >= b0 * 0.99);
}

// Powder

#[test]
fn powder_mass_is_accounted_for() {
    let mut w = World::new(W, H, SnowPreset::Storm);
    w.run_windows(90.0, &[win(1, 300.0, 300.0, 600.0, 300.0)]);
    let pile = w.surfaces.surface(1).unwrap().field.area();
    let t = w.time;
    w.surfaces.update(&[], 1.0 / 60.0, t, &mut w.powder, drop_it);
    close(w.powder.emitted_mass(), pile, 1e-6);
    assert!(w.powder.count() <= w.powder.capacity());
    for _ in 0..5 {
        w.run(1.0);
        let p = &w.powder;
        close(p.emitted_mass(), p.airborne_mass() + p.settled_mass() + p.dispersed_mass(), 1e-6);
    }
    w.run(10.0);
    assert_eq!(w.powder.count(), 0, "powder settles or fades; it never lingers");
}

#[test]
fn powder_is_mostly_fine_and_slows_quickly() {
    let mut powder = PowderSystem::new(2400, 3);
    let mut surfaces = SurfaceManager::single(W, H, 3);
    let mut wind = WindField::new(W, H, 3);
    wind.update(0.0, 0.0, WindParams::new(0.0, 0.0, 0.0));
    powder.begin_batch(200.0 * 30.0);
    for k in 0..200 {
        powder.add(400.0 + k as f64 * 3.0, 600.0, 10.0, 30.0, 900.0, 0.0, 60.0, 1, 0.0);
    }
    powder.end_batch();
    let fragments = powder.grains().iter().filter(|g| g.kind == PowderSystem::FRAGMENT_KIND).count();
    assert!(powder.count() > 500);
    assert!((fragments as f64 / powder.count() as f64) < 0.03, "compact fragments are rare");
    for g in powder.grains().iter().filter(|g| g.kind == PowderSystem::POWDER_KIND) {
        assert!(g.size < 1.5, "powder is fine");
    }
    for step in 0..30 {
        powder.step(1.0 / 60.0, step as f64 / 60.0, &wind, &mut surfaces);
    }
    let fine: Vec<f64> = powder.grains().iter().filter(|g| g.kind == PowderSystem::POWDER_KIND).map(|g| g.vx).collect();
    let mean = fine.iter().sum::<f64>() / fine.len() as f64;
    assert!(mean < 900.0 * 0.2, "air drag should have taken most of the throw within half a second");
}

#[test]
fn huge_release_stays_within_capacity() {
    let mut powder = PowderSystem::new(300, 3);
    powder.begin_batch(500.0 * 48.0);
    for k in 0..500 {
        powder.add(k as f64 * 3.0, 600.0, 16.0, 48.0, 0.0, 0.0, 40.0, 1, 0.0);
    }
    powder.end_batch();
    assert!(powder.count() <= 300);
    close(powder.emitted_mass(), powder.airborne_mass() + powder.dispersed_mass(), 1e-6);
    assert!(powder.airborne_mass() > powder.emitted_mass() * 0.9, "the budget is met by heavier grains, not lost snow");
}

// Long runs and cost

#[test]
fn melting_reaches_steady_state() {
    let mut w = World::new(W, H, SnowPreset::Gentle);
    let wins = [win(1, 300.0, 300.0, 600.0, 300.0)];
    let mut samples = vec![];
    for _ in 0..40 {
        for _ in 0..15 {
            w.run_with(2.0, 1.0 / 30.0, Some(&wins));
            w.surfaces.settle(2.0, 0.03, 0.0);
        }
        samples.push(w.surfaces.surface(1).unwrap().field.area());
    }
    let cap = w.surfaces.surface(1).unwrap().field.caps().iter().sum::<f64>() * SnowField::COL_W;
    let late = &samples[samples.len() - 10..];
    let (lo, hi) = late.iter().fold((f64::MAX, f64::MIN), |(a, b), &v| (a.min(v), b.max(v)));
    assert!(lo > 0.0);
    assert!(hi < cap * 0.9, "with melting on, piles should not saturate");
    assert!(hi - lo < cap * 0.35);
}

#[test]
fn simulation_step_is_cheap() {
    let mut w = World::new(W, H, SnowPreset::Storm);
    let mut rng = SeededRng::new(8);
    let mut wins = vec![];
    for id in 1..=40 {
        let r = Rect::new(rng.range(0.0, 1200.0), rng.range(0.0, 700.0), rng.range(150.0, 500.0), rng.range(100.0, 400.0));
        wins.push(WindowInfo::new(id, r));
    }
    w.run_windows(20.0, &wins);
    assert!(w.flakes.count() > 100);
    let steps = 600;
    let t0 = std::time::Instant::now();
    for _ in 0..steps {
        w.time += 1.0 / 60.0;
        w.wind.update(w.time, 1.0 / 60.0, w.weather.wind());
        let eff = w.weather.effective();
        w.flakes.step(1.0 / 60.0, &w.env, &w.wind, &mut w.surfaces, &eff);
        w.powder.step(1.0 / 60.0, w.time, &w.wind, &mut w.surfaces);
    }
    let per_step = t0.elapsed().as_secs_f64() / steps as f64;
    println!("simulation step with {} flakes and 40 windows: {} ms", w.flakes.count(), per_step * 1000.0);
    if !cfg!(debug_assertions) {
        assert!(per_step < 0.0005);
    }
}
