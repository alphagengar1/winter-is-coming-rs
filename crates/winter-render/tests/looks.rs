//! A season's pieces as sprites (`push_pieces`, `push_loose`), the block the pile shader is given,
//! and proof that the snow's own two functions still give what they gave before the seasons.

use std::f64::consts::PI;

use winter_core::{Flake, Grain, PowderSystem, Rect};
use winter_render::looks::PileUniforms;
use winter_render::particles::{push_flakes, push_loose, push_pieces, push_powder, SnowTint};
use winter_render::{builtin, flags, layer, PieceLook, PileLook, RecordingSink, SeasonLook, SlotRect, Sprite};

const VIEW: Rect = Rect::new(0.0, 0.0, 400.0, 300.0);

fn table(first: [u8; 3]) -> [[u8; 3]; 8] {
    std::array::from_fn(|i| [first[0], first[1].wrapping_add(i as u8 * 10), first[2]])
}

/// A plain look whose first picture is slot `first`: no flip, no align, 4 colours
fn piece_look(first: u16) -> PieceLook {
    PieceLook {
        first,
        variants: 3,
        scale: 1.5,
        aspect: 0.5,
        flip: 0.0,
        align: false,
        stretch: 0.0,
        additive: false,
        tints: 4,
        dark: table([200, 0, 50]),
        light: table([100, 0, 25]),
    }
}

/// Kinds 0...3 start at slots 100, 110, 120, 130; loose bits at 140; splashes at 150
fn season() -> SeasonLook {
    SeasonLook {
        pieces: [piece_look(100), piece_look(110), piece_look(120), piece_look(130)],
        shed: piece_look(140),
        splash: PieceLook { variants: 1, tints: 1, ..piece_look(150) },
        pile: None,
    }
}

fn flake(x: f64, y: f64) -> Flake {
    Flake { x, y, size: 3.0, alpha: 0.8, fade: 1.0, ..Default::default() }
}

fn pieces(flakes: &[Flake], look: &SeasonLook, light: bool) -> Vec<Sprite> {
    let mut s = RecordingSink::default();
    push_pieces(&mut s, flakes, VIEW, look, light);
    s.sprites
}

fn loose(grains: &[Grain], look: &SeasonLook, light: bool) -> Vec<Sprite> {
    let mut s = RecordingSink::default();
    push_loose(&mut s, grains, VIEW, look, light);
    s.sprites
}

fn close(a: f32, b: f64) -> bool {
    (a as f64 - b).abs() < 1e-4
}

// MARK: push_pieces

#[test]
fn piece_size_picture_and_colour_come_from_the_look() {
    let mut f = flake(50.0, 60.0);
    f.kind = 1;
    f.variant = 2;
    f.tint = 6; // 6 % 4 colours = colour 2
    f.rot = 0.7;
    f.fade = 0.5;
    let s = pieces(&[f], &season(), false);
    assert_eq!(s.len(), 1);
    let s = s[0];
    assert_eq!((s.x, s.y), (50.0, 60.0));
    assert_eq!(s.w, 9.0, "width = size * 2 * scale");
    assert_eq!(s.h, 4.5, "height = width * aspect");
    assert_eq!(s.rot, 0.7);
    assert_eq!(s.tex, 112, "kind 1 starts at 110, variant 2");
    assert_eq!(s.rgba, [200, 20, 50, 102], "dark colour 2, alpha = alpha * fade");
    assert_eq!(s._pad, 0);
    let light = pieces(&[f], &season(), true)[0];
    assert_eq!(light.rgba, [100, 20, 25, 102], "light colour 2");
}

#[test]
fn variants_and_kinds_past_the_end_use_the_last() {
    let mut f = flake(50.0, 60.0);
    f.kind = 9;
    f.variant = 200;
    assert_eq!(pieces(&[f], &season(), false)[0].tex, 132, "kind 3's last picture");
}

