//! Every season's string under the menu bar: each looks different, and all of them do the same
//! things, because they share one base (`Garland` and `hang`).

use std::collections::BTreeSet;

use winter_core::*;
use winter_festive::*;
use winter_render::{RecordingSink, Sprite};

/// One display in `season`, its string on or off
struct Scene {
    surfaces: SurfaceManager,
    wind: WindField,
    settings: AppSettings,
    art: FestiveArt,
}

impl Scene {
    fn new(season: Season, on: bool) -> Self {
        let displays = [DisplayInfo::new(1, Rect::new(0.0, 0.0, 1440.0, 900.0))];
        let mut sink = RecordingSink::default();
        // What the app hands over: any colour mode but Off means the string is on
        let lights = if on { LightMode::Warm } else { LightMode::Off };
        Scene {
            surfaces: SurfaceManager::new(&displays, 7),
            wind: WindField::new(1440.0, 900.0, 7),
            settings: AppSettings { season, lights, ..AppSettings::default() },
            art: FestiveArt::register(&mut sink),
        }
    }

    fn draw(&self, time: f64, status: StatusGlow, alert_age: f64) -> Vec<Sprite> {
        let view = DisplayView {
            display_id: 1,
            display: Rect::new(0.0, 0.0, 1440.0, 900.0),
            top_inset: 24.0,
            time,
            settings: &self.settings,
            surfaces: &self.surfaces,
            wind: &self.wind,
            status,
            alert_age,
        };
        let mut sink = RecordingSink::default();
        self.art.draw_lights(&mut sink, &view);
        sink.sprites
    }

    /// The texture of this season's ornament
    fn ornament(&self) -> u16 {
        let g = self.art.garland;
        match self.settings.season {
            Season::None | Season::Winter => self.art.bulb,
            Season::Autumn => g.leaf,
            Season::Spring => g.blossom,
            Season::Summer => g.lantern,
            Season::Rain => g.drop,
            Season::Confetti => g.flag,
            Season::Halloween => g.pumpkin,
            Season::Valentines => g.heart,
            Season::NewYear => g.star,
        }
    }

    fn ornaments(&self, time: f64, status: StatusGlow, alert_age: f64) -> Vec<Sprite> {
        let tex = self.ornament();
        self.draw(time, status, alert_age).into_iter().filter(|s| s.tex == tex).collect()
    }
}

fn colours(sprites: &[Sprite]) -> BTreeSet<[u8; 3]> {
    sprites.iter().map(|s| [s.rgba[0], s.rgba[1], s.rgba[2]]).collect()
}

/// What a white ornament tinted with colour `c` looks like
fn tinted(c: [f64; 3]) -> [u8; 3] {
    c.map(|v| ((0.15 + 0.85 * v) * 255.0 + 0.5) as u8)
}

const AMBER: [f64; 3] = [1.0, 0.62, 0.1];
const SKY: [f64; 3] = [0.25, 0.6, 1.0];
const RED: [f64; 3] = [1.0, 0.16, 0.12];
const HAPPY: [[f64; 3]; 2] = [[0.3, 0.9, 0.42], [1.0, 0.8, 0.3]];

fn seasons_with_a_string() -> impl Iterator<Item = Season> {
    Season::ALL.into_iter().filter(|s| *s != Season::None)
}

#[test]
fn every_season_has_a_string_of_its_own() {
    let names: Vec<&str> = seasons_with_a_string().map(|s| garland_for(s).name()).collect();
    let distinct: BTreeSet<&str> = names.iter().copied().collect();
    assert_eq!(distinct.len(), 9, "{names:?}");
    assert_eq!(garland_for(Season::Winter).name(), "Christmas Lights");
    // With no season the status still shows on the Christmas lights
    assert_eq!(garland_for(Season::None).name(), "Christmas Lights");
}

#[test]
fn each_string_hangs_its_own_ornament_and_no_other() {
    let mut seen = BTreeSet::new();
    for season in seasons_with_a_string() {
        let scene = Scene::new(season, true);
        let own = scene.ornament();
        assert!(seen.insert(own), "{season:?} shares its ornament");
        let all = scene.draw(2.0, StatusGlow::None, f64::INFINITY);
        let count = all.iter().filter(|s| s.tex == own).count();
        assert!(count >= 15, "{season:?} hangs {count} ornaments");
        if season != Season::Winter {
            assert!(all.iter().all(|s| s.tex != scene.art.bulb), "{season:?} still hangs bulbs");
        }
        // Each ornament has more than one colour along the string (winter's warm white is one)
        if season != Season::Winter {
            assert!(colours(&scene.ornaments(2.0, StatusGlow::None, f64::INFINITY)).len() >= 3, "{season:?}");
        }
        // Everything stays inside the band the app draws the strings in: 72 pt under the menu bar
        for s in &all {
            if s.tex != scene.art.light_glow {
                assert!(s.y > 900.0 - 24.0 - 60.0 && s.y < 900.0 - 20.0, "{season:?}: a sprite at y {}", s.y);
            }
        }
    }
}

