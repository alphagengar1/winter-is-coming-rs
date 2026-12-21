//! Fireflies: paths that repeat for a seed, stay on the screen and curve gently; soft pulses with
//! long dark gaps; and a count that follows its target a fly at a time inside a fixed capacity.
use std::collections::HashMap;
use winter_core::{Firefly, FireflySystem, Rect};

const DT: f64 = 1.0 / 60.0;
/// A display that does not start at the origin, so a mix-up between global and local points shows
const SCREEN: Rect = Rect::new(-300.0, 120.0, 1440.0, 900.0);

/// A system with `n` flies out, after the half minute it takes them all to arrive
fn settled(n: usize, seed: u64) -> FireflySystem {
    let mut s = FireflySystem::new(48, seed);
    s.set_target(n);
    for _ in 0..30 * 60 {
        s.step(DT, SCREEN);
    }
    assert_eq!(s.count(), n, "all {n} flies are out after half a minute");
    s
}

/// The change between two headings, the short way round
fn turned(a: f64, b: f64) -> f64 {
    let mut d = b - a;
    while d > std::f64::consts::PI {
        d -= std::f64::consts::TAU;
    }
    while d < -std::f64::consts::PI {
        d += std::f64::consts::TAU;
    }
    d
}

// Paths

#[test]
fn the_same_seed_gives_the_same_night_and_another_seed_a_different_one() {
    let mut a = FireflySystem::new(48, 7);
    let mut b = FireflySystem::new(48, 7);
    let mut c = FireflySystem::new(48, 8);
    for s in [&mut a, &mut b, &mut c] {
        s.set_target(14);
    }
    let mut differs = false;
    for _ in 0..60 * 60 {
        a.step(DT, SCREEN);
        b.step(DT, SCREEN);
        c.step(DT, SCREEN);
        assert_eq!(a.flies(), b.flies());
        differs |= a.flies() != c.flies();
    }
    assert_eq!(a.count(), 14);
    assert!(differs);
}

#[test]
fn flies_stay_on_the_screen_low_but_off_the_bottom_for_ten_minutes() {
    for seed in [1, 2, 3] {
        let mut s = FireflySystem::new(48, seed);
        s.set_target(if seed == 3 { 48 } else { 14 });
        let (mut samples, mut low) = (0u64, 0u64);
        let two_thirds = SCREEN.min_y + SCREEN.height * 2.0 / 3.0;
        for _ in 0..10 * 60 * 60 {
            s.step(DT, SCREEN);
            for f in s.flies() {
                // They turn back by themselves well before the edges of the area they keep to
                // (10 points inside the sides, from 37 points up to 0.74 of the height)
                assert!(f.x > SCREEN.min_x + 12.0 && f.x < SCREEN.max_x() - 12.0, "x {} is at the screen's side", f.x);
                assert!(f.y > SCREEN.min_y + 40.0, "y {} is at the very bottom", f.y);
                assert!(f.y < SCREEN.min_y + SCREEN.height * 0.735, "y {} is too high", f.y);
                samples += 1;
                low += (f.y < two_thirds) as u64;
            }
        }
        assert!(samples > 400_000);
        assert!(low as f64 > samples as f64 * 0.95, "only {low} of {samples} in the lower two thirds");
    }
}

#[test]
fn flies_use_the_whole_width_and_most_of_the_lower_two_thirds() {
    // Over ten minutes the flies between them visit every part of a coarse grid over that area
    let mut s = FireflySystem::new(48, 11);
    s.set_target(14);
    let mut seen = [[false; 8]; 4];
    for _ in 0..10 * 60 * 60 {
        s.step(DT, SCREEN);
        for f in s.flies() {
            let col = (((f.x - SCREEN.min_x) / SCREEN.width) * 8.0) as usize;
            let row = (((f.y - SCREEN.min_y) / (SCREEN.height * 0.68)) * 4.0) as usize;
            if row < 4 {
                seen[row][col.min(7)] = true;
            }
        }
    }
    assert!(seen.iter().flatten().all(|&v| v), "{seen:?}");
}

