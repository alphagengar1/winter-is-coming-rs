//! Rain, run through the real engine: what it is drawn with, how fast and how many drops fall, the
//! splashes, and that nothing piles. The world and the shared checks are in `common`.
//!
//! `WINTER_SEASON_SHEET=<folder> cargo test -p winter-seasons --test rain sheet` writes the two
//! pictures in every colour.
mod common;
use common::*;

use winter_core::*;
use winter_render::looks::SeasonLook;
use winter_render::RecordingSink;

const RAIN: Season = Season::Rain;

fn spec() -> &'static winter_seasons::SeasonSpec {
    winter_seasons::spec(RAIN)
}

fn look(sink: &mut RecordingSink) -> SeasonLook {
    winter_seasons::look(RAIN, sink).expect("rain has a look")
}

#[test]
fn the_look_is_streaks_that_follow_the_motion_and_splash() {
    let s = spec();
    let fall = s.fall.expect("rain falls");
    assert_eq!(fall.landing, Landing::Splash);
    assert_eq!(s.pile_height, 0.0);
    assert_eq!(s.lights, LightMode::Warm);
    let mut sink = RecordingSink::default();
    let look = look(&mut sink);
    check_look(s, &look, &sink);
    assert!(look.pile.is_none(), "rain never piles");
    let streak = &look.pieces[0];
    assert!(streak.align && streak.stretch > 0.0 && streak.flip == 0.0, "a streak points along its motion and is stretched by it");
    assert!(!look.splash.align, "a droplet is round");
    for drawn in [streak, &look.splash] {
        for (d, l) in drawn.dark.iter().zip(&drawn.light).take(drawn.tints as usize) {
            let sum = |c: &[u8; 3]| c.iter().map(|v| *v as u32).sum::<u32>();
            // Pale blue-grey on dark, slate-blue on light: blue the strongest, light ones much darker
            assert!(d[2] >= d[0] && l[2] >= l[0], "rain is blue-grey: {d:?} {l:?}");
            assert!(sum(d) > 450 && sum(l) < 400, "{d:?} on dark, {l:?} on light");
        }
    }
    // Two small pictures
    let total: u32 = sink.slots.iter().map(|(_, w, h)| w * h).sum();
    assert_eq!(sink.slots.len(), 2);
    assert!(total <= 400, "rain's pictures take {total} pixels");
}

#[test]
fn drops_fall_fast_and_slant_with_the_wind() {
    let mut w = World::open_sky(RAIN, 5);
    w.populate();
    w.run(3.0);
    let (mut fall, mut side, mut n) = (0.0, 0.0, 0u64);
    w.run_each(10.0, |w| {
        for f in w.flakes.flakes() {
            fall -= f.vy;
            side += f.vx;
            n += 1;
        }
    });
    let (fall, side) = (fall / n as f64, side / n as f64);
    let slant = side.atan2(fall).to_degrees();
    println!("drops fall at {fall:.0} px/s, drift {side:.0} px/s, slant {slant:.1} degrees");
    assert!((800.0..1400.0).contains(&fall), "fall speed {fall:.0}");
    assert!(slant.abs() > 2.0 && slant.abs() < 15.0, "slant {slant:.1} degrees");
}

#[test]
fn the_number_in_the_air_settles_near_the_target() {
    let mut w = World::open_sky(RAIN, 3);
    w.run(5.0);
    let (mut count, mut target, mut steps) = (0.0, 0.0, 0.0);
    w.run_each(300.0, |w| {
        count += w.flakes.count() as f64;
        target += w.target();
        steps += 1.0;
    });
    let (count, target) = (count / steps, target / steps);
    println!("in the air {count:.0}, wanted {target:.0}");
    assert!((count - target).abs() < 0.2 * target, "{count:.0} drops in the air, the weather wants {target:.0}");
    // The middle setting on this screen: 250 to 400 drops
    assert!((250.0..=400.0).contains(&target), "the weather wants {target:.0} drops");
}

#[test]
fn landings_splash_and_nothing_piles() {
    let mut w = World::new(RAIN, 13);
    w.populate();
    let mut sink = RecordingSink::default();
    let look = look(&mut sink);
    let mut most = 0;
    let mut lowest_above_window = f64::MAX;
    let window_top = WINDOW.min_y + WINDOW.height;
    w.run_each(60.0, |w| {
        most = most.max(w.powder.count());
        for g in w.powder.grains() {
            assert_eq!(g.kind, PowderSystem::SPLASH_KIND);
            if g.x > WINDOW.min_x + 50.0 && g.x < WINDOW.min_x + WINDOW.width - 50.0 && g.y > window_top - 30.0 && g.y < window_top + 40.0 {
                lowest_above_window = lowest_above_window.min(g.y - window_top);
            }
        }
    });
    check_pieces_in_the_air(&w, &look);
    println!("up to {most} droplets at once; lowest over the window {lowest_above_window:.1} px");
    assert!(most > 20, "only {most} droplets");
    // Droplets end at the surface they came from (far enough in that none came from the window's rounded corners and drifted sideways)
    assert!(lowest_above_window > -3.0, "a droplet sank {:.1} px into the window", -lowest_above_window);
    assert_eq!(w.surfaces.total_area(), 0.0, "rain left a pile");
}

#[test]
fn asking_for_the_look_twice_registers_the_same_slots() {
    let mut sink = RecordingSink::default();
    let first = look(&mut sink);
    let slots = sink.slots.clone();
    let second = look(&mut sink);
    assert_eq!(first, second);
    assert_eq!(sink.slots, slots, "the second call added pictures");
    assert!(slots.iter().all(|(key, _, _)| key.starts_with("rain.")), "{slots:?}");
}

/// For looking at: `WINTER_SEASON_SHEET=<folder>` writes the pictures in every colour
#[test]
fn sheet_of_the_pictures() {
    let Some(dir) = std::env::var_os("WINTER_SEASON_SHEET") else { return };
    let dir = std::path::PathBuf::from(dir);
    let mut keep = KeepingSink::default();
    let look = winter_seasons::look(RAIN, &mut keep).unwrap();
    let p = look.pieces[0];
    sheet(&dir, "rain-dark", &keep, &p.dark[..p.tints as usize], [24, 27, 36]);
    sheet(&dir, "rain-light", &keep, &p.light[..p.tints as usize], [226, 230, 236]);
}