#[test]
fn flip_narrows_and_mirrors_but_never_to_nothing() {
    let mut look = season();
    look.pieces[0].flip = 2.0;
    let width = |phase: f64| {
        let mut f = flake(50.0, 60.0);
        f.phase = phase;
        let s = pieces(&[f], &look, false)[0];
        assert_eq!(s.h, 4.5, "the height does not change");
        s.w as f64
    };
    assert!(close(width(0.0) as f32, 9.0), "face on");
    assert!(close(width(PI / 6.0) as f32, 4.5), "cos(2 * 30 degrees) = one half");
    assert!(close(width(PI / 2.0) as f32, -9.0), "turned right over: mirrored");
    assert!(close(width(PI / 3.0) as f32, -4.5));
    // Edge on (cos = 0 at 45 degrees): a sliver, about 15% wide, mirrored on the far side
    let before = width(PI / 4.0 - 0.01);
    let after = width(PI / 4.0 + 0.01);
    assert!(close(before as f32, 9.0 * 0.15), "{before}");
    assert!(close(after as f32, -9.0 * 0.15), "{after}");
}

#[test]
fn align_points_the_picture_along_the_motion_and_stretches_it() {
    let mut look = season();
    look.pieces[0].align = true;
    look.pieces[0].stretch = 0.01;
    let sprite = |vx: f64, vy: f64| {
        let mut f = flake(50.0, 60.0);
        f.rot = 2.0; // ignored
        f.vx = vx;
        f.vy = vy;
        pieces(&[f], &look, false)[0]
    };
    // The picture's up axis after a turn of `rot` is (-sin rot, cos rot)
    let up = |s: Sprite| (-(s.rot as f64).sin(), (s.rot as f64).cos());
    for (vx, vy) in [(0.0, -300.0), (300.0, 0.0), (-120.0, -160.0), (50.0, 400.0)] {
        let s = sprite(vx, vy);
        let speed = f64::hypot(vx, vy);
        let (ux, uy) = up(s);
        assert!((ux - vx / speed).abs() < 1e-5 && (uy - vy / speed).abs() < 1e-5, "up {ux},{uy} for velocity {vx},{vy}");
        assert_eq!(s.w, 9.0);
        assert!(close(s.h, 4.5 + 0.01 * speed), "longer with speed: {}", s.h);
    }
    assert_eq!(sprite(0.0, 0.0).h, 4.5, "standing still: no stretch");
}

#[test]
fn layers_are_the_snows() {
    let fl: Vec<Flake> = (0..3)
        .map(|band| {
            let mut f = flake(50.0, 60.0);
            f.band = band;
            f
        })
        .collect();
    let s = pieces(&fl, &season(), false);
    assert_eq!(s.iter().map(|s| s.layer).collect::<Vec<_>>(), [layer::FAR_FLAKES, layer::FAR_FLAKES, layer::NEAR_FLAKES]);
}

#[test]
fn off_the_display_or_faded_out_is_skipped() {
    let inside = flake(398.0, 298.0);
    let outside = flake(420.0, 150.0);
    let just_reaching = flake(405.0, 150.0); // half its size (9 * 0.71) still reaches in
    let mut faded = flake(50.0, 50.0);
    faded.fade = 0.0;
    let s = pieces(&[inside, outside, just_reaching, faded], &season(), false);
    assert_eq!(s.iter().map(|s| s.x).collect::<Vec<_>>(), [398.0, 405.0]);

    // A long streak is culled by its length, not by its width
    let mut look = season();
    look.pieces[0].align = true;
    look.pieces[0].stretch = 0.1;
    let mut fast = flake(150.0, 330.0);
    fast.vy = -600.0;
    assert_eq!(pieces(&[fast], &look, false).len(), 1, "a 64 pt streak 30 pt above the display reaches in");
    assert_eq!(pieces(&[fast], &season(), false).len(), 0);
}

#[test]
fn additive_looks_set_the_flag() {
    let mut look = season();
    look.pieces[0].additive = true;
    assert_eq!(pieces(&[flake(50.0, 60.0)], &look, false)[0]._pad, flags::ADDITIVE);
}

// MARK: push_loose