#[test]
fn flies_stay_spread_over_the_screen_instead_of_bunching_up() {
    // Looked at every ten seconds for ten minutes, over eight nights: a quarter of the width is
    // hardly ever without a fly (flies that wandered with no home of their own would leave one
    // empty at about one look in ten), and no quarter ever holds most of them
    let (mut looks, mut empty) = (0, 0);
    for seed in 1..=8 {
        let mut s = settled(14, seed);
        for step in 0..10 * 60 * 60 {
            s.step(DT, SCREEN);
            if step % 600 == 0 {
                let mut quarters = [0; 4];
                for f in s.flies() {
                    quarters[((((f.x - SCREEN.min_x) / SCREEN.width) * 4.0) as usize).min(3)] += 1;
                }
                looks += 1;
                empty += quarters.iter().filter(|&&n| n == 0).count();
                assert!(quarters.iter().all(|&n| n <= 8), "{quarters:?} with seed {seed}");
            }
        }
    }
    assert_eq!(looks, 480);
    assert!(empty <= 12, "a quarter of the width was empty at {empty} of {looks} looks");
}

#[test]
fn speed_stays_within_limits_and_the_heading_turns_smoothly_but_never_stops_turning() {
    let mut s = settled(14, 21);
    // For each fly: where it was, its heading, and how much the heading changed in the last step
    let mut last: HashMap<u32, (Firefly, Option<f64>, Option<f64>)> = HashMap::new();
    // How far each fly's heading has swung since the last five-second mark: least and most
    let mut swing: HashMap<u32, (f64, f64, f64)> = HashMap::new();
    let (mut slowest, mut fastest, mut sharpest) = (f64::MAX, 0.0f64, 0.0f64);
    for step in 0..5 * 60 * 60 {
        s.step(DT, SCREEN);
        for f in s.flies() {
            let Some(&(was, heading_was, turn_was)) = last.get(&f.id) else {
                last.insert(f.id, (*f, None, None));
                continue;
            };
            let (dx, dy) = (f.x - was.x, f.y - was.y);
            let speed = dx.hypot(dy) / DT;
            slowest = slowest.min(speed);
            fastest = fastest.max(speed);
            assert!((FireflySystem::MIN_SPEED..=FireflySystem::MAX_SPEED).contains(&speed), "speed {speed}");
            let heading = dy.atan2(dx);
            let mut turn = None;
            if let Some(h0) = heading_was {
                let d = turned(h0, heading);
                // No jump: at most a few degrees from one frame to the next
                assert!(d.abs() < 0.08, "the heading jumped by {d} in one frame");
                sharpest = sharpest.max(d.abs());
                // No jitter: the turning itself changes slowly
                if let Some(t0) = turn_was {
                    assert!((d - t0).abs() < 0.008, "the turning changed by {} in one frame", d - t0);
                }
                turn = Some(d);
                let e = swing.entry(f.id).or_insert((0.0, 0.0, 0.0));
                e.0 += d;
                e.1 = e.1.min(e.0);
                e.2 = e.2.max(e.0);
            }
            last.insert(f.id, (*f, Some(heading), turn));
        }
        if step % 300 == 299 {
            // Never a straight line: in any five seconds the heading swings by a fair angle
            for (id, e) in swing.iter_mut() {
                assert!(e.2 - e.1 > 0.25, "fly {id} flew nearly straight for five seconds ({})", e.2 - e.1);
                *e = (0.0, 0.0, 0.0);
            }
        }
    }
    // The limits are used, not just respected: some flies dawdle and some hurry
    assert!(slowest < 17.0 && fastest > 26.0, "{slowest} to {fastest}");
    // A fly turning back at an edge turns faster than one wandering, but still gently
    assert!(sharpest > 0.01, "{sharpest}");
}

#[test]
fn a_change_of_frame_rate_keeps_flies_slow_and_on_the_screen() {
    for dt in [1.0 / 30.0, 1.0 / 120.0, 0.1, 5.0] {
        let mut s = FireflySystem::new(48, 5);
        s.set_target(20);
        let mut last: HashMap<u32, Firefly> = HashMap::new();
        for _ in 0..6000 {
            s.step(dt, SCREEN);
            for f in s.flies() {
                assert!(SCREEN.contains(f.x, f.y));
                if let Some(was) = last.get(&f.id) {
                    // A step longer than a tenth of a second is cut to a tenth
                    let speed = (f.x - was.x).hypot(f.y - was.y) / dt.min(0.1);
                    assert!(speed > 11.0 && speed < 31.0, "speed {speed} at dt {dt}");
                }
                last.insert(f.id, *f);
            }
        }
        assert_eq!(s.count(), 20);
    }
}

