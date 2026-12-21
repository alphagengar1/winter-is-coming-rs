//! Autumn, run through the real engine: how the leaves move, how many there are, what they are
//! drawn with, and how the heaps grow. The world and the shared checks are in `common`.
//!
//! Two things here are for looking at and are skipped unless asked for:
//! `WINTER_SEASON_SHEET=<folder> cargo test -p winter-seasons --test autumn sheet` writes the leaf
//! pictures in every colour, and `-- --nocapture` on `leaves_weave_and_tumble` prints the paths of a
//! few leaves.
mod common;
use common::*;

use winter_core::*;
use winter_render::looks::SeasonLook;
use winter_render::RecordingSink;

const AUTUMN: Season = Season::Autumn;

fn spec() -> &'static winter_seasons::SeasonSpec {
    winter_seasons::spec(AUTUMN)
}

fn look(sink: &mut RecordingSink) -> SeasonLook {
    winter_seasons::look(AUTUMN, sink).expect("autumn has a look")
}

/// Mean fall speed over every piece in the air, sampled every step for `seconds`
fn mean_fall_speed(world: &mut World, seconds: f64, counts: impl Fn(&Flake) -> bool) -> f64 {
    let (mut sum, mut n) = (0.0, 0u64);
    world.run_each(seconds, |w| {
        for f in w.flakes.flakes().iter().filter(|f| counts(f)) {
            sum -= f.vy;
            n += 1;
        }
    });
    assert!(n > 1000, "only {n} samples");
    sum / n as f64
}

#[test]
fn the_numbers_are_what_the_season_page_asks_for() {
    let s = spec();
    let fall = s.fall.expect("leaves fall");
    assert_eq!(fall.landing, Landing::Pile);
    assert!((2..=4).contains(&fall.pieces.len()), "{} kinds of leaf", fall.pieces.len());
    assert!(s.weather.is_some(), "autumn has its own weather");
    assert!(s.pile_height > 0.0 && s.pile_height < 1.0, "leaves heap lower than snow: {}", s.pile_height);
    assert_eq!(s.lights, LightMode::Harvest);
    for p in fall.pieces {
        // On screen a near leaf is 10 to 18 pixels long
        assert!((5.0..=9.0).contains(&p.radius[1]), "near radius {}", p.radius[1]);
        assert!(p.radius[0] < p.radius[1] && p.terminal[0] < p.terminal[1], "far leaves are smaller and slower");
        assert!(p.lift > 0.3 && p.rock > 0.5, "a leaf glides and rocks");
    }
}

#[test]
fn leaves_fall_slower_than_snow_of_their_size_and_never_rise_for_long() {
    let mut leaves = World::new(AUTUMN, 5);
    leaves.populate();
    leaves.run(10.0);
    let smallest = leaves.flakes.flakes().iter().map(|f| f.size).fold(f64::MAX, f64::min);
    let mut tracks = Tracks::default();
    let (mut sum, mut n) = (0.0, 0u64);
    leaves.run_each(60.0, |w| {
        tracks.watch(w);
        for f in w.flakes.flakes() {
            sum -= f.vy;
            n += 1;
        }
    });
    let leaf_speed = sum / n as f64;

    // Snow as big as a leaf: gentle snowfall, counting only the flakes at least as large as the
    // smallest leaf seen (the big fluffy ones and the crystals)
    let mut snow = World::new(Season::Winter, 5);
    snow.populate();
    snow.run(10.0);
    let snow_speed = mean_fall_speed(&mut snow, 60.0, |f| f.size >= smallest);
    assert!(leaf_speed < 0.85 * snow_speed, "leaves sink at {leaf_speed:.1} px/s, snow of their size at {snow_speed:.1}");
    assert!(leaf_speed > 25.0, "leaves hang in the air: {leaf_speed:.1} px/s");

    let longest = tracks.by_piece.values().map(|t| t.longest_rise).fold(0.0, f64::max);
    assert!(longest < 0.75, "a leaf rose for {longest:.2} s");
    println!("leaves {leaf_speed:.1} px/s, snow of their size {snow_speed:.1} px/s, longest rise {longest:.2} s");
}

