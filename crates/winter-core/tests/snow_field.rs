//! Port of SnowFieldTests.swift
mod common;
use common::*;
use winter_core::*;

fn make_field(width: f64, seed: u64) -> SnowField {
    SnowField::new(100.0, 400.0, width, 16.0, seed, 0.0)
}

fn filled() -> SnowField {
    let mut f = make_field(600.0, 1);
    for k in 0..200 {
        f.deposit(100.0 + k as f64 * 3.0, 6.0);
    }
    f
}

#[test]
fn deposit_reports_exactly_what_stuck() {
    let mut f = make_field(600.0, 1);
    let mut rng = SeededRng::new(2);
    let mut reported = 0.0;
    for _ in 0..5000 {
        reported += f.deposit(rng.range(100.0, 700.0), 3.0);
    }
    close(f.area(), reported, 1e-6);
    assert!(reported <= 5000.0 * 3.0);
}

#[test]
fn heights_never_exceed_caps_and_level_off_gradually() {
    let mut f = make_field(600.0, 1);
    let mut rng = SeededRng::new(3);
    let (mut first, mut last) = (0.0, 0.0);
    for batch in 0..60 {
        let mut stuck = 0.0;
        for _ in 0..2000 {
            stuck += f.deposit(rng.range(100.0, 700.0), 3.0);
        }
        f.relax();
        if batch == 0 {
            first = stuck;
        }
        last = stuck;
        for i in 0..f.count() {
            assert!(f.h()[i] <= f.caps()[i] + 1e-9);
            assert!(f.h()[i] <= 16.0);
        }
    }
    assert!(last < first * 0.05, "a nearly full pile should accept very little more");
}

#[test]
fn one_flake_never_causes_a_visible_jump() {
    let mut f = make_field(600.0, 1);
    let before = f.h().to_vec();
    f.deposit(400.0, 2.0 * 6.6);
    for i in 0..f.count() {
        assert!(f.h()[i] - before[i] < 1.2);
    }
}

#[test]
fn relax_conserves_snow_and_limits_slope() {
    let mut f = make_field(600.0, 1);
    for _ in 0..400 {
        f.deposit(400.0, 3.0);
    }
    let before = f.area();
    let mut passes = 0;
    while f.relax() && passes < 5000 {
        passes += 1;
    }
    close(f.area(), before, 1e-6);
    for i in 0..f.count() - 1 {
        let step = (f.h()[i] - f.h()[i + 1]).abs();
        let blocked = f.h()[i] >= f.caps()[i] - 1e-6 || f.h()[i + 1] >= f.caps()[i + 1] - 1e-6;
        if !blocked {
            assert!(step < 1.6);
        }
    }
}

#[test]
fn piles_are_irregular_and_differ_by_seed() {
    let (a, b) = (make_field(600.0, 1), make_field(600.0, 2));
    let n = a.count();
    let different = (0..n).filter(|&i| (a.caps()[i] - b.caps()[i]).abs() > 0.5).count();
    assert!(different > n / 4);
    let asymmetric = (0..n / 2).filter(|&i| (a.caps()[i] - a.caps()[n - 1 - i]).abs() > 0.5).count();
    assert!(asymmetric > n / 10);
    assert!(a.caps()[0] < a.caps()[n / 2]);
    assert!(a.caps()[n - 1] < a.caps()[n / 2]);
}

#[test]
fn melt_reports_removed_area_and_reaches_zero() {
    let mut f = filled();
    let before = f.area();
    let removed = f.melt(0.25);
    close(f.area(), before - removed, 1e-6);
    f.melt(100.0);
    close(f.area(), 0.0, 1e-9);
}

#[test]
fn shed_conserves_snow() {
    let mut f = filled();
    let before = f.area();
    let mut shed = 0.0;
    f.shed(0.4, |_, _, _, area, _| shed += area);
    close(shed, before * 0.4, before * 0.01);
    close(f.area() + shed, before, 1e-6);
}

#[test]
fn hidden_columns_keep_their_snow_and_take_no_more() {
    let mut f = filled();
    let before = f.area();
    f.set_visible(false, 250.0, 450.0);
    close(f.area(), before, 1e-9);
    assert!(!f.visible()[f.col(350.0).unwrap()]);
    assert!(f.visible()[f.col(200.0).unwrap()]);
    let c = f.col(350.0).unwrap();
    let hidden_before = f.h()[c];
    f.deposit(350.0, 6.0);
    assert_eq!(f.h()[c], hidden_before);
    f.set_all_visible(true);
    close(f.area(), before, 1e-9);
}

#[test]
fn resize_keeps_snow_in_place_and_accounts_for_the_rest() {
    let mut f = filled();
    let before = f.area();
    let probe = 500.0;
    let h_at_probe = f.h()[f.col(probe).unwrap()];

    let mut cut = 0.0;
    f.resize(250.0, 450.0, |_, _, a| cut += a);
    close(f.area() + cut, before, 1e-6);
    assert!(cut > 0.0);
    close(f.h()[f.col(probe).unwrap()], h_at_probe, 1e-9);
    assert!(f.area() > before * 0.5, "most of the snow survives a resize");

    let mid = f.area();
    let mut cut2 = 0.0;
    f.resize(250.0, 700.0, |_, _, a| cut2 += a);
    close(f.area() + cut2, mid, 1e-6);
    assert_eq!(f.count(), 234);
}

#[test]
fn move_carries_snow() {
    let mut f = filled();
    let h = f.h().to_vec();
    f.move_to(300.0, 650.0);
    assert_eq!(f.h(), h.as_slice());
    assert_eq!(f.surface(10), 650.0 + h[10]);
    assert_eq!(f.col(300.0 + 31.0), Some(10));
    assert_eq!(f.col(299.0), None);
}
