//! Spring, run through the real engine: the look, how the petals fall, how many there are, and the
//! thin scatter they leave. The world and the shared checks are in `common`.
//!
//! `WINTER_SEASON_SHEET=<folder> cargo test -p winter-seasons --test spring sheet` writes the petal
//! pictures in every colour, for looking at.
mod common;
use common::*;

use winter_core::*;
use winter_render::looks::SeasonLook;
use winter_render::RecordingSink;

const SPRING: Season = Season::Spring;

fn spec() -> &'static winter_seasons::SeasonSpec {
    winter_seasons::spec(SPRING)
}

fn look(sink: &mut RecordingSink) -> SeasonLook {
    winter_seasons::look(SPRING, sink).expect("spring has a look")
}

#[test]
fn the_numbers_are_light_slow_petals_with_thin_piles() {
    let s = spec();
    let fall = s.fall.expect("petals fall");
    assert_eq!(fall.landing, Landing::Pile);
    assert_eq!(fall.pieces.len(), 3);
    assert!(s.weather.is_some());
    assert_eq!(s.lights, LightMode::Blossom);
    // Much lower than autumn's heaps
    assert!(s.pile_height > 0.15 && s.pile_height < 0.45, "pile height {}", s.pile_height);
    assert!(s.pile_height < 0.5 * winter_seasons::spec(Season::Autumn).pile_height);
    for p in fall.pieces {
        // 9 to 15 pixels across up close
        assert!((4.5..=7.5).contains(&p.radius[1]), "near radius {}", p.radius[1]);
        assert!(p.radius[0] < p.radius[1] && p.terminal[0] < p.terminal[1]);
        // Slow: never faster than the near autumn leaves
        assert!(p.terminal[1] <= 90.0, "terminal {}", p.terminal[1]);
    }
}

#[test]
fn every_kind_picture_and_colour_is_one_the_look_has() {
    let mut sink = RecordingSink::default();
    let look = look(&mut sink);
    check_look(spec(), &look, &sink);
    let mut w = World::new(SPRING, 21);
    w.populate();
    let mut kinds = [0u32; 4];
    for _ in 0..40 {
        w.run(1.0);
        check_pieces_in_the_air(&w, &look);
        for f in w.flakes.flakes() {
            kinds[f.kind as usize] += 1;
        }
    }
    let fall = spec().fall.unwrap();
    for kind in 0..fall.pieces.len() {
        assert!(kinds[kind] > 0, "piece {kind} never fell");
        let drawn = &look.pieces[kind];
        assert!(drawn.flip > 0.0, "piece {kind} never turns over");
        for (d, l) in drawn.dark.iter().zip(&drawn.light).take(drawn.tints as usize) {
            let sum = |c: &[u8; 3]| c.iter().map(|v| *v as u32).sum::<u32>();
            assert!(sum(l) < sum(d), "over a light desktop the colour is deeper: {d:?} and {l:?}");
            // Pink: red strongest, blue at least as strong as green
            assert!(d[0] >= d[2] && d[2] >= d[1] && l[0] >= l[2] && l[2] >= l[1], "not pink: {d:?} {l:?}");
        }
    }
    // The blossom is the rare one
    assert!(kinds[2] * 4 < kinds[0], "blossoms {} against notched petals {}", kinds[2], kinds[0]);
}

#[test]
fn petals_fall_slowly_and_the_count_settles() {
    let mut w = World::open_sky(SPRING, 3);
    w.run(40.0);
    let (mut count, mut target, mut steps) = (0.0, 0.0, 0.0);
    let (mut speed, mut n) = (0.0, 0u64);
    w.run_each(600.0, |w| {
        count += w.flakes.count() as f64;
        target += w.target();
        steps += 1.0;
        for f in w.flakes.flakes() {
            speed -= f.vy;
            n += 1;
        }
    });
    let (count, target, speed) = (count / steps, target / steps, speed / n as f64);
    println!("in the air {count:.0}, wanted {target:.0}; falling at {speed:.1} px/s");
    assert!((count - target).abs() < 0.2 * target, "{count:.0} petals in the air, the weather wants {target:.0}");
    assert!((90.0..=220.0).contains(&target), "the weather wants {target:.0} petals");
    // The source's 38 to 68 px/s, on average
    assert!((35.0..=70.0).contains(&speed), "petals sink at {speed:.1} px/s");
}

