//! Summer: nothing falls and nothing piles, fireflies are on, and the firefly look puts one small
//! soft round picture into the atlas, once.

use winter_core::Season;
use winter_render::{builtin, RecordingSink, Sprite, SpriteSink};
// The summer file is built into this test as it stands: the crate does not hand `firefly_look` on
// to the outside yet. Once it does, call `winter_seasons::firefly_look` and drop these three lines.
use winter_seasons::SeasonSpec;
#[path = "../src/summer.rs"]
mod summer;

#[test]
fn summer_drops_nothing_piles_nothing_and_has_fireflies() {
    // The spec the crate hands out is the one in the summer file
    let spec = winter_seasons::spec(Season::Summer);
    assert_eq!(spec.season, Season::Summer);
    assert!(spec.fall.is_none() && spec.weather.is_none());
    assert_eq!(spec.pile_height, 0.0);
    assert!(spec.fireflies);
    let own = &summer::SPEC;
    assert_eq!((own.season, own.fall.is_none(), own.weather.is_none(), own.pile_height, own.fireflies), (Season::Summer, true, true, 0.0, true));
    assert_eq!(own.lights, spec.lights);
    // No other season has them
    for s in Season::ALL {
        assert_eq!(winter_seasons::spec(s).fireflies, s == Season::Summer, "{s:?}");
    }
}

#[test]
fn summer_has_no_falling_pieces_and_asking_puts_nothing_in_the_atlas() {
    let mut sink = RecordingSink::default();
    assert!(winter_seasons::look(Season::Summer, &mut sink).is_none());
    assert!(summer::look(&mut sink).is_none());
    assert!(sink.slots.is_empty() && sink.sprites.is_empty());
}

#[test]
fn the_firefly_look_gives_the_same_slot_when_called_twice() {
    let mut sink = RecordingSink::default();
    let first = summer::firefly_look(&mut sink);
    let second = summer::firefly_look(&mut sink);
    assert_eq!(first, second);
    assert_eq!(first.glow, builtin::COUNT, "the first slot after the built-in pictures");
    assert_eq!(sink.slots, [("summer.glow".to_string(), 24, 24)], "one picture of 24 x 24, added once");
    assert!(sink.sprites.is_empty(), "making the look draws nothing");
}

/// Keeps the picture a look registers, to look at its pixels
#[derive(Default)]
struct Keep {
    pictures: Vec<(String, u32, u32, Vec<u8>)>,
}

impl SpriteSink for Keep {
    fn push(&mut self, _s: Sprite) {}
    fn atlas_slot(&mut self, key: &str, w: u32, h: u32, rgba: &[u8]) -> u16 {
        self.pictures.push((key.to_string(), w, h, rgba.to_vec()));
        builtin::COUNT
    }
}

#[test]
fn the_glow_picture_is_small_round_and_soft() {
    let mut sink = Keep::default();
    summer::firefly_look(&mut sink);
    let (key, w, h, px) = &sink.pictures[0];
    assert_eq!((key.as_str(), *w, *h), ("summer.glow", summer::GLOW_SIDE, summer::GLOW_SIDE));
    assert_eq!(w * h, 576, "pixels added to the atlas");
    assert_eq!(px.len(), 576 * 4);
    let n = *w as usize;
    let at = |col: usize, row: usize| -> [u8; 4] { px[(row * n + col) * 4..][..4].try_into().unwrap() };
    for row in 0..n {
        for col in 0..n {
            let p = at(col, row);
            // White light with its strength as alpha (premultiplied), the same in all four numbers
            assert_eq!(p, [p[3]; 4]);
            // Round: the same picture mirrored and turned
            assert_eq!(p, at(n - 1 - col, row));
            assert_eq!(p, at(col, n - 1 - row));
            assert_eq!(p, at(row, col));
            // Nothing outside the circle that touches the sides, and next to nothing at its rim
            let d = (col as f32 + 0.5 - 12.0).hypot(row as f32 + 0.5 - 12.0);
            if d >= 12.0 {
                assert_eq!(p[3], 0, "({col}, {row})");
            } else if d > 10.5 {
                assert!(p[3] <= 2, "({col}, {row}) is {} near the rim", p[3]);
            }
        }
    }
    // Strongest in the middle and falling steadily outward along a row through the middle
    let row: Vec<u8> = (12..24).map(|col| at(col, 12)[3]).collect();
    assert!(row[0] > 240, "the middle is nearly full strength: {}", row[0]);
    assert!(row.windows(2).all(|p| p[1] <= p[0]), "{row:?}");
    // Soft: no step between neighbours bigger than about a fifth of full strength
    assert!(row.windows(2).all(|p| p[0] - p[1] < 56), "{row:?}");
    assert_eq!(*row.last().unwrap(), 0);
}

#[test]
fn the_look_is_warm_green_light_on_dark_and_a_dark_body_in_a_yellow_halo_on_light() {
    let look = summer::firefly_look(&mut RecordingSink::default());
    // Dark desktop: yellow-green glow (more green than red, little blue), and a paler, stronger middle
    let [r, g, b, a] = look.dark_glow.rgba;
    assert!(g > r && r > b && r > 180 && b < 140 && a > 0, "{:?}", look.dark_glow.rgba);
    let core = look.dark_core.rgba;
    assert!(core[0] >= r && core[2] > b && core[3] >= a, "{core:?}");
    assert!(look.dark_core.scale < look.dark_glow.scale);
    // Light desktop: a yellow halo and, in it, a smaller and much darker olive-amber body
    let halo = look.light_halo.rgba;
    let body = look.light_body.rgba;
    assert!(halo[0] > 220 && halo[1] > 170 && halo[2] < 120, "{halo:?}");
    assert!(body[0] < 150 && body[1] < 140 && body[2] < 60 && body[0] >= body[1] && body[1] > body[2], "{body:?}");
    assert!(body[3] > halo[3] / 2 && look.light_body.scale < look.light_halo.scale);
    assert!((0.0..=1.0).contains(&look.swell));
}