/// Powder and fragments thrown off a pile, as the simulation makes them
fn thrown(n: usize) -> Vec<Grain> {
    let mut p = PowderSystem::new(2000, 9);
    for k in 0..n {
        p.burst(40.0 + k as f64 * 3.0, 100.0, 12.0, 40.0, 0.0, 30.0, 40.0, 1, 0.0);
    }
    p.grains().to_vec()
}

#[test]
fn bits_off_a_pile_use_the_shed_look_in_mixed_colours() {
    let grains = thrown(60);
    assert!(grains.iter().any(|g| g.kind == PowderSystem::POWDER_KIND));
    assert!(grains.iter().any(|g| g.kind == PowderSystem::FRAGMENT_KIND), "the batch should hold a fragment or two");
    let s = loose(&grains, &season(), false);
    assert_eq!(s.len(), grains.len());
    let mut colours = std::collections::BTreeSet::new();
    let mut pictures = std::collections::BTreeSet::new();
    for (sp, g) in s.iter().zip(&grains) {
        assert!((140..143).contains(&sp.tex), "a shed picture, got slot {}", sp.tex);
        assert_eq!(sp.layer, layer::MID_FLAKES);
        assert!(close(sp.w, g.size * 2.0 * 1.5) && close(sp.h, g.size * 2.0 * 1.5 * 0.5));
        colours.insert(sp.rgba[1]);
        pictures.insert(sp.tex);
    }
    assert_eq!(colours.len(), 4, "all four colours show among {} bits", s.len());
    assert_eq!(pictures.len(), 3, "all three pictures show");
}

#[test]
fn a_loose_bit_keeps_its_colour_when_the_list_is_reordered() {
    let grains = thrown(20);
    let forward = loose(&grains, &season(), false);
    let mut reversed_grains = grains.clone();
    reversed_grains.reverse();
    let mut backward = loose(&reversed_grains, &season(), false);
    backward.reverse();
    assert_eq!(forward, backward);
}

#[test]
fn splashes_use_the_splash_look_and_unknown_kinds_are_skipped() {
    let mut g = thrown(1)[0];
    g.kind = 5; // PowderSystem::SPLASH_KIND
    let mut unknown = g;
    unknown.kind = 9;
    let s = loose(&[g, unknown], &season(), true);
    assert_eq!(s.len(), 1);
    assert_eq!(s[0].tex, 150);
    assert_eq!(&s[0].rgba[..3], &[100, 0, 25], "the splash look's light colour");
}

/// Cursor-trail particles of all three kinds
fn trail() -> Vec<Grain> {
    let mut p = PowderSystem::new(64, 3);
    for k in 0..6 {
        let x = 30.0 + k as f64 * 20.0;
        p.emit_trail(PowderSystem::SPARKLE_KIND, x, 40.0, 5.0, 0.0);
        p.emit_trail(PowderSystem::TRAIL_FLAKE_KIND, x, 60.0, 0.0, -5.0);
        p.emit_trail(PowderSystem::GLOW_KIND, x, 80.0, 0.0, 0.0);
    }
    let mut grains = p.grains().to_vec();
    for (i, g) in grains.iter_mut().enumerate() {
        g.age = g.life * (0.05 + 0.04 * i as f64); // spread over their fade
    }
    grains
}

#[test]
fn the_golden_trail_is_drawn_exactly_as_the_snow_draws_it() {
    let grains = trail();
    for light in [false, true] {
        let mut snow = RecordingSink::default();
        push_powder(&mut snow, &grains, VIEW, SnowTint::for_background(light));
        assert_eq!(snow.sprites.len(), grains.len());
        assert_eq!(loose(&grains, &season(), light), snow.sprites);
    }
}

// MARK: The snow's own functions give what they gave before

/// Every byte of the sprites, hashed (FNV-1a, 64 bit)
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

/// 40 flakes of every kind, variant and band, some off the display, some faded
fn fixed_flakes() -> Vec<Flake> {
    (0..40u32)
        .map(|k| {
            let t = k as f64;
            Flake {
                x: -20.0 + t * 11.5,
                y: 310.0 - t * 8.25,
                size: 0.8 + (k % 7) as f64 * 0.45,
                alpha: 0.3 + (k % 5) as f64 * 0.17,
                fade: if k % 9 == 4 { 0.0 } else { 1.0 - (k % 4) as f64 * 0.2 },
                rot: t * 0.37,
                phase: t * 0.5,
                kind: (k % 5) as u8,
                variant: (k % 6) as u8,
                band: (k % 3) as u8,
                tint: (k % 8) as u8,
                ..Default::default()
            }
        })
        .collect()
}

