//! Fireflies as sprites (`push_fireflies`): dark flies push nothing, glowing ones push a wide patch
//! and a small one whose strength follows `glow`, and nothing outside the view is pushed.

use winter_core::{Firefly, FireflySystem, Rect};
use winter_render::looks::{FireflyLook, GlowPart};
use winter_render::particles::push_fireflies;
use winter_render::{layer, RecordingSink, Sprite, SpriteBatch, NO_SLOT};

const VIEW: Rect = Rect::new(100.0, 50.0, 400.0, 300.0);
const SLOT: u16 = 77;

fn look() -> FireflyLook {
    FireflyLook {
        glow: SLOT,
        swell: 0.0,
        dark_glow: GlowPart { scale: 6.0, rgba: [216, 255, 106, 200] },
        dark_core: GlowPart { scale: 2.0, rgba: [250, 255, 210, 240] },
        light_halo: GlowPart { scale: 5.0, rgba: [255, 220, 60, 160] },
        light_body: GlowPart { scale: 1.5, rgba: [110, 96, 20, 240] },
    }
}

fn fly(x: f64, y: f64, glow: f64) -> Firefly {
    Firefly { x, y, size: 2.0, glow, near: false, id: 0 }
}

fn pushed(flies: &[Firefly], look: &FireflyLook, light: bool) -> Vec<Sprite> {
    let mut s = RecordingSink::default();
    push_fireflies(&mut s, flies, VIEW, look, light);
    s.sprites
}

#[test]
fn dark_flies_push_nothing() {
    let flies = [fly(200.0, 200.0, 0.0), fly(210.0, 200.0, 0.001), fly(220.0, 200.0, -0.5), fly(230.0, 200.0, f64::NAN)];
    assert!(pushed(&flies, &look(), false).is_empty());
    assert!(pushed(&flies, &look(), true).is_empty());
    assert!(pushed(&[], &look(), false).is_empty());
}

#[test]
fn a_glowing_fly_on_a_dark_desktop_is_a_wide_glow_then_a_hot_middle() {
    let s = pushed(&[fly(200.0, 180.0, 1.0)], &look(), false);
    assert_eq!(s.len(), 2);
    let (glow, core) = (s[0], s[1]);
    for p in [glow, core] {
        assert_eq!((p.x, p.y, p.rot, p.tex), (200.0, 180.0, 0.0, SLOT));
        assert_eq!(p._pad, 0, "blended normally: added light never reaches the screen");
        assert_eq!(p.layer, layer::FAR_FLAKES);
        assert_eq!(p.w, p.h, "round");
    }
    assert_eq!(glow.w, 24.0, "size 2 * 2 * scale 6");
    assert_eq!(core.w, 8.0, "size 2 * 2 * scale 2");
    assert_eq!(glow.rgba, [216, 255, 106, 200]);
    assert_eq!(core.rgba, [250, 255, 210, 240]);
}

#[test]
fn on_a_light_desktop_it_is_a_halo_and_a_darker_body_drawn_normally() {
    let s = pushed(&[fly(200.0, 180.0, 1.0)], &look(), true);
    assert_eq!(s.len(), 2);
    let (halo, body) = (s[0], s[1]);
    assert_eq!((halo._pad, body._pad), (0, 0), "not added light");
    assert_eq!((halo.w, body.w), (20.0, 6.0));
    assert_eq!(halo.rgba, [255, 220, 60, 160]);
    assert_eq!(body.rgba, [110, 96, 20, 240]);
    // The body is darker than the halo around it
    let sum = |c: [u8; 4]| c[0] as u32 + c[1] as u32 + c[2] as u32;
    assert!(sum(body.rgba) < sum(halo.rgba));
}

#[test]
fn brightness_follows_glow() {
    for light in [false, true] {
        let mut last = [0u8; 2];
        for k in 1..=20 {
            let g = k as f64 / 20.0;
            let s = pushed(&[fly(200.0, 180.0, g)], &look(), light);
            assert_eq!(s.len(), 2, "glow {g}");
            let full = if light { [160.0, 240.0] } else { [200.0, 240.0] };
            for i in 0..2 {
                assert_eq!(s[i].rgba[3], (full[i] * g + 0.5) as u8, "glow {g}");
                assert!(s[i].rgba[3] > last[i], "brighter with more glow");
                last[i] = s[i].rgba[3];
            }
            // The colour itself does not change, only its strength
            assert_eq!(&s[0].rgba[..3], if light { &[255, 220, 60] } else { &[216, 255, 106] });
        }
    }
    // More than full counts as full
    let s = pushed(&[fly(200.0, 180.0, 3.0)], &look(), false);
    assert_eq!((s[0].rgba[3], s[0].w), (200, 24.0));
    // So faint that a patch would add nothing: that patch is left out
    let faint = FireflyLook { dark_glow: GlowPart { scale: 6.0, rgba: [216, 255, 106, 20] }, ..look() };
    let s = pushed(&[fly(200.0, 180.0, 0.01)], &faint, false);
    assert_eq!(s.len(), 1);
    assert_eq!(s[0].w, 8.0, "only the middle is left");
}

