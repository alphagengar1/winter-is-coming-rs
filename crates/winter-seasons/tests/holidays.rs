//! Halloween, Valentine's Day and New Year, run through the real engine: each look matches its
//! numbers, pieces fall and the count settles, piles stay under their limit, and asking twice adds
//! nothing. The world and the shared checks are in `common`.
//!
//! `WINTER_SEASON_SHEET=<folder> cargo test -p winter-seasons --test holidays sheet` writes each
//! holiday's pictures in its pile colours, for looking at.
mod common;
use common::*;

use winter_core::*;
use winter_render::RecordingSink;

const HOLIDAYS: [Season; 3] = [Season::Halloween, Season::Valentines, Season::NewYear];

fn spec(s: Season) -> &'static winter_seasons::SeasonSpec {
    winter_seasons::spec(s)
}

/// Each holiday is built on a finished season and moves as it does
fn base(s: Season) -> Season {
    match s {
        Season::Halloween => Season::Autumn,
        Season::Valentines => Season::Spring,
        _ => Season::Confetti,
    }
}

#[test]
fn the_numbers_follow_the_season_each_is_built_on() {
    for (s, lights, kinds) in
        [(Season::Halloween, LightMode::Harvest, 4), (Season::Valentines, LightMode::Hearts, 3), (Season::NewYear, LightMode::Gala, 4)]
    {
        let (mine, theirs) = (spec(s), spec(base(s)));
        let fall = mine.fall.expect("something falls");
        assert_eq!((fall.landing, fall.pieces.len(), mine.lights), (Landing::Pile, kinds, lights), "{s:?}");
        assert_eq!((mine.weather, mine.pile_height), (theirs.weather, theirs.pile_height), "{s:?}");
        // The shared pieces move exactly as in the finished season
        for (k, p) in fall.pieces.iter().enumerate() {
            if let Some(q) = theirs.fall.unwrap().pieces.get(k).filter(|_| !(s == Season::Valentines && k == 2)) {
                assert_eq!((p.radius, p.terminal, p.sway, p.sway_freq, p.lift, p.spin), (q.radius, q.terminal, q.sway, q.sway_freq, q.lift, q.spin), "{s:?} piece {k}");
            }
        }
    }
    // New Year: streamers are the most common piece
    let ny = spec(Season::NewYear).fall.unwrap().pieces;
    assert!(ny.iter().take(3).all(|p| p.weight < ny[3].weight));
}

#[test]
fn every_kind_picture_and_colour_is_one_the_look_has() {
    for s in HOLIDAYS {
        let mut sink = RecordingSink::default();
        let look = winter_seasons::look(s, &mut sink).expect("a look");
        check_look(spec(s), &look, &sink);
        let mut w = World::new(s, 21);
        w.populate();
        let mut kinds = [0u32; 4];
        for _ in 0..40 {
            w.run(1.0);
            check_pieces_in_the_air(&w, &look);
            for f in w.flakes.flakes() {
                kinds[f.kind as usize] += 1;
            }
        }
        for kind in 0..spec(s).fall.unwrap().pieces.len() {
            assert!(kinds[kind] > 0, "{s:?}: piece {kind} never fell");
            let drawn = &look.pieces[kind];
            for (d, l) in drawn.dark.iter().zip(&drawn.light).take(drawn.tints as usize) {
                let sum = |c: &[u8; 3]| c.iter().map(|v| *v as u32).sum::<u32>();
                assert!(sum(l) < sum(d), "{s:?}: over a light desktop the colour is deeper: {d:?} and {l:?}");
            }
        }
        match s {
            // The bat is rare and beats its wings; leaves are warm (red over blue) except a purple or two
            Season::Halloween => {
                assert!(kinds[3] * 6 < kinds[0] + kinds[1] + kinds[2], "bats {kinds:?}");
                assert!(look.pieces[3].flip > 0.0);
            }
            // Hearts never turn over, and every colour is red or pink
            Season::Valentines => {
                assert_eq!(look.pieces[2].flip, 0.0);
                for p in &look.pieces[..3] {
                    for c in p.dark.iter().chain(&p.light).take(p.tints as usize) {
                        assert!(c[0] > c[1] && c[0] > c[2], "not red or pink: {c:?}");
                    }
                }
            }
            // Gold, silver, white, champagne: never more blue than red by much
            _ => {
                for c in look.pieces[0].dark.iter().take(6) {
                    assert!(c[2] as i32 <= c[0] as i32 + 24, "not gold or silver: {c:?}");
                }
            }
        }
    }
}