// Light

#[test]
fn each_fly_is_dark_most_of_the_time_and_its_glow_rises_and_falls_smoothly() {
    let mut s = settled(14, 31);
    struct Seen {
        glow: f64,
        frames: u32,
        dark: u32,
        /// The frame its last pulse began, and the gaps between pulses in seconds
        began: Option<u32>,
        gaps: Vec<f64>,
        /// Whether its glow was falling, and how often it rose again without going dark between
        falling: bool,
        rose_again: u32,
        brightest: f64,
    }
    let mut seen: HashMap<u32, Seen> = HashMap::new();
    let (mut lit_sum, mut lit_most, mut frames) = (0usize, 0usize, 0u32);
    for frame in 0..10 * 60 * 60u32 {
        s.step(DT, SCREEN);
        frames += 1;
        let lit = s.flies().iter().filter(|f| f.glow > 0.0).count();
        lit_sum += lit;
        lit_most = lit_most.max(lit);
        for f in s.flies() {
            assert!((0.0..=1.0).contains(&f.glow));
            let e = seen.entry(f.id).or_insert(Seen {
                glow: f.glow,
                frames: 0,
                dark: 0,
                began: None,
                gaps: Vec::new(),
                falling: false,
                rose_again: 0,
                brightest: 0.0,
            });
            let change = f.glow - e.glow;
            // Smooth: the quickest part of a pulse, its rise, still takes about nine frames
            assert!(change.abs() < 0.18, "the glow jumped by {change} in one frame");
            if e.glow == 0.0 && f.glow > 0.0 {
                if let Some(b) = e.began {
                    e.gaps.push((frame - b) as f64 * DT);
                }
                e.began = Some(frame);
                e.falling = false;
            } else if change < -1e-9 {
                e.falling = true;
            } else if change > 1e-9 && e.falling {
                e.falling = false;
                e.rose_again += 1;
            }
            e.frames += 1;
            e.dark += (f.glow == 0.0) as u32;
            e.brightest = e.brightest.max(f.glow);
            e.glow = f.glow;
        }
    }
    assert_eq!(seen.len(), 14);
    let (mut pulses, mut doubles) = (0usize, 0u32);
    for (id, e) in &seen {
        let dark = e.dark as f64 / e.frames as f64;
        assert!(dark > 0.55, "fly {id} is dark only {dark} of the time");
        assert!(e.gaps.len() > 90, "fly {id} pulsed only {} times in ten minutes", e.gaps.len());
        for &gap in &e.gaps {
            assert!(gap > 2.0 - 2.0 * DT && gap < 6.0 + 2.0 * DT, "fly {id}: {gap} s between two pulses");
        }
        assert!(e.brightest > 0.4, "fly {id} never gets brighter than {}", e.brightest);
        pulses += e.gaps.len();
        doubles += e.rose_again;
    }
    // Each on its own rhythm: the flies' usual gaps are spread out, not one shared number
    let mut usual: Vec<f64> = seen.values().map(|e| e.gaps.iter().sum::<f64>() / e.gaps.len() as f64).collect();
    usual.sort_by(|a, b| a.partial_cmp(b).unwrap());
    assert!(usual[13] - usual[0] > 1.5, "{usual:?}");
    // Sometimes a double pulse, but mostly single ones
    assert!(doubles > 20 && (doubles as usize) < pulses / 2, "{doubles} double pulses in {pulses}");
    // Only a handful glow at any instant
    let usually_lit = lit_sum as f64 / frames as f64;
    assert!(usually_lit > 1.5 && usually_lit < 5.0, "{usually_lit} lit on average");
    assert!(lit_most <= 11, "{lit_most} of 14 lit at once");
    // Taken together they are dark at least seven tenths of the time
    assert!(usually_lit / 14.0 < 0.3);
}