#[test]
fn swell_makes_a_fly_grow_as_it_brightens() {
    let swelling = FireflyLook { swell: 0.4, ..look() };
    let dim = pushed(&[fly(200.0, 180.0, 0.25)], &swelling, false);
    let half = pushed(&[fly(200.0, 180.0, 0.5)], &swelling, false);
    let full = pushed(&[fly(200.0, 180.0, 1.0)], &swelling, false);
    assert_eq!(full[0].w, 24.0);
    assert!((half[0].w - 24.0 * 0.8).abs() < 1e-4, "{}", half[0].w);
    assert!((dim[0].w - 24.0 * 0.7).abs() < 1e-4, "{}", dim[0].w);
    assert!((dim[1].w - 8.0 * 0.7).abs() < 1e-4, "the middle grows with it");
    // A swell outside 0...1 is cut to that range
    let wild = FireflyLook { swell: 9.0, ..look() };
    assert!((pushed(&[fly(200.0, 180.0, 0.5)], &wild, false)[0].w - 12.0).abs() < 1e-4);
}

#[test]
fn near_flies_are_bigger_and_go_on_the_front_layer() {
    let near = Firefly { size: 3.0, near: true, ..fly(200.0, 180.0, 1.0) };
    let s = pushed(&[fly(150.0, 180.0, 1.0), near], &look(), false);
    assert_eq!(s.len(), 4);
    assert_eq!(s.iter().map(|p| p.layer).collect::<Vec<_>>(), [layer::FAR_FLAKES, layer::FAR_FLAKES, layer::NEAR_FLAKES, layer::NEAR_FLAKES]);
    assert_eq!((s[2].w, s[3].w), (36.0, 12.0));
    assert_eq!(s[2].x, 200.0);
}

#[test]
fn nothing_outside_the_view_is_pushed() {
    // The glow of a size-2 fly reaches 12 points from its middle
    let inside = [
        fly(100.0 - 11.0, 200.0, 1.0), // its glow reaches over the left edge
        fly(500.0 + 11.0, 200.0, 1.0),
        fly(300.0, 50.0 - 11.0, 1.0),
        fly(300.0, 350.0 + 11.0, 1.0),
        fly(300.0, 200.0, 1.0),
    ];
    let outside = [
        fly(100.0 - 13.0, 200.0, 1.0),
        fly(500.0 + 13.0, 200.0, 1.0),
        fly(300.0, 50.0 - 13.0, 1.0),
        fly(300.0, 350.0 + 13.0, 1.0),
        fly(-4000.0, 9000.0, 1.0),
        fly(0.0, 0.0, 1.0), // on another display, left of and below this one
    ];
    assert_eq!(pushed(&inside, &look(), false).len(), 10);
    assert!(pushed(&outside, &look(), false).is_empty());
    assert!(pushed(&outside, &look(), true).is_empty());
    // Mixed: only the ones inside come through, in order
    let mixed = [outside[0], inside[4], outside[5], inside[0]];
    let s = pushed(&mixed, &look(), false);
    assert_eq!(s.iter().map(|p| p.x).collect::<Vec<_>>(), [300.0, 300.0, 89.0, 89.0]);
    // The wide patch decides: on a light desktop the halo is 10 points to each side
    assert_eq!(pushed(&[fly(100.0 - 11.0, 200.0, 1.0)], &look(), true).len(), 0);
    assert_eq!(pushed(&[fly(100.0 - 9.0, 200.0, 1.0)], &look(), true).len(), 2);
}

#[test]
fn a_running_system_pushes_two_sprites_for_each_fly_that_glows_and_none_for_the_dark() {
    let screen = Rect::new(0.0, 0.0, 1440.0, 900.0);
    let mut flies = FireflySystem::new(48, 3);
    flies.set_target(14);
    let mut batch = SpriteBatch::with_capacity(64);
    let (mut most, mut frames_lit) = (0, 0);
    for _ in 0..60 * 60 {
        flies.step(1.0 / 60.0, screen);
        batch.clear();
        push_fireflies(&mut batch, flies.flies(), screen, &look(), false);
        let lit = flies.flies().iter().filter(|f| f.glow > 0.002).count();
        // A patch whose strength rounds to nothing is left out, so a fly just lighting up can be one sprite or none
        assert!(batch.len() <= lit * 2);
        let clearly = flies.flies().iter().filter(|f| f.glow > 0.02).count();
        assert!(batch.len() >= clearly * 2);
        most = most.max(batch.len());
        frames_lit += (!batch.is_empty()) as u32;
    }
    assert!((6..=22).contains(&most), "{most} sprites at the busiest moment");
    assert!(frames_lit > 1800, "something glows most of the time");
}

#[test]
fn a_look_whose_picture_did_not_fit_draws_nothing() {
    let none = FireflyLook { glow: NO_SLOT, ..look() };
    let mut batch = SpriteBatch::with_capacity(8);
    push_fireflies(&mut batch, &[fly(200.0, 180.0, 1.0)], VIEW, &none, false);
    assert!(batch.is_empty());
}