#[test]
fn pieces_fall_and_the_count_settles() {
    for s in HOLIDAYS {
        let mut w = World::open_sky(s, 3);
        w.run(40.0);
        let (mut count, mut target, mut steps) = (0.0, 0.0, 0.0);
        w.run_each(300.0, |w| {
            count += w.flakes.count() as f64;
            target += w.target();
            steps += 1.0;
        });
        let (count, target) = (count / steps, target / steps);
        println!("{s:?}: in the air {count:.0}, wanted {target:.0}");
        assert!(target > 50.0 && (count - target).abs() < 0.2 * target, "{s:?}: {count:.0} in the air, wanted {target:.0}");
    }
}

#[test]
fn piles_grow_and_stop_at_the_limit() {
    for s in HOLIDAYS {
        let mut w = World::new(s, 13);
        w.populate();
        w.tune(SeasonTuning { amount: 2.0, ..SeasonTuning::default() });
        w.run(1500.0);
        let top = tallest(w.window());
        let limit = SurfaceManager::WINDOW_PILE_MAX * spec(s).pile_height;
        assert!(top <= limit + 1e-9 && top > 0.5 * limit, "{s:?}: window pile {top:.2} of {limit:.2}");
    }
}

#[test]
fn asking_for_the_look_twice_registers_the_same_slots() {
    for s in HOLIDAYS {
        let mut sink = RecordingSink::default();
        let first = winter_seasons::look(s, &mut sink).unwrap();
        let slots = sink.slots.clone();
        assert_eq!(first, winter_seasons::look(s, &mut sink).unwrap());
        assert_eq!(sink.slots, slots, "{s:?}: the second call added pictures");
        // After the season it is built on has shown, the holiday shares its pictures
        let mut sink = RecordingSink::default();
        winter_seasons::look(base(s), &mut sink).unwrap();
        let before = sink.slots.len();
        winter_seasons::look(s, &mut sink).unwrap();
        let own: u32 = sink.slots[before..].iter().map(|(_, w, h)| w * h).sum();
        assert!(own <= 600, "{s:?} adds {own} pixels of its own");
    }
}

/// For looking at: `WINTER_SEASON_SHEET=<folder>` writes each holiday's pictures in its pile colours
#[test]
fn sheet_of_the_pictures() {
    let Some(dir) = std::env::var_os("WINTER_SEASON_SHEET") else { return };
    let dir = std::path::PathBuf::from(dir);
    for (s, name) in [(Season::Halloween, "halloween"), (Season::Valentines, "valentines"), (Season::NewYear, "new-year")] {
        let mut keep = KeepingSink::default();
        let look = winter_seasons::look(s, &mut keep).unwrap();
        let last = look.pieces[look.pieces.len() - 1];
        let pile = look.pile.unwrap();
        let dark: Vec<[u8; 3]> = pile.dark[..pile.tints as usize].iter().chain(&last.dark[..last.tints as usize]).copied().collect();
        let light: Vec<[u8; 3]> = pile.light[..pile.tints as usize].iter().chain(&last.light[..last.tints as usize]).copied().collect();
        sheet(&dir, &format!("{name}-dark"), &keep, &dark, [24, 27, 36]);
        sheet(&dir, &format!("{name}-light"), &keep, &light, [226, 230, 236]);
    }
}