/// Thrown powder and fragments with the cursor trail after them
fn fixed_grains() -> Vec<Grain> {
    let mut grains = thrown(12);
    for (i, g) in grains.iter_mut().enumerate() {
        g.age = g.life * (i % 10) as f64 * 0.1;
    }
    grains.extend(trail());
    grains
}

/// The numbers below were taken from `push_flakes` and `push_powder` as they stood before the
/// seasons were added (commit fa2966b). They must never need to change: winter draws through
/// exactly these two functions.
#[test]
fn snow_flakes_and_powder_are_drawn_as_before() {
    for (light, flakes_before, powder_before) in [(false, FLAKES_DARK, POWDER_DARK), (true, FLAKES_LIGHT, POWDER_LIGHT)] {
        let tint = SnowTint::for_background(light);
        let mut s = RecordingSink::default();
        push_flakes(&mut s, &fixed_flakes(), VIEW, tint);
        assert_eq!((s.sprites.len(), fingerprint(&s.sprites)), flakes_before, "push_flakes, light = {light}");
        let mut s = RecordingSink::default();
        push_powder(&mut s, &fixed_grains(), VIEW, tint);
        assert_eq!((s.sprites.len(), fingerprint(&s.sprites)), powder_before, "push_powder, light = {light}");
    }
    // And a few sprites spelled out
    let mut s = RecordingSink::default();
    push_flakes(&mut s, &fixed_flakes(), VIEW, SnowTint::DARK);
    assert_eq!(s.sprites[0], FIRST_FLAKE);
    let mut s = RecordingSink::default();
    push_powder(&mut s, &fixed_grains(), VIEW, SnowTint::LIGHT);
    assert_eq!(*s.sprites.last().unwrap(), LAST_GRAIN);
}

const FLAKES_DARK: (usize, u64) = (31, 0xe183_d923_9f9c_b00f);
const FLAKES_LIGHT: (usize, u64) = (31, 0x4eca_9358_8644_d28f);
const POWDER_DARK: (usize, u64) = (198, 0x247e_1396_873c_97ad);
const POWDER_LIGHT: (usize, u64) = (198, 0x7817_5de9_b025_6305);
const FIRST_FLAKE: Sprite = Sprite { x: 3.0, y: 293.5, w: 4.25, h: 4.25, rot: 0.74, tex: 9, layer: 4, _pad: 0, rgba: [255, 255, 255, 98] };
const LAST_GRAIN: Sprite =
    Sprite { x: 130.0, y: 80.0, w: 13.338213, h: 13.338213, rot: 1.9680673, tex: 16, layer: 5, _pad: 0, rgba: [255, 255, 255, 32] };

/// Prints the numbers above. Run with `--nocapture --ignored` on a commit where the two functions
/// are known to be untouched.
#[test]
#[ignore]
fn print_snow_fingerprints() {
    for light in [false, true] {
        let tint = SnowTint::for_background(light);
        let mut s = RecordingSink::default();
        push_flakes(&mut s, &fixed_flakes(), VIEW, tint);
        println!("flakes light={light}: ({}, {:#018x})", s.sprites.len(), fingerprint(&s.sprites));
        if !light {
            println!("first flake: {:?}", s.sprites[0]);
        }
        let mut s = RecordingSink::default();
        push_powder(&mut s, &fixed_grains(), VIEW, tint);
        println!("powder light={light}: ({}, {:#018x})", s.sprites.len(), fingerprint(&s.sprites));
        if light {
            println!("last grain: {:?}", s.sprites.last().unwrap());
        }
    }
}

// MARK: What the pile shader is given

// The Rust block is as large as the shader's `PileU` (see `the_shader_block_is_the_same_size`)
const _: () = assert!(std::mem::size_of::<PileUniforms>() == 240);

