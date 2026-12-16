//! Runs a real snowstorm through everything the renderer does on the CPU (no Metal) and checks the
//! frame work stops allocating once warm, and what it costs.

use std::time::Instant;
use winter_core::*;
use winter_render::particles::{push_flakes, push_powder, SnowTint};
use winter_render::piles::PileSet;
use winter_render::{layer, Sprite, SpriteBatch};

#[test]
fn storm_frames_are_cheap_and_stop_growing() {
    let (w, h) = (1512.0, 982.0);
    let view = Rect::new(0.0, 0.0, w, h);
    let mut surfaces = SurfaceManager::single(w, h, 1);
    let mut wind = WindField::new(w, h, 1);
    let mut weather = Weather::new(SnowPreset::Storm, 1);
    let mut flakes = FlakeSystem::new(1600, 1);
    let mut powder = PowderSystem::new(2400, 1);
    let env = FlakeEnvironment::new(w, h);
    let windows = [
        WindowInfo::new(1, Rect::new(100.0, 200.0, 700.0, 500.0)),
        WindowInfo::new(2, Rect::new(600.0, 100.0, 800.0, 450.0)),
    ];
    let mut batch = SpriteBatch::with_capacity(256);
    let mut piles = PileSet::new();
    let mut gpu_sprites = vec![Sprite::default(); 4096];
    let mut gpu_rows = vec![[0u8; 4]; 0];
    let (mut time, dt) = (0.0, 1.0 / 60.0);
    let mut frame_ms = Vec::new();
    let mut caps_at_warm = None;
    for frame in 0..1800 {
        time += dt;
        surfaces.update(&windows, dt, time, &mut powder, |_, _| VanishDecision::Keep);
        weather.step(dt);
        wind.update(time, dt, weather.wind());
        let eff = weather.effective();
        flakes.step(dt, &env, &wind, &mut surfaces, &eff);
        powder.step(dt, time, &wind, &mut surfaces);

        let t0 = Instant::now();
        batch.clear();
        push_flakes(&mut batch, flakes.flakes(), view, SnowTint::DARK);
        push_powder(&mut batch, powder.grains(), view, SnowTint::DARK);
        piles.plan(&surfaces, view);
        if gpu_rows.len() < piles.capacity() {
            gpu_rows = vec![[0u8; 4]; piles.capacity()];
            piles.invalidate_slot(frame % 3);
        }
        piles.write(&surfaces, frame % 3, &mut gpu_rows);
        batch.write_ordered(&mut gpu_sprites);
        frame_ms.push(t0.elapsed().as_secs_f64() * 1000.0);

        if frame == 1200 {
            caps_at_warm = Some((piles.capacity(), (0..layer::COUNT).map(|l| batch.layer(l).len()).sum::<usize>()));
        }
    }
    assert!(flakes.count() > 200, "storm should be busy, got {}", flakes.count());
    assert_eq!(piles.instances().len(), 3, "ground and two windows");
    assert_eq!(piles.capacity(), caps_at_warm.unwrap().0, "pile buffers stopped growing");
    frame_ms.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let median = frame_ms[frame_ms.len() / 2];
    eprintln!("renderer CPU per frame: median {median:.3} ms, {} sprites", batch.len());
    assert!(median < 2.0, "median {median} ms (debug build)");
}
