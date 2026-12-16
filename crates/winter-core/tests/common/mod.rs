#![allow(dead_code)]
//! Shared test world, ported from `SimulationTests.World` in the Swift suite.

use winter_core::*;

pub fn keep(_: i64, _: f64) -> VanishDecision {
    VanishDecision::Keep
}
pub fn drop_it(_: i64, _: f64) -> VanishDecision {
    VanishDecision::Drop
}
pub fn wait(_: i64, _: f64) -> VanishDecision {
    VanishDecision::Wait
}

#[track_caller]
pub fn close(a: f64, b: f64, tol: f64) {
    assert!((a - b).abs() <= tol, "{a} != {b} (tolerance {tol})");
}

pub struct World {
    pub surfaces: SurfaceManager,
    pub wind: WindField,
    pub weather: Weather,
    pub flakes: FlakeSystem,
    pub powder: PowderSystem,
    pub env: FlakeEnvironment,
    pub time: f64,
}

impl World {
    pub fn new(width: f64, height: f64, preset: SnowPreset) -> Self {
        Self::with(width, height, preset, 42, 1600)
    }

    pub fn with(width: f64, height: f64, preset: SnowPreset, seed: u64, capacity: usize) -> Self {
        Self {
            surfaces: SurfaceManager::single(width, height, seed),
            wind: WindField::new(width, height, seed),
            weather: Weather::new(preset, seed),
            flakes: FlakeSystem::new(capacity, seed),
            powder: PowderSystem::new(2400, seed),
            env: FlakeEnvironment::new(width, height),
            time: 0.0,
        }
    }

    pub fn run(&mut self, seconds: f64) {
        self.run_with(seconds, 1.0 / 60.0, None);
    }

    pub fn run_with(&mut self, seconds: f64, dt: f64, windows: Option<&[WindowInfo]>) {
        let mut t = 0.0;
        while t < seconds {
            t += dt;
            self.time += dt;
            if let Some(w) = windows {
                self.surfaces.update(w, dt, self.time, &mut self.powder, keep);
            }
            self.weather.step(dt);
            self.wind.update(self.time, dt, self.weather.wind());
            let eff = self.weather.effective();
            self.flakes.step(dt, &self.env, &self.wind, &mut self.surfaces, &eff);
            self.powder.step(dt, self.time, &self.wind, &mut self.surfaces);
        }
    }

    pub fn run_windows(&mut self, seconds: f64, windows: &[WindowInfo]) {
        self.run_with(seconds, 1.0 / 60.0, Some(windows));
    }
}