#[test]
fn every_leaf_weaves() {
    // In still air every leaf turns back and forth as it comes down
    let mut calm = World::open_sky(AUTUMN, 9);
    calm.tune(SeasonTuning { wind: 0.0, ..SeasonTuning::default() });
    calm.run(5.0);
    let mut tracks = Tracks::default();
    calm.run_each(30.0, |w| tracks.watch(w));
    let watched = tracks.watched_for(8.0);
    assert!(watched.len() > 60, "only {} leaves watched", watched.len());
    for t in &watched {
        // The slowest leaf swings there and back in a little over five seconds
        let least = (t.seconds / 5.5).floor() as u32;
        assert!(t.turns >= least.max(2), "a leaf watched for {:.1} s turned {} times", t.seconds, t.turns);
    }

    // In the season's own breeze nearly all of them still do: a gust can carry a leaf one way for a while
    let mut breezy = World::open_sky(AUTUMN, 9);
    breezy.run(5.0);
    let mut tracks = Tracks::default();
    breezy.run_each(60.0, |w| tracks.watch(w));
    let watched = tracks.watched_for(8.0);
    let weaving = watched.iter().filter(|t| t.turns >= 2).count();
    println!("in the breeze {weaving} of {} leaves weave", watched.len());
    assert!(weaving * 10 >= watched.len() * 8, "{weaving} of {} leaves weave in the breeze", watched.len());
}

#[test]
fn the_number_in_the_air_settles_near_the_target() {
    let mut w = World::open_sky(AUTUMN, 3);
    // From an empty sky: after one fall time the sky has filled
    w.run(40.0);
    let (mut count, mut target, mut steps) = (0.0, 0.0, 0.0);
    let (mut least, mut most) = (f64::MAX, 0.0f64);
    // Twenty minutes: long enough for the weather's slow swell to come and go a few times
    w.run_each(1200.0, |w| {
        count += w.flakes.count() as f64;
        target += w.target();
        steps += 1.0;
        least = least.min(w.target());
        most = most.max(w.target());
    });
    let (count, target) = (count / steps, target / steps);
    println!("in the air {count:.0}, wanted {target:.0} (between {least:.0} and {most:.0})");
    assert!((count - target).abs() < 0.2 * target, "{count:.0} leaves in the air, the weather wants {target:.0}");
    // The middle setting on this screen: 60 to 110 leaves on average, with the weather's slow
    // swell taking it a little under or over for a while. Far fewer than snow.
    assert!((60.0..=110.0).contains(&target), "the weather wants {target:.0} leaves on average");
    assert!(least >= 45.0 && most <= 150.0, "the weather wants between {least:.0} and {most:.0} leaves");
    let snow = WeatherParams::preset(SnowPreset::Gentle).density;
    assert!(spec().weather.unwrap().density < 0.4 * snow);
}

#[test]
fn every_kind_picture_and_colour_is_one_the_look_has() {
    let mut sink = RecordingSink::default();
    let look = look(&mut sink);
    check_look(spec(), &look, &sink);
    let mut w = World::new(AUTUMN, 21);
    w.populate();
    let mut kinds = [0u32; 4];
    let mut tints = std::collections::BTreeSet::new();
    for _ in 0..40 {
        w.run(1.0);
        check_pieces_in_the_air(&w, &look);
        for f in w.flakes.flakes() {
            kinds[f.kind as usize] += 1;
            tints.insert((f.kind, f.tint));
        }
    }
    let fall = spec().fall.unwrap();
    for (kind, piece) in fall.pieces.iter().enumerate() {
        assert!(kinds[kind] > 0, "leaf {kind} never fell");
        let seen = tints.iter().filter(|(k, _)| *k as usize == kind).count();
        assert_eq!(seen, piece.tints as usize, "leaf {kind} showed {seen} of its colours");
    }
    // Leaves turn over as they fall, and the colours are not all one
    for kind in 0..fall.pieces.len() {
        let drawn = &look.pieces[kind];
        assert!(drawn.flip > 0.0, "leaf {kind} never turns over");
        let dark: std::collections::BTreeSet<[u8; 3]> = drawn.dark[..drawn.tints as usize].iter().copied().collect();
        assert_eq!(dark.len(), drawn.tints as usize, "leaf {kind} has a colour twice");
        for (d, l) in drawn.dark.iter().zip(&drawn.light).take(drawn.tints as usize) {
            let sum = |c: &[u8; 3]| c.iter().map(|v| *v as u32).sum::<u32>();
            assert!(sum(l) < sum(d), "over a light desktop the colour is deeper: {d:?} and {l:?}");
            assert!(d[0] >= d[2] && l[0] >= l[2], "autumn colours are warm: {d:?}");
        }
    }
}

