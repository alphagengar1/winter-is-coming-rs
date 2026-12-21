//! Confetti, run through the real engine: what it is drawn with, that it falls and the number in
//! the air settles, and that it leaves a thin litter. The world and the shared checks are in `common`.
//!
//! `WINTER_SEASON_SHEET=<folder> cargo test -p winter-seasons --test confetti sheet` writes the
//! pictures in every colour.
mod common;
use common::*;

use winter_core::*;
use winter_render::looks::SeasonLook;
use winter_render::RecordingSink;

const CONFETTI: Season = Season::Confetti;

fn spec() -> &'static winter_seasons::SeasonSpec {
    winter_seasons::spec(CONFETTI)
}

fn look(sink: &mut RecordingSink) -> SeasonLook {
    winter_seasons::look(CONFETTI, sink).expect("confetti has a look")
}

#[test]
fn the_look_matches_the_spec() {
    let s = spec();
    let fall = s.fall.expect("confetti falls");
    assert_eq!(fall.landing, Landing::Pile);
    assert_eq!(fall.pieces.len(), 4, "rectangle, square, dot, streamer");
    assert_eq!(s.lights, LightMode::Gala);
    assert!((0.2..=0.4).contains(&s.pile_height), "a thin litter: {}", s.pile_height);
    for p in fall.pieces {
        // On screen a near piece is 10 to 18 pixels across
        assert!((5.0..=9.0).contains(&p.radius[1]), "near radius {}", p.radius[1]);
        // Paper: faster than a leaf's glide, far slower than rain
        assert!(p.terminal[0] >= 50.0 && p.terminal[1] <= 120.0, "fall speed {:?}", p.terminal);
    }
    // The streamer is the rare one
    assert!(fall.pieces[3].weight < 0.5 * fall.pieces[0].weight);

    let mut sink = RecordingSink::default();
    let look = look(&mut sink);
    check_look(s, &look, &sink);
    for (kind, drawn) in look.pieces.iter().enumerate() {
        assert!(drawn.flip > 0.0, "piece {kind} never turns over");
        let bright: std::collections::BTreeSet<[u8; 3]> = drawn.dark[..drawn.tints as usize].iter().copied().collect();
        assert_eq!(bright.len(), 7, "piece {kind} has canvas-confetti's seven colours");
        for (d, l) in drawn.dark.iter().zip(&drawn.light).take(drawn.tints as usize) {
            let sum = |c: &[u8; 3]| c.iter().map(|v| *v as u32).sum::<u32>();
            assert!(sum(l) < sum(d), "over a light desktop the colour is deeper: {d:?} and {l:?}");
            // Bright: each colour has at least one channel near full
            assert!(*d.iter().max().unwrap() >= 250, "{d:?} is not bright");
        }
    }

    // The pictures are pale, inside their circle, and not too many pixels
    let mut keep = KeepingSink::default();
    winter_seasons::look(CONFETTI, &mut keep).unwrap();
    assert_eq!(keep.pictures.len(), 8);
    let total: u32 = keep.pictures.iter().map(|(_, w, h, _)| w * h).sum();
    assert!(total <= 2400, "confetti's pictures take {total} pixels");
    for (key, w, h, rgba) in &keep.pictures {
        assert!(key.starts_with("confetti."), "{key}");
        let (w, h) = (*w as usize, *h as usize);
        let r = w as f64 / 2.0;
        for y in 0..h {
            for x in 0..w {
                let d = ((x as f64 + 0.5 - r).powi(2) + (y as f64 + 0.5 - r).powi(2)).sqrt();
                assert!(d <= r + 0.5 || rgba[(y * w + x) * 4 + 3] == 0, "{key}: paint outside the circle at {x},{y}");
            }
        }
        let brightest = rgba.chunks(4).filter(|p| p[3] == 255).map(|p| p[0]).max().unwrap();
        assert!(brightest >= 240, "{key} is drawn dark: {brightest}");
        assert!(rgba.chunks(4).all(|p| p[0] == p[1] && p[1] == p[2]), "{key} is not grey");
    }
}

#[test]
fn pieces_fall_and_the_count_settles() {
    let mut w = World::open_sky(CONFETTI, 3);
    w.run(30.0);
    let mut sink = RecordingSink::default();
    let look = look(&mut sink);
    let (mut count, mut target, mut steps, mut fall, mut n) = (0.0, 0.0, 0.0, 0.0, 0u64);
    let mut kinds = [0u32; 4];
    w.run_each(600.0, |w| {
        count += w.flakes.count() as f64;
        target += w.target();
        steps += 1.0;
        for f in w.flakes.flakes() {
            fall -= f.vy;
            n += 1;
            kinds[f.kind as usize] += 1;
        }
    });
    check_pieces_in_the_air(&w, &look);
    let (count, target, fall) = (count / steps, target / steps, fall / n as f64);
    println!("in the air {count:.0}, wanted {target:.0}; falling at {fall:.0} px/s; kinds {kinds:?}");
    assert!((count - target).abs() < 0.2 * target, "{count:.0} in the air, the weather wants {target:.0}");
    assert!((100.0..=220.0).contains(&target), "the weather wants {target:.0} pieces");
    assert!((60.0..=110.0).contains(&fall), "pieces fall at {fall:.0} px/s");
    assert!(kinds.iter().all(|k| *k > 0), "every piece falls: {kinds:?}");
}

#[test]
fn the_litter_is_thin_and_lies_on_every_surface() {
    let mut w = World::new(CONFETTI, 13);
    w.populate();
    w.run(90.0);
    assert!(w.ground().area() > 0.0 && w.window().area() > 0.0 && w.dock().area() > 0.0, "litter after 90 s");
    w.tune(SeasonTuning { amount: 2.0, ..SeasonTuning::default() });
    w.run(900.0);
    let h = spec().pile_height;
    for (name, top, limit) in [
        ("ground", tallest(w.ground()), SurfaceManager::GROUND_PILE_MAX * h),
        ("window", tallest(w.window()), SurfaceManager::WINDOW_PILE_MAX * h),
        ("Dock", tallest(w.dock()), SurfaceManager::DOCK_PILE_MAX * h),
    ] {
        println!("{name}: {top:.1} of {limit:.1} points high");
        assert!(top <= limit + 1e-9 && top > 0.5 * limit, "the {name} litter is {top:.2} high, the limit {limit:.2}");
        assert!(limit < 12.0, "the {name} litter may grow to {limit:.1} points: not thin");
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
}

/// For looking at: `WINTER_SEASON_SHEET=<folder>` writes the pictures in every colour
#[test]
fn sheet_of_the_pictures() {
    let Some(dir) = std::env::var_os("WINTER_SEASON_SHEET") else { return };
    let dir = std::path::PathBuf::from(dir);
    let mut keep = KeepingSink::default();
    let look = winter_seasons::look(CONFETTI, &mut keep).unwrap();
    let pile = look.pile.unwrap();
    sheet(&dir, "confetti-dark", &keep, &pile.dark[..pile.tints as usize], [24, 27, 36]);
    sheet(&dir, "confetti-light", &keep, &pile.light[..pile.tints as usize], [226, 230, 236]);
}