#[test]
fn near_flies_are_bigger_and_brighter_and_they_are_the_smaller_share() {
    let mut s = settled(48, 41);
    let mut brightest: HashMap<u32, f64> = HashMap::new();
    for _ in 0..60 * 60 {
        s.step(DT, SCREEN);
        for f in s.flies() {
            let b = brightest.entry(f.id).or_insert(0.0);
            *b = b.max(f.glow);
        }
    }
    let near: Vec<&Firefly> = s.flies().iter().filter(|f| f.near).collect();
    let far: Vec<&Firefly> = s.flies().iter().filter(|f| !f.near).collect();
    assert!(near.len() >= 6 && near.len() < far.len(), "{} near, {} far", near.len(), far.len());
    let smallest_near = near.iter().map(|f| f.size).fold(f64::MAX, f64::min);
    let biggest_far = far.iter().map(|f| f.size).fold(0.0, f64::max);
    assert!(smallest_near > biggest_far);
    let dimmest_near = near.iter().map(|f| brightest[&f.id]).fold(f64::MAX, f64::min);
    let brightest_far = far.iter().map(|f| brightest[&f.id]).fold(0.0, f64::max);
    assert!(dimmest_near > 0.7 && brightest_far <= 0.8 && brightest_far > 0.4, "{dimmest_near} {brightest_far}");
}

// Count

#[test]
fn the_count_follows_the_target_up_and_down_a_fly_at_a_time_and_reaches_zero() {
    let mut s = FireflySystem::new(48, 51);
    assert_eq!((s.count(), s.target()), (0, 0));
    s.step(DT, SCREEN);
    assert_eq!(s.count(), 0, "nothing comes out unasked");

    s.set_target(14);
    let mut ids: Vec<u32> = Vec::new();
    let mut counts = Vec::new();
    for _ in 0..20 * 60 {
        let before = s.count();
        s.step(DT, SCREEN);
        assert!(s.count() >= before && s.count() <= before + 1, "they arrive one at a time");
        for f in s.flies() {
            if !ids.contains(&f.id) {
                assert_eq!(f.glow, 0.0, "a new fly appears dark");
                ids.push(f.id);
            }
        }
        counts.push(s.count());
    }
    // Not all at once: few after two seconds, about half after five, all between seven and fifteen
    assert!(counts[2 * 60] >= 1 && counts[2 * 60] <= 5, "{} after 2 s", counts[2 * 60]);
    assert!(counts[5 * 60] >= 4 && counts[5 * 60] <= 10, "{} after 5 s", counts[5 * 60]);
    assert!(counts[7 * 60] < 14, "all 14 were out after 7 s");
    assert_eq!(counts[15 * 60], 14);
    assert_eq!(ids.len(), 14);

    // Down to 5, then to none
    for (target, name) in [(5, "five"), (0, "none")] {
        let from = s.count();
        s.set_target(target);
        let mut glow: HashMap<u32, f64> = s.flies().iter().map(|f| (f.id, f.glow)).collect();
        let mut counts = Vec::new();
        for _ in 0..20 * 60 {
            let before = s.count();
            s.step(DT, SCREEN);
            assert!(s.count() <= before, "none arrive while they are leaving");
            // A fly that went was dark, or at the very end of its fade, the frame before
            glow.retain(|id, g| {
                let stays = s.flies().iter().any(|f| f.id == *id);
                assert!(stays || *g < 0.02, "a fly left while glowing at {g}");
                stays
            });
            for f in s.flies() {
                glow.insert(f.id, f.glow);
            }
            counts.push(s.count());
        }
        assert!(counts[60] > target, "down to {name} within a second");
        assert!(counts[3 * 60] > target && counts[3 * 60] < from, "{} after 3 s", counts[3 * 60]);
        assert_eq!(counts[16 * 60], target, "down to {name} after 16 s");
    }
    assert_eq!(s.count(), 0);
    for _ in 0..600 {
        s.step(DT, SCREEN);
    }
    assert_eq!(s.count(), 0, "and they stay away");
}

#[test]
fn capacity_is_never_exceeded_and_the_storage_never_grows() {
    let mut s = FireflySystem::new(8, 61);
    let room = s.allocated();
    let place = s.flies().as_ptr();
    assert_eq!((s.capacity(), room), (8, 8));
    s.set_target(1000);
    assert_eq!(s.target(), 8, "the target is cut down to the capacity");
    let mut most = 0;
    for step in 0..40 * 60 * 60 {
        // Now and then everyone is sent away and called back before they have all gone
        match step % 2400 {
            0 => s.set_target(1000),
            1500 => s.set_target(0),
            1700 => s.set_target(3),
            1750 => s.set_target(8),
            _ => {}
        }
        s.step(DT, SCREEN);
        assert!(s.count() <= 8);
        most = most.max(s.count());
    }
    assert_eq!(most, 8);
    assert_eq!(s.allocated(), room);
    assert_eq!(s.flies().as_ptr(), place, "the list was moved, so it was allocated again");
    s.clear();
    assert_eq!((s.allocated(), s.flies().as_ptr()), (room, place));
}