fn pile_look() -> PileLook {
    PileLook {
        slots: [3, 7, 99, 5],
        variants: 4,
        piece: 14.0,
        squash: 0.5,
        cover: 0.8,
        tints: 6,
        dark: table([200, 0, 50]),
        light: table([100, 0, 25]),
        bed_dark: [51, 102, 153, 204],
        bed_light: [255, 0, 0, 255],
    }
}

fn atlas() -> Vec<SlotRect> {
    (0..10).map(|i| SlotRect { x: i * 40, y: i, w: 32, h: 24 }).collect()
}

#[test]
fn snow_is_mode_zero() {
    assert_eq!(PileUniforms::SNOW.mode, 0);
    assert_eq!(PileUniforms::SNOW, PileUniforms::default());
}

#[test]
fn pieces_block_carries_the_look() {
    let u = PileUniforms::pieces(&pile_look(), false, &atlas());
    assert_eq!(u.mode, 1);
    assert_eq!(u.variants, 3, "slot 99 is not in the atlas and is left out");
    assert_eq!(u.slots[0], [120.0, 3.0, 32.0, 24.0]);
    assert_eq!(u.slots[1], [280.0, 7.0, 32.0, 24.0]);
    assert_eq!(u.slots[2], [200.0, 5.0, 32.0, 24.0], "the pictures after the missing one move up");
    assert_eq!((u.piece, u.squash, u.cover, u.tints), (14.0, 0.5, 0.8, 6));
    assert_eq!(u.tint[0], [200.0 / 255.0, 0.0, 50.0 / 255.0, 1.0]);
    assert_eq!(u.tint[2][1], 20.0 / 255.0);
    assert_eq!(u.bed, [0.2, 0.4, 0.6, 0.8]);
    let light = PileUniforms::pieces(&pile_look(), true, &atlas());
    assert_eq!(light.tint[0], [100.0 / 255.0, 0.0, 25.0 / 255.0, 1.0]);
    assert_eq!(light.bed, [1.0, 0.0, 0.0, 1.0]);
}

#[test]
fn pieces_block_keeps_odd_numbers_in_range() {
    let odd = PileLook { variants: 9, piece: 0.0, squash: 0.0, cover: 3.0, tints: 0, ..pile_look() };
    let u = PileUniforms::pieces(&odd, false, &atlas());
    assert_eq!(u.variants, 3, "at most four pictures are looked at");
    assert!(u.piece >= 2.0 && u.squash > 0.0 && u.cover == 1.0 && u.tints == 1);
    let none = PileUniforms::pieces(&pile_look(), false, &[]);
    assert_eq!((none.mode, none.variants), (1, 0), "no pictures: the shader draws the bed alone");
}

/// Adds up the fields of `struct PileU` in the shader source, with Metal's rule that a `float4`
/// starts on a multiple of 16 bytes, and compares with the Rust block
#[test]
fn the_shader_block_is_the_same_size() {
    let src = include_str!("../src/shaders.metal");
    let body = src.split("struct PileU {").nth(1).expect("PileU in the shader").split("};").next().unwrap();
    let mut size = 0usize;
    for line in body.lines() {
        let decl = line.split("//").next().unwrap().trim().trim_end_matches(';');
        let Some((kind, name)) = decl.split_once(' ') else { continue };
        let (bytes, align) = match kind {
            "uint" | "float" => (4, 4),
            "float2" => (8, 8),
            "float4" => (16, 16),
            other => panic!("PileU has a field of a kind this test does not know: {other}"),
        };
        let count = name.split_once('[').map_or(1, |(_, n)| n.trim_end_matches(']').parse::<usize>().unwrap());
        size = size.div_ceil(align) * align + bytes * count;
    }
    assert_eq!(size.div_ceil(16) * 16, std::mem::size_of::<PileUniforms>());
}

#[test]
fn the_snow_slots_are_where_the_looks_tests_expect() {
    // The made-up slots above (100 and up) must not collide with the built-in snow art
    assert!(builtin::COUNT < 100);
}
