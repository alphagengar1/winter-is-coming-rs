//! The colours of the string of lights: winter's own choices drawn as they always were, and the
//! colours that go with the other seasons.

use std::collections::BTreeSet;

use winter_core::*;
use winter_festive::*;
use winter_render::{RecordingSink, Sprite};

/// One display with the lights on in `mode`, drawn at `time`
struct Strand {
    surfaces: SurfaceManager,
    wind: WindField,
    settings: AppSettings,
    art: FestiveArt,
}

impl Strand {
    fn new(mode: LightMode) -> Self {
        let displays = [DisplayInfo::new(1, Rect::new(0.0, 0.0, 1440.0, 900.0))];
        let mut sink = RecordingSink::default();
        Strand {
            surfaces: SurfaceManager::new(&displays, 7),
            wind: WindField::new(1440.0, 900.0, 7),
            settings: AppSettings { lights: mode, ..AppSettings::default() },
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

    /// The bulbs' colours, left to right, without their brightness
    fn bulbs(&self, time: f64, status: StatusGlow) -> Vec<[u8; 3]> {
        let all = self.draw(time, status, f64::INFINITY);
        all.iter().filter(|s| s.tex == self.art.bulb).map(|s| [s.rgba[0], s.rgba[1], s.rgba[2]]).collect()
    }
}

/// FNV-1a over every number of every sprite
fn fingerprint(sprites: &[Sprite]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    let mut eat = |bytes: &[u8]| {
        for b in bytes {
            h = (h ^ *b as u64).wrapping_mul(0x0000_0100_0000_01b3);
        }
    };
    for s in sprites {
        for v in [s.x, s.y, s.w, s.h, s.rot] {
            eat(&v.to_bits().to_le_bytes());
        }
        eat(&s.tex.to_le_bytes());
        eat(&[s.layer, s._pad]);
        eat(&s.rgba);
    }
    h
}

/// What a bulb of colour `c` (0...1) looks like: the art is white and takes 85% of the colour
fn bulb(c: [f64; 3]) -> [u8; 3] {
    c.map(|v| ((0.15 + 0.85 * v) * 255.0 + 0.5) as u8)
}

// Winter's own lights, pinned before the seasonal colours were added: every sprite of the strand
// (halos, wires, bulbs) at three moments. If you change the winter lights on purpose, re-pin.
// (Pinned on an Apple-silicon Mac; the test runs there only, as the app's pinned winter state does.)
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
const PINNED_WARM: u64 = 0x670c_d9a9_a901_7a55;
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
const PINNED_MULTI: u64 = 0xb0fc_331b_1dca_9581;
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
const PINNED_OFF_WAITING: u64 = 0x35cc_38a0_3a35_7fb7;

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
fn winter_fingerprint(mode: LightMode, status: StatusGlow) -> u64 {
    let strand = Strand::new(mode);
    let mut all = Vec::new();
    for time in [0.0, 3.7, 61.3] {
        all.extend(strand.draw(time, status, f64::INFINITY));
    }
    assert!(all.len() > 100, "{} sprites", all.len());
    fingerprint(&all)
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[test]
fn winter_lights_draw_exactly_as_before() {
    let now = [
        winter_fingerprint(LightMode::Warm, StatusGlow::None),
        winter_fingerprint(LightMode::Multi, StatusGlow::None),
        winter_fingerprint(LightMode::Off, StatusGlow::Waiting),
    ];
    assert_eq!(now, [PINNED_WARM, PINNED_MULTI, PINNED_OFF_WAITING], "now {:#018x}, {:#018x}, {:#018x}", now[0], now[1], now[2]);
    // Off with nothing to say draws nothing
    assert!(Strand::new(LightMode::Off).draw(1.0, StatusGlow::None, f64::INFINITY).is_empty());
}

#[test]
fn warm_is_one_colour_and_multi_is_the_five_it_always_had() {
    let warm: BTreeSet<[u8; 3]> = Strand::new(LightMode::Warm).bulbs(1.0, StatusGlow::None).into_iter().collect();
    assert_eq!(warm.into_iter().collect::<Vec<_>>(), [bulb([1.0, 0.84, 0.55])]);
    let multi = Strand::new(LightMode::Multi).bulbs(1.0, StatusGlow::None);
    let five = [[1.0, 0.25, 0.22], [0.25, 0.85, 0.35], [1.0, 0.78, 0.25], [0.3, 0.55, 1.0], [1.0, 0.45, 0.75]].map(bulb);
    assert!(multi.len() > 20);
    for (i, c) in multi.iter().enumerate() {
        assert_eq!(*c, five[i % 5], "bulb {i}");
    }
}

/// How many bulbs in a hundred are (roughly) the colour `is` describes, to the nearest whole number
fn share(bulbs: &[[u8; 3]], is: impl Fn(i32, i32, i32) -> bool) -> usize {
    let n = bulbs.iter().filter(|c| is(c[0] as i32, c[1] as i32, c[2] as i32)).count();
    (n * 100 + bulbs.len() / 2) / bulbs.len()
}

#[test]
fn harvest_is_pumpkin_purple_moss_and_amber() {
    let b = Strand::new(LightMode::Harvest).bulbs(1.0, StatusGlow::None);
    let orange = share(&b, |r, g, b| r > 230 && (100..160).contains(&g) && b < 80);
    let purple = share(&b, |r, g, b| b > 200 && b > r + 40 && r > g + 40);
    let green = share(&b, |r, g, b| g > r + 20 && g > b + 60);
    let amber = share(&b, |r, g, b| r > 230 && (170..215).contains(&g) && b < 110);
    assert!(orange >= 25 && purple >= 25 && green >= 10 && amber >= 10, "orange {orange}, purple {purple}, green {green}, amber {amber}");
    assert!(orange + purple + green + amber >= 98, "a bulb of some other colour: {b:?}");
    // No blue and no pink: those are winter's
    assert_eq!(share(&b, |r, g, b| b > r && b > g && r < 120), 0);
}

#[test]
fn hearts_is_pink_red_and_soft_white() {
    let b = Strand::new(LightMode::Hearts).bulbs(1.0, StatusGlow::None);
    let red = share(&b, |r, g, b| r > 230 && g < 90 && b < 100);
    let pink = share(&b, |r, g, b| r > 230 && (110..180).contains(&g) && b > g + 20);
    let white = share(&b, |r, g, b| r > 240 && g > 215 && b > 210);
    assert!(red >= 25 && pink >= 25 && white >= 25, "red {red}, pink {pink}, white {white}");
    assert!(red + pink + white >= 98, "a bulb of some other colour: {b:?}");
}

#[test]
fn gala_is_gold_and_warm_white_with_a_little_champagne() {
    let b = Strand::new(LightMode::Gala).bulbs(1.0, StatusGlow::None);
    let gold = share(&b, |r, g, b| r > 240 && (170..215).contains(&g) && b < 100);
    let white = share(&b, |r, g, b| r > 240 && g > 225 && b > 190);
    let champagne = share(&b, |r, g, b| r > 235 && (205..226).contains(&g) && (140..190).contains(&b));
    assert!(gold >= 35 && white >= 35, "gold {gold}, white {white}");
    assert!((5..25).contains(&champagne), "champagne is the odd one out: {champagne} in a hundred");
    assert!(gold + white + champagne >= 98, "a bulb of some other colour: {b:?}");
}

#[test]
fn blossom_is_soft_pink_white_pale_green_and_a_little_lilac() {
    let b = Strand::new(LightMode::Blossom).bulbs(1.0, StatusGlow::None);
    let pink = share(&b, |r, g, b| r > 240 && (160..200).contains(&g) && b > g && b < 235);
    let white = share(&b, |r, g, b| r > 240 && g > 235 && b > 230);
    let green = share(&b, |r, g, b| g > r + 30 && g > b + 30 && r > 150);
    let lilac = share(&b, |r, g, b| b > 240 && b > r + 20 && r > g + 15);
    assert!(pink >= 20 && white >= 20 && green >= 20, "pink {pink}, white {white}, green {green}");
    assert!((5..20).contains(&lilac), "only a little lilac: {lilac} in a hundred");
    assert!(pink + white + green + lilac >= 98, "a bulb of some other colour: {b:?}");
    // Soft: no bulb is a strong colour (every channel stays well above the floor)
    assert!(b.iter().all(|c| c.iter().all(|v| *v > 150)), "{b:?}");
}

#[test]
fn every_seasonal_palette_is_its_own_and_none_is_winters() {
    let multi: BTreeSet<[u8; 3]> = Strand::new(LightMode::Multi).bulbs(1.0, StatusGlow::None).into_iter().collect();
    let mut seen = Vec::new();
    for mode in LightMode::SEASONAL {
        let b = Strand::new(mode).bulbs(1.0, StatusGlow::None);
        // The same number of bulbs in the same places as winter's string
        assert_eq!(b.len(), Strand::new(LightMode::Multi).bulbs(1.0, StatusGlow::None).len(), "{mode:?}");
        let set: BTreeSet<[u8; 3]> = b.into_iter().collect();
        assert!((3..=4).contains(&set.len()), "{mode:?} has {} colours", set.len());
        assert_ne!(set, multi, "{mode:?} still draws winter's colours");
        assert!(!seen.contains(&set), "{mode:?} is the same as another season's");
        seen.push(set);
    }
}

#[test]
fn a_claude_status_replaces_any_palette() {
    let waiting = Strand::new(LightMode::Multi).bulbs(2.0, StatusGlow::Waiting);
    let colours: BTreeSet<&[u8; 3]> = waiting.iter().collect();
    assert_eq!(colours.len(), 1, "waiting is one colour");
    for mode in LightMode::SEASONAL {
        let strand = Strand::new(mode);
        assert_eq!(strand.bulbs(2.0, StatusGlow::Waiting), waiting, "{mode:?}: waiting");
        let with_multi = Strand::new(LightMode::Multi);
        for status in [StatusGlow::Input, StatusGlow::Unread, StatusGlow::Done { since: 1.0 }, StatusGlow::Error { since: 1.0 }] {
            assert_eq!(strand.bulbs(2.0, status), with_multi.bulbs(2.0, status), "{mode:?}: {status:?}");
        }
        // A card that just popped up flickers in the status colours, whatever the season
        let alert = |s: &Strand| fingerprint(&s.draw(2.0, StatusGlow::Input, 1.0));
        assert_eq!(alert(&strand), alert(&with_multi), "{mode:?}: alert");
        // Working shows the season's own colours
        assert_eq!(strand.bulbs(2.0, StatusGlow::Working), strand.bulbs(2.0, StatusGlow::None));
    }
}