#[test]
fn clear_removes_every_fly_at_once_and_they_do_not_come_back_unasked() {
    let mut s = settled(14, 71);
    s.clear();
    assert_eq!((s.count(), s.target()), (0, 0));
    assert!(s.flies().is_empty());
    for _ in 0..600 {
        s.step(DT, SCREEN);
    }
    assert_eq!(s.count(), 0);
    // Asked again, they come back
    s.set_target(6);
    for _ in 0..20 * 60 {
        s.step(DT, SCREEN);
    }
    assert_eq!(s.count(), 6);
}

// The helpers and odd input

#[test]
fn the_amount_setting_gives_about_fourteen_flies_at_the_middle_on_a_laptop_screen() {
    assert_eq!(FireflySystem::target_for(0.5, 1440.0, 900.0), 14);
    assert_eq!(FireflySystem::target_for(0.0, 1440.0, 900.0), 0);
    assert_eq!(FireflySystem::target_for(1.0, 1440.0, 900.0), 28);
    assert_eq!(FireflySystem::target_for(7.0, 1440.0, 900.0), 28, "above 1 counts as 1");
    assert_eq!(FireflySystem::target_for(-1.0, 1440.0, 900.0), 0);
    assert_eq!(FireflySystem::target_for(f64::NAN, 1440.0, 900.0), 0);
    assert_eq!(FireflySystem::target_for(0.5, 0.0, 0.0), 0);
    // More on a larger screen, never fewer for more amount
    assert!(FireflySystem::target_for(0.5, 2560.0, 1440.0) > 30);
    let mut last = 0;
    for k in 0..=20 {
        let n = FireflySystem::target_for(k as f64 / 20.0, 1440.0, 900.0);
        assert!(n >= last);
        last = n;
    }
    // Whatever it says, the system keeps to its capacity
    let mut s = FireflySystem::new(48, 1);
    s.set_target(FireflySystem::target_for(1.0, 5120.0, 2880.0));
    assert_eq!(s.target(), 48);
}

#[test]
fn dark_hours_are_the_evening_and_the_night() {
    for hour in 0..24 {
        assert_eq!(FireflySystem::dark_hour(hour), !(5..20).contains(&hour), "hour {hour}");
    }
}

#[test]
fn odd_steps_and_tiny_screens_do_no_harm() {
    let mut s = settled(14, 81);
    let before = s.flies().to_vec();
    for dt in [0.0, -1.0, f64::NAN] {
        s.step(dt, SCREEN);
    }
    assert_eq!(s.flies(), &before[..], "a step of no time changes nothing");

    // Screens too small to wander in: nothing breaks, and every number stays a real number
    for tiny in [Rect::new(0.0, 0.0, 0.0, 0.0), Rect::new(5.0, 5.0, 12.0, 9.0), Rect::new(0.0, 0.0, 200.0, 60.0)] {
        let mut s = FireflySystem::new(48, 91);
        s.set_target(10);
        for _ in 0..30 * 60 {
            s.step(DT, tiny);
        }
        assert_eq!(s.count(), 10);
        for f in s.flies() {
            assert!(f.x.is_finite() && f.y.is_finite() && f.glow.is_finite());
            assert!(f.x >= tiny.min_x && f.x <= tiny.max_x() && f.y >= tiny.min_y && f.y <= tiny.max_y());
        }
    }

    // The display changes under them. A fly left outside is put inside the new one while it is
    // dark; no fly jumps while it glows. Within ten seconds they are all there.
    let mut s = settled(14, 101);
    let moved = Rect::new(2000.0, -400.0, 1000.0, 700.0);
    let mut last: HashMap<u32, Firefly> = s.flies().iter().map(|f| (f.id, *f)).collect();
    for _ in 0..10 * 60 {
        s.step(DT, moved);
        for f in s.flies() {
            let was = last[&f.id];
            if f.glow > 0.0 {
                assert!((f.x - was.x).hypot(f.y - was.y) / DT < 31.0, "a glowing fly jumped to the new display");
            }
            last.insert(f.id, *f);
        }
    }
    assert_eq!(s.count(), 14);
    assert!(s.flies().iter().all(|f| moved.contains(f.x, f.y)));
}