#[test]
fn every_string_shows_claude_status_the_same_way() {
    for season in seasons_with_a_string() {
        let scene = Scene::new(season, true);
        let rest = colours(&scene.ornaments(2.0, StatusGlow::None, f64::INFINITY));
        // A waiting permission: every ornament amber. A question: blue. An error: red.
        for (status, colour) in [(StatusGlow::Waiting, AMBER), (StatusGlow::Input, SKY), (StatusGlow::Error { since: 1.0 }, RED)] {
            let now = colours(&scene.ornaments(2.0, status, f64::INFINITY));
            assert_eq!(now.into_iter().collect::<Vec<_>>(), [tinted(colour)], "{season:?} {status:?}");
        }
        // Finished, and finished but unread: green and gold in turn
        let happy: BTreeSet<[u8; 3]> = HAPPY.map(tinted).into_iter().collect();
        assert_eq!(colours(&scene.ornaments(2.0, StatusGlow::Done { since: 1.0 }, f64::INFINITY)), happy, "{season:?}");
        assert_eq!(colours(&scene.ornaments(2.0, StatusGlow::Unread, f64::INFINITY)), happy, "{season:?}");
        // A finished session fades back to the string's own colours
        assert_eq!(colours(&scene.ornaments(1.0 + DONE_BLINK + 0.1, StatusGlow::Done { since: 1.0 }, f64::INFINITY)), rest, "{season:?}");
        // A session at work changes nothing
        assert_eq!(colours(&scene.ornaments(2.0, StatusGlow::Working, f64::INFINITY)), rest, "{season:?}");
    }
}

#[test]
fn a_new_card_makes_every_string_flicker_between_two_colours() {
    for season in seasons_with_a_string() {
        let scene = Scene::new(season, true);
        let now = scene.ornaments(2.0, StatusGlow::Waiting, 0.5);
        let two: BTreeSet<[u8; 3]> = [AMBER, [1.0, 0.72, 0.38]].map(tinted).into_iter().collect();
        assert_eq!(colours(&now), two, "{season:?}");
        // Fully bright while it flickers
        assert!(now.iter().all(|s| s.rgba[3] == 255), "{season:?}");
        // Neighbours swap colours a quarter of a second later
        let later = scene.ornaments(2.25, StatusGlow::Waiting, 0.75);
        assert_ne!(now[0].rgba, later[0].rgba, "{season:?}");
        // Five seconds on, the flicker is over and the waiting amber is back
        let after = colours(&scene.ornaments(7.0, StatusGlow::Waiting, 5.5));
        assert_eq!(after.into_iter().collect::<Vec<_>>(), [tinted(AMBER)], "{season:?}");
    }
}

#[test]
fn a_string_that_is_off_shows_a_short_piece_only_while_claude_has_news() {
    for season in seasons_with_a_string() {
        let scene = Scene::new(season, false);
        assert!(scene.draw(2.0, StatusGlow::None, f64::INFINITY).is_empty(), "{season:?}");
        assert!(scene.draw(2.0, StatusGlow::Working, f64::INFINITY).is_empty(), "{season:?}");
        let short = scene.ornaments(2.0, StatusGlow::Waiting, f64::INFINITY);
        assert!(!short.is_empty(), "{season:?}");
        let (lo, hi) = short.iter().fold((f32::MAX, f32::MIN), |(lo, hi), s| (lo.min(s.x), hi.max(s.x)));
        assert!(lo > 720.0 - 170.0 && hi < 720.0 + 170.0, "{season:?}: {lo} to {hi}");
        assert_eq!(colours(&short).into_iter().collect::<Vec<_>>(), [tinted(AMBER)], "{season:?}");
    }
}

#[test]
fn things_that_give_no_light_glow_only_when_claude_has_news() {
    for season in [Season::Autumn, Season::Confetti] {
        let scene = Scene::new(season, true);
        let glows = |status| scene.draw(2.0, status, f64::INFINITY).iter().filter(|s| s.tex == scene.art.light_glow).count();
        assert_eq!(glows(StatusGlow::None), 0, "{season:?}");
        assert!(glows(StatusGlow::Waiting) > 20, "{season:?}");
    }
    // Lamps glow all the time
    for season in [Season::Winter, Season::Summer, Season::Halloween, Season::NewYear] {
        let scene = Scene::new(season, true);
        let n = scene.draw(2.0, StatusGlow::None, f64::INFINITY).iter().filter(|s| s.tex == scene.art.light_glow).count();
        assert!(n > 20, "{season:?}");
    }
}

#[test]
fn ornaments_swing_only_while_claude_wants_attention() {
    // A leaf's angle at rest comes from the wind and its own tilt; a new card adds a hard swing
    let scene = Scene::new(Season::Autumn, true);
    let rest = scene.ornaments(2.0, StatusGlow::None, f64::INFINITY);
    let alert = scene.ornaments(2.0, StatusGlow::Waiting, 0.2);
    assert_eq!(rest.len(), alert.len());
    let moved = rest.iter().zip(&alert).filter(|(a, b)| (a.rot - b.rot).abs() > 0.05).count();
    assert!(moved * 2 > rest.len(), "{moved} of {} leaves swing", rest.len());
}