#[test]
fn heaps_grow_on_the_ground_the_window_and_the_dock_and_stop_at_the_limit() {
    let mut w = World::new(AUTUMN, 13);
    w.populate();
    w.run(90.0);
    let early = (w.ground().area(), w.window().area(), w.dock().area());
    assert!(early.0 > 0.0 && early.1 > 0.0 && early.2 > 0.0, "after 90 s: ground {:.0}, window {:.0}, Dock {:.0}", early.0, early.1, early.2);

    // A long, thick fall: the heaps fill up and go no higher
    w.tune(SeasonTuning { amount: 2.0, ..SeasonTuning::default() });
    w.run(1500.0);
    let h = spec().pile_height;
    let limits = [
        ("ground", tallest(w.ground()), SurfaceManager::GROUND_PILE_MAX * h, w.ground().area(), early.0),
        ("window", tallest(w.window()), SurfaceManager::WINDOW_PILE_MAX * h, w.window().area(), early.1),
        ("Dock", tallest(w.dock()), SurfaceManager::DOCK_PILE_MAX * h, w.dock().area(), early.2),
    ];
    for (name, top, limit, area, before) in limits {
        println!("{name}: {top:.1} of {limit:.1} points high");
        assert!(area > before, "the {name} heap did not grow");
        assert!(top <= limit + 1e-9, "the {name} heap is {top:.2} high, the limit is {limit:.2}");
        assert!(top > 0.6 * limit, "the {name} heap only reached {top:.2} of {limit:.2}");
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
    // And in a fresh atlas the pictures are the same ones
    let mut other = RecordingSink::default();
    look(&mut other);
    assert_eq!(other.slots, slots);
    assert!(slots.iter().all(|(key, _, _)| key.starts_with("autumn.")), "{slots:?}");
}

#[test]
fn the_pictures_fit_their_budget() {
    let mut sink = RecordingSink::default();
    look(&mut sink);
    // The budget: 2,400 pixels in all, no picture over 24 pixels a side. The whole snow atlas is 65,536.
    let total: u32 = sink.slots.iter().map(|(_, w, h)| w * h).sum();
    println!("autumn adds {} pictures, {total} pixels", sink.slots.len());
    assert!(total <= 2400, "autumn's pictures take {total} pixels");
    for (key, w, h) in &sink.slots {
        assert!(w == h && *w <= 24, "{key} is {w} x {h}");
    }
}

#[test]
fn the_pictures_are_leaves_inside_their_circle() {
    let mut sink = KeepingSink::default();
    winter_seasons::look(AUTUMN, &mut sink).unwrap();
    assert_eq!(sink.pictures.len(), 6);
    for (key, w, h, rgba) in &sink.pictures {
        let (w, h) = (*w as usize, *h as usize);
        let alpha = |x: usize, y: usize| rgba[(y * w + x) * 4 + 3];
        // Nothing outside the circle that touches the sides: a heap turns leaves every way
        let r = w as f64 / 2.0;
        let mut solid = 0;
        for y in 0..h {
            for x in 0..w {
                let d = ((x as f64 + 0.5 - r).powi(2) + (y as f64 + 0.5 - r).powi(2)).sqrt();
                assert!(d <= r + 0.5 || alpha(x, y) == 0, "{key}: paint outside the circle at {x},{y}");
                solid += (alpha(x, y) > 128) as usize;
            }
        }
        // A leaf fills a good part of its circle, and is not a filled disc
        let share = solid as f64 / (std::f64::consts::PI * r * r);
        assert!((0.3..0.8).contains(&share), "{key} fills {share:.2} of its circle");
        // Pale, so the look's colours tint it: the brightest part is nearly white, and grey all through
        let brightest = rgba.chunks(4).filter(|p| p[3] == 255).map(|p| p[0]).max().unwrap();
        assert!(brightest >= 240, "{key} is drawn dark: {brightest}");
        assert!(rgba.chunks(4).all(|p| p[0] == p[1] && p[1] == p[2]), "{key} is not grey");
        // Veins and the folded half are darker than the rest
        let darkest = rgba.chunks(4).filter(|p| p[3] == 255).map(|p| p[0]).min().unwrap();
        assert!(darkest < 200, "{key} has no veins or shading");
    }
}

#[test]
fn leaves_weave_and_tumble() {
    // Ten seconds in the season's own weather, every position kept
    let mut w = World::open_sky(AUTUMN, 31);
    w.populate();
    w.run(3.0);
    let mut tracks = Tracks { keep_paths: true, ..Tracks::default() };
    w.run_each(10.0, |w| tracks.watch(w));
    let full: Vec<&Track> = tracks.watched_for(9.9);
    assert!(full.len() >= 20, "{} leaves were in the air all ten seconds", full.len());

    let mut widths = Vec::new();
    let mut drops = Vec::new();
    for t in &full {
        let xs: Vec<f64> = t.path.iter().map(|p| p.1).collect();
        // How far it swings from side to side around its own drift
        let n = xs.len() as f64;
        let drift = (xs[xs.len() - 1] - xs[0]) / n;
        let (mut lo, mut hi) = (f64::MAX, f64::MIN);
        for (i, x) in xs.iter().enumerate() {
            let off = x - xs[0] - drift * i as f64;
            lo = lo.min(off);
            hi = hi.max(off);
        }
        widths.push(hi - lo);
        drops.push(t.path[0].2 - t.path[t.path.len() - 1].2);
        // It comes down the whole time, a little faster and a little slower: never level for a second
        for pair in t.path.windows(61).step_by(20) {
            let fell = pair[0].2 - pair[60].2;
            assert!(fell > 8.0, "a leaf fell only {fell:.1} px in a second");
        }
        // It turns: the leaf's angle changes by a good part of a turn over ten seconds
        let (mut lo, mut hi) = (f64::MAX, f64::MIN);
        for p in &t.path {
            lo = lo.min(p.3);
            hi = hi.max(p.3);
        }
        assert!(hi - lo > 0.9, "a leaf kept nearly the same angle: {:.2} radians", hi - lo);
    }
    widths.sort_by(|a, b| a.partial_cmp(b).unwrap());
    drops.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let (narrow, wide) = (widths[widths.len() / 10], widths[widths.len() * 9 / 10]);
    println!("swing widths from {narrow:.0} to {wide:.0} px; ten-second drops from {:.0} to {:.0} px", drops[0], drops[drops.len() - 1]);
    // Not a metronome: leaves swing by different amounts and come down at different speeds
    assert!(narrow > 15.0, "the narrowest swings are {narrow:.0} px");
    assert!(wide > 1.6 * narrow, "every leaf swings alike: {narrow:.0} to {wide:.0} px");
    assert!(drops[drops.len() - 1] > 1.4 * drops[0], "every leaf falls alike");

    // For looking at: where three leaves were, twice a second
    for (k, t) in full.iter().take(3).enumerate() {
        println!("leaf {k} (kind {}, {:.1} px):", t.kind, t.size);
        for p in t.path.iter().step_by(30) {
            // The share of its width that shows as it turns over (at a flip of 1)
            println!("  t {:5.2}  x {:7.1}  y {:6.1}  angle {:6.1} deg  face {:5.2}", p.0, p.1, p.2, p.3.to_degrees(), p.4.cos());
        }
    }
}

/// For looking at: `WINTER_SEASON_SHEET=<folder>` writes the leaf pictures in every colour
#[test]
fn sheet_of_the_pictures() {
    let Some(dir) = std::env::var_os("WINTER_SEASON_SHEET") else { return };
    let dir = std::path::PathBuf::from(dir);
    let mut keep = KeepingSink::default();
    let look = winter_seasons::look(AUTUMN, &mut keep).unwrap();
    let pile = look.pile.unwrap();
    sheet(&dir, "autumn-dark", &keep, &pile.dark[..pile.tints as usize], [24, 27, 36]);
    sheet(&dir, "autumn-light", &keep, &pile.light[..pile.tints as usize], [226, 230, 236]);
}

/// For the notes: what drawing the pictures costs, and what asking again costs.
/// `cargo test --release -p winter-seasons --test autumn cost -- --nocapture --ignored`
#[test]
#[ignore = "a measurement, not a check"]
fn cost_of_the_look() {
    let mut sink = RecordingSink::default();
    let start = std::time::Instant::now();
    look(&mut sink);
    let first = start.elapsed();
    let start = std::time::Instant::now();
    for _ in 0..1000 {
        look(&mut sink);
    }
    println!("first call (draws the pictures) {first:?}; each call after it {:?}", start.elapsed() / 1000);
}

/// For the notes: how fast the heaps grow at the middle setting, and how many leaves are in the air
/// with a window and the Dock in the way.
/// `cargo test -p winter-seasons --test autumn pace -- --nocapture --ignored`
#[test]
#[ignore = "a measurement, not a check"]
fn pace_of_the_heaps() {
    let mut w = World::new(AUTUMN, 13);
    w.populate();
    for minute in 1..=40 {
        let (mut count, mut steps) = (0.0, 0.0);
        w.run_each(60.0, |w| {
            count += w.flakes.count() as f64;
            steps += 1.0;
        });
        if minute <= 5 || minute % 5 == 0 {
            let (g, wi, d) = (tallest(w.ground()), tallest(w.window()), tallest(w.dock()));
            println!("minute {minute}: {:.0} in the air; ground {g:.1}, window {wi:.1}, Dock {d:.1} points high", count / steps);
        }
    }
}