#[test]
fn piles_stay_thin_and_stop_at_the_limit() {
    let mut w = World::new(SPRING, 13);
    w.populate();
    w.run(120.0);
    let early = (w.ground().area(), w.window().area(), w.dock().area());
    assert!(early.0 > 0.0 && early.1 > 0.0 && early.2 > 0.0, "after 120 s: {early:?}");
    w.tune(SeasonTuning { amount: 2.0, ..SeasonTuning::default() });
    w.run(1500.0);
    let h = spec().pile_height;
    for (name, top, limit) in [
        ("ground", tallest(w.ground()), SurfaceManager::GROUND_PILE_MAX * h),
        ("window", tallest(w.window()), SurfaceManager::WINDOW_PILE_MAX * h),
        ("Dock", tallest(w.dock()), SurfaceManager::DOCK_PILE_MAX * h),
    ] {
        println!("{name}: {top:.1} of {limit:.1} points high");
        assert!(top <= limit + 1e-9, "the {name} pile is {top:.2} high, the limit is {limit:.2}");
        assert!(top > 0.5 * limit, "the {name} pile only reached {top:.2} of {limit:.2}");
    }
}

#[test]
fn asking_for_the_look_twice_registers_the_same_slots() {
    let mut sink = RecordingSink::default();
    let first = look(&mut sink);
    let slots = sink.slots.clone();
    let second = look(&mut sink);
    assert_eq!(first, second);
    assert_eq!(sink.slots, slots, "the second call added pictures");
    assert!(slots.iter().all(|(key, _, _)| key.starts_with("spring.")), "{slots:?}");
    let total: u32 = slots.iter().map(|(_, w, h)| w * h).sum();
    assert!(total <= 2400, "spring's pictures take {total} pixels");
}

#[test]
fn the_pictures_are_pale_and_inside_their_circle() {
    let mut sink = KeepingSink::default();
    winter_seasons::look(SPRING, &mut sink).unwrap();
    assert_eq!(sink.pictures.len(), 6);
    for (key, w, h, rgba) in &sink.pictures {
        let (w, h) = (*w as usize, *h as usize);
        let alpha = |x: usize, y: usize| rgba[(y * w + x) * 4 + 3];
        let r = w as f64 / 2.0;
        let mut solid = 0;
        for y in 0..h {
            for x in 0..w {
                let d = ((x as f64 + 0.5 - r).powi(2) + (y as f64 + 0.5 - r).powi(2)).sqrt();
                assert!(d <= r + 0.5 || alpha(x, y) == 0, "{key}: paint outside the circle at {x},{y}");
                solid += (alpha(x, y) > 128) as usize;
            }
        }
        let share = solid as f64 / (std::f64::consts::PI * r * r);
        assert!((0.25..0.9).contains(&share), "{key} fills {share:.2} of its circle");
        let brightest = rgba.chunks(4).filter(|p| p[3] == 255).map(|p| p[0]).max().unwrap();
        assert!(brightest >= 235, "{key} is drawn dark: {brightest}");
        assert!(rgba.chunks(4).all(|p| p[0] == p[1] && p[1] == p[2]), "{key} is not grey");
    }
}

/// For looking at: `WINTER_SEASON_SHEET=<folder>` writes the petal pictures in every colour
#[test]
fn sheet_of_the_pictures() {
    let Some(dir) = std::env::var_os("WINTER_SEASON_SHEET") else { return };
    let dir = std::path::PathBuf::from(dir);
    let mut keep = KeepingSink::default();
    let look = winter_seasons::look(SPRING, &mut keep).unwrap();
    let pile = look.pile.unwrap();
    sheet(&dir, "spring-dark", &keep, &pile.dark[..pile.tints as usize], [24, 27, 36]);
    sheet(&dir, "spring-light", &keep, &pile.light[..pile.tints as usize], [226, 230, 236]);
}
