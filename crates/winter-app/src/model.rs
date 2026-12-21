//! Port of `SnowModel.swift`: the one shared winter. Weather, wind, every snow surface, loose powder,
//! a flake system per display, the festive state and the Play Mode snowballs, all in global
//! coordinates. Each display's renderer only draws its part of it.
//!
//! Pure Rust. Everything the model needs from the system (windows, the Dock, the cursor, power state)
//! comes through the [`Host`] trait, so the whole model runs in tests and in the snapshot tool.

use std::time::Instant;

use winter_core::{
    AppSettings, AtmosEvent, BellEvent, DisplayInfo, FireflySystem, FlakeEnvironment, FlakeSystem, PowderSystem, QualityGovernor,
    Rect, Season, SnowPreset, SurfaceManager, VanishDecision, Weather, WeatherParams, WeatherTuning, WindField, WindowInfo,
};
use winter_festive::{CursorState, Festive, World};
use winter_play::PlayController;
use winter_seasons::SeasonSpec;

/// What the model asks of the system. The macOS shell implements it with `winter-platform`; tests and
/// the snapshot tool use scripted versions.
pub trait Host {
    /// On-screen normal app windows, front to back, in global coordinates
    fn windows(&mut self, out: &mut Vec<WindowInfo>);
    /// A window left the list `elapsed` seconds ago: closed, minimized or on another Space?
    fn classify(&mut self, id: i64, elapsed: f64) -> VanishDecision;
    /// Whether a window that is not on screen still exists
    fn window_exists(&mut self, id: i64) -> bool;
    /// Where snow lies on the Dock, if it is visible and readable
    fn dock_rect(&mut self, displays: &[DisplayInfo]) -> Option<Rect>;
    /// Cursor position in global coordinates (origin bottom-left of the primary display, y up)
    fn cursor(&mut self) -> (f64, f64);
    /// True while any mouse button is held down
    fn mouse_down(&mut self) -> bool;
    /// Windows were seen moving or changing within the last moments, by whatever means (Mission
    /// Control, a tiling tool): track them every frame, as for a drag
    fn windows_moving(&mut self) -> bool {
        false
    }
    /// Mission Control (or another view where the Dock spreads the windows out) is up. The host
    /// reports no windows meanwhile.
    fn windows_spread(&mut self) -> bool {
        false
    }
    /// True for a moment after each key press
    fn typing(&mut self) -> bool;
    /// Power, appearance and accessibility state; read every two seconds
    fn environment(&mut self) -> Environment;
}

/// Slow-changing system state
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Environment {
    pub light_background: bool,
    pub reduce_motion: bool,
    pub low_power: bool,
    pub thermal_pressure: bool,
    pub on_battery: bool,
}

/// Sound output. The shell implements it with `winter-audio`'s `BellAudio`.
pub trait AudioOut {
    fn update(&mut self, dt: f64, shimmer_gain: f64, event: Option<BellEvent>, wind: f64);
    fn running(&self) -> bool;
}

pub struct DisplayState {
    pub id: i64,
    pub rect: Rect,
    pub flakes: FlakeSystem,
    pub env: FlakeEnvironment,
    /// Play Mode snowballs that live on this display
    pub play: PlayController,
    /// Summer's fireflies on this display. Made once; only stepped while the season has them.
    pub fireflies: FireflySystem,
}

impl DisplayState {
    fn new(id: i64, rect: Rect, seed: u64) -> Self {
        // Budget: bigger displays get more flakes, up to a fixed ceiling
        let area = rect.width * rect.height;
        let cap = 2600usize.min(300 + (area / WeatherParams::REFERENCE_AREA * 1000.0) as usize);
        let mut env = FlakeEnvironment::new(rect.width, rect.height);
        env.min_x = rect.min_x;
        env.min_y = rect.min_y;
        Self {
            id,
            rect,
            flakes: FlakeSystem::new(cap, seed),
            env,
            play: PlayController::new(id, rect, seed ^ 0x5B),
            fireflies: FireflySystem::new(48, seed ^ 0xF1),
        }
    }
}

/// Where the time goes, for the performance report
#[derive(Clone, Copy, Debug, Default)]
pub struct Stats {
    pub steps: u64,
    pub polls: u64,
    pub frames: u64,
    pub step_ns: u64,
    pub poll_ns: u64,
    pub sync_ns: u64,
    pub worst_step_ns: u64,
    pub worst_poll_ns: u64,
}

/// A scripted cursor (snapshot tool): (time, parameter) -> position
pub type CursorScript = fn(f64, f64) -> (f64, f64);

pub struct SnowModel {
    pub surfaces: SurfaceManager,
    pub wind: WindField,
    pub weather: Weather,
    pub powder: PowderSystem,
    pub festive: Festive,
    displays: Vec<DisplayState>,
    display_infos: Vec<DisplayInfo>,
    time: f64,
    pub stats: Stats,
    governor: QualityGovernor,
    /// The settings in force: the user's, as last applied, seen through the season showing
    /// (`winter_seasons::effective_settings`). In winter they are the user's own.
    settings: AppSettings,
    /// The season showing, and its numbers
    spec: &'static SeasonSpec,
    play_mode: bool,
    /// After dark, for the fireflies (the app sets it from the clock)
    night: bool,

    /// Cursor position and smoothed velocity (`CursorTracker`)
    pub cursor: CursorState,
    cursor_started: bool,
    typing_acc: f64,
    /// Replaces the real cursor when set (snapshot tool)
    pub cursor_script: Option<(CursorScript, f64)>,

    /// True when something other than the display link drives time (snapshot tool)
    pub manual_clock: bool,
    /// Overrides the system appearance (snapshot tool); `None` follows the system
    pub force_light_background: Option<bool>,
    light_background: bool,
    constrained: bool,
    reduce_motion: bool,
    /// Read the Dock at all (the snapshot tool scripts it instead)
    pub track_dock: bool,
    /// Mission Control was up at the last window poll
    spread: bool,

    window_buf: Vec<WindowInfo>,
    seed: u64,
    last_now: f64,
    acc: f64,
    poll_acc: f64,
    dock_acc: f64,
    settle_acc: f64,
    slow_acc: f64,
    prune_acc: f64,
    last_layout_change: f64,
    wind_phase: u32,
    pending_sync_ns: u64,
}

impl SnowModel {
    pub const STEP_DT: f64 = 1.0 / 60.0;
    /// px of pile height per second when melting is on
    pub const MELT_RATE: f64 = 0.03;

    /// `corner_radius`: radius of window corners, which the snow line follows
    pub fn new(displays: &[DisplayInfo], host: &mut dyn Host, preset: SnowPreset, seed: u64, corner_radius: f64) -> Self {
        let mut surfaces = SurfaceManager::new(displays, seed);
        surfaces.corner_radius = corner_radius;
        let settings = AppSettings { weather: preset, ..AppSettings::default() };
        let mut m = SnowModel {
            surfaces,
            wind: WindField::new(10.0, 10.0, seed ^ 0x1),
            weather: Weather::new(preset, seed ^ 0x2),
            powder: PowderSystem::new(2400, seed ^ 0x4),
            festive: Festive::new(seed),
            displays: Vec::new(),
            display_infos: Vec::new(),
            time: 0.0,
            stats: Stats::default(),
            governor: QualityGovernor::new(),
            settings,
            spec: winter_seasons::spec(Season::Winter),
            play_mode: false,
            night: false,
            cursor: CursorState::default(),
            cursor_started: false,
            typing_acc: 0.0,
            cursor_script: None,
            manual_clock: false,
            force_light_background: None,
            light_background: false,
            constrained: false,
            reduce_motion: false,
            track_dock: true,
            spread: false,
            window_buf: Vec::with_capacity(64),
            seed,
            last_now: 0.0,
            acc: 0.0,
            poll_acc: 1.0,
            dock_acc: 1.0,
            settle_acc: 0.0,
            slow_acc: 10.0,
            prune_acc: 0.0,
            last_layout_change: 0.0,
            wind_phase: 0,
            pending_sync_ns: 0,
        };
        m.set_displays(displays);
        m.poll_windows(Self::STEP_DT, host);
        let wp = m.weather.wind();
        m.wind.update(0.0, 0.0, wp);
        let w = m.weather.effective();
        for d in &mut m.displays {
            d.flakes.populate(&d.env, &w, &m.surfaces);
        }
        m
    }

    // MARK: Read access for renderers

    pub fn display(&self, id: i64) -> Option<&DisplayState> {
        self.displays.iter().find(|d| d.id == id)
    }
    pub fn display_mut(&mut self, id: i64) -> Option<&mut DisplayState> {
        self.displays.iter_mut().find(|d| d.id == id)
    }
    pub fn time(&self) -> f64 {
        self.time
    }
    pub fn settings(&self) -> &AppSettings {
        &self.settings
    }
    /// The season showing
    pub fn season(&self) -> Season {
        self.spec.season
    }
    pub fn light_background(&self) -> bool {
        self.light_background
    }
    /// Frames per second the overlays should ask for
    pub fn target_fps(&self) -> i64 {
        if self.constrained { 30 } else { self.settings.frame_rate }
    }
    pub fn bells_on(&self) -> bool {
        self.settings.bells && !self.settings.muted
    }
    pub fn ambience_on(&self) -> bool {
        self.settings.wind_ambience && !self.settings.muted
    }
    pub fn play_mode(&self) -> bool {
        self.play_mode
    }
    /// Whether it is after dark, for the fireflies
    pub fn night(&self) -> bool {
        self.night
    }
    /// Day or night. At night a season with fireflies brings them out; by day they leave gently.
    pub fn set_night(&mut self, on: bool) {
        self.night = on;
    }
    /// Whether the season showing has fireflies
    pub fn has_fireflies(&self) -> bool {
        self.spec.fireflies
    }
    /// The fireflies on display `id`, for drawing
    pub fn fireflies(&self, id: i64) -> &[winter_core::Firefly] {
        self.display(id).map_or(&[], |d| d.fireflies.flies())
    }

    // MARK: Settings

    /// Push every setting into the running model (`AppDelegate.apply`)
    ///
    /// `user` is what the user chose. The model runs on those settings as the season in
    /// `user.season` sees them; a change of season clears the sky and the piles and starts the new one.
    pub fn apply(&mut self, user: &AppSettings) {
        let s = winter_seasons::effective_settings(user);
        // The tuning first: a new season fills its sky at once, and must do it with its own
        // amount and size, not with what the season before was set to
        self.weather.tuning = WeatherTuning {
            density: s.density,
            flake_size: s.flake_size,
            fall_speed: s.fall_speed,
            wind: s.wind,
            accumulation: if s.accumulation { s.accumulation_speed } else { 0.0 },
        };
        if s.season != self.spec.season {
            self.set_season(s.season);
        }
        if self.weather.preset() != s.weather {
            self.weather.set_preset(s.weather, false); // eases over a few seconds
        }
        // A season's heaps are a share of the snow maximum (winter: all of it). Never 0: the piles
        // could not be scaled back up from nothing.
        self.surfaces.set_height_scale(s.max_height * self.spec.pile_height.max(0.05));
        self.festive.apply_settings(&s);
        self.settings = s;
    }

    /// Whether anything comes down in the season showing: snow in winter, a season's own pieces
    /// otherwise. Nothing falls with no season, or in a season that has no pieces.
    fn falls(&self) -> bool {
        self.spec.season == Season::Winter || self.spec.fall.is_some()
    }

    /// Switch season: what was in the air and on the ground goes at once, every sky starts dropping
    /// the new season's pieces, and the weather takes the season's own. Play Mode is winter's.
    /// The weather's tuning must already be the new season's (`apply` sees to that).
    fn set_season(&mut self, season: Season) {
        let spec = winter_seasons::spec(season);
        if self.spec.fireflies && !spec.fireflies {
            for d in &mut self.displays {
                d.fireflies.clear();
            }
        }
        self.spec = spec;
        self.clear_all();
        self.weather.set_override(spec.weather, true);
        if season != Season::Winter {
            self.set_play_mode(false);
        }
        let w = self.weather.effective();
        let falls = self.falls();
        for d in &mut self.displays {
            d.flakes.set_fall(spec.fall);
            if falls {
                d.flakes.populate(&d.env, &w, &self.surfaces);
            }
        }
    }

    pub fn set_play_mode(&mut self, on: bool) {
        self.play_mode = on;
        for d in &mut self.displays {
            d.play.set_enabled(on);
        }
    }

    /// Displays were connected, disconnected, resized or rearranged
    pub fn set_displays(&mut self, list: &[DisplayInfo]) {
        self.surfaces.set_displays(list);
        let mut old = std::mem::take(&mut self.displays);
        let w = self.weather.effective();
        let falls = self.falls();
        for (k, info) in list.iter().enumerate() {
            let mut state = match old.iter().position(|d| d.id == info.id && d.rect == info.rect) {
                Some(i) => old.swap_remove(i),
                None => {
                    // New, moved or resized: its flakes are in the wrong place, so start that sky afresh.
                    // Snowballs on a moved display keep going; they live in global coordinates.
                    let prev = old.iter().position(|d| d.id == info.id).map(|i| old.swap_remove(i));
                    let mut s = DisplayState::new(info.id, info.rect, self.seed ^ (info.id as u64).wrapping_mul(0x51ED));
                    if let Some(p) = prev {
                        s.play = p.play;
                        s.play.set_display(info.id, info.rect);
                    }
                    s.play.set_enabled(self.play_mode);
                    // A display that joins in another season drops that season's pieces, not snow
                    if let Some(fall) = self.spec.fall {
                        s.flakes.set_fall(Some(fall));
                    }
                    if self.time > 0.0 && falls {
                        s.flakes.populate(&s.env, &w, &self.surfaces);
                    }
                    s
                }
            };
            state.env.display = k;
            self.displays.push(state);
        }
        self.display_infos.clear();
        self.display_infos.extend_from_slice(list);
        let b = self.surfaces.bounds();
        self.wind.resize_region(b.min_x, b.min_y, b.width, b.height);
        let wp = self.weather.wind();
        self.wind.update(self.time, 0.0, wp);
        self.last_layout_change = self.time;
    }

    pub fn clear_all(&mut self) {
        self.surfaces.clear_all();
        self.powder.remove_all();
        for d in &mut self.displays {
            d.play.clear();
        }
    }

    /// Send Santa across a display now (the menu's "Fly Santa Now")
    pub fn start_flyover(&mut self) {
        self.festive.start_flyover(self.time, &self.display_infos);
    }

    /// Start one atmospheric event now (the menu's "Show an Event Now")
    pub fn trigger(&mut self, e: AtmosEvent) {
        let mut world = World {
            weather: &mut self.weather,
            wind: &self.wind,
            surfaces: &mut self.surfaces,
            powder: &mut self.powder,
            displays: &self.display_infos,
        };
        self.festive.trigger(e, self.time, &mut world);
    }

    // MARK: Time

    /// Called by every display's frame callback; whichever comes first does the work.
    pub fn advance_to(&mut self, now: f64, host: &mut dyn Host, audio: Option<&mut dyn AudioOut>) {
        if self.last_now == 0.0 {
            self.last_now = now;
        }
        let dt = (now - self.last_now).min(0.1);
        #[allow(clippy::neg_cmp_op_on_partial_ord)] // also rejects NaN
        if !(dt > 0.0) {
            return;
        }
        self.last_now = now;
        self.advance(dt, host, audio);
    }

    /// No season: nothing is simulated, but the model's clock keeps running, because the Claude
    /// status lights are timed by it
    pub fn advance_idle(&mut self, now: f64) {
        if self.last_now == 0.0 {
            self.last_now = now;
        }
        let dt = (now - self.last_now).min(0.1);
        if dt > 0.0 {
            self.last_now = now;
            self.time += dt;
        }
    }

    /// Forget the last frame time, so the first frame after a pause does not try to catch up
    pub fn reset_clock(&mut self) {
        self.last_now = 0.0;
        self.acc = 0.0;
    }

    /// Advance by wall-clock `dt` using fixed simulation steps. The simulation behaves the same at any
    /// frame rate; after a long stall it drops time, not accuracy.
    pub fn advance(&mut self, dt: f64, host: &mut dyn Host, mut audio: Option<&mut dyn AudioOut>) {
        self.acc += dt;
        let mut steps = 0;
        let mut spent = 0u64;
        while self.acc >= Self::STEP_DT - 1e-9 && steps < 4 {
            let t0 = Instant::now();
            self.step(Self::STEP_DT, host, &mut audio);
            let ns = t0.elapsed().as_nanos() as u64;
            spent += ns;
            self.stats.step_ns += ns;
            self.stats.worst_step_ns = self.stats.worst_step_ns.max(ns);
            self.stats.steps += 1;
            self.acc -= Self::STEP_DT;
            steps += 1;
        }
        if steps == 4 {
            self.acc = 0.0;
        }
        if steps == 0 {
            return;
        }
        self.stats.frames += 1;
        // A scripted run (snapshot tool, pinned tests) reports no cost, so how fast this machine
        // happens to be can never change how many flakes spawn
        let cost_ms = if self.manual_clock { 0.0 } else { (spent + self.pending_sync_ns) as f64 / 1e6 };
        self.governor.report(cost_ms, steps as f64 * Self::STEP_DT, self.constrained);
        self.pending_sync_ns = 0;
    }

    /// Renderers report how long drawing took, so adaptive quality sees the whole frame
    pub fn add_sync_time(&mut self, ns: u64) {
        self.pending_sync_ns += ns;
        self.stats.sync_ns += ns;
    }

    fn step(&mut self, dt: f64, host: &mut dyn Host, audio: &mut Option<&mut dyn AudioOut>) {
        self.time += dt;

        // Window tracking is the one expensive system call here, so its rate follows what is going on:
        // every frame while something is being dragged or seen moving, 30 Hz for a second after any change, 10 Hz for a
        // few seconds more, then 5 Hz while the desktop stays as it is.
        self.poll_acc += dt;
        let dragging = !self.manual_clock && (host.mouse_down() || host.windows_moving());
        let quiet = self.time - self.last_layout_change;
        let interval = if self.manual_clock || dragging {
            1.0 / 60.0
        } else if quiet < 1.0 {
            1.0 / 30.0
        } else if quiet < 6.0 {
            1.0 / 10.0
        } else {
            1.0 / 5.0
        };
        if self.poll_acc >= interval - 1e-9 {
            let t0 = Instant::now();
            let pa = self.poll_acc;
            self.poll_windows(pa, host);
            self.poll_acc = 0.0;
            let ns = t0.elapsed().as_nanos() as u64;
            self.stats.poll_ns += ns;
            self.stats.worst_poll_ns = self.stats.worst_poll_ns.max(ns);
            self.stats.polls += 1;
        }

        self.slow_acc += dt;
        if self.slow_acc >= 2.0 {
            self.slow_acc = 0.0;
            self.update_environment(host);
        }

        self.update_cursor(dt, host);
        // Festive: companion, trail, cursor bells, flyovers, events, penguins
        let sound = {
            let world = World {
                weather: &mut self.weather,
                wind: &self.wind,
                surfaces: &mut self.surfaces,
                powder: &mut self.powder,
                displays: &self.display_infos,
            };
            self.festive.step(dt, self.time, &self.settings, self.reduce_motion, &self.cursor, world)
        };
        let bells_on = self.bells_on();
        let ambience_on = self.ambience_on();
        if let Some(audio) = audio.as_mut() {
            if bells_on || ambience_on || audio.running() {
                let wp = self.weather.wind();
                let wind = if ambience_on { ((wp.mean.abs() + 0.5 * wp.gust + 10.0) / 90.0).min(1.0) } else { 0.0 };
                audio.update(dt, sound.shimmer_gain, if bells_on { sound.bell } else { None }, wind);
            }
        }
        self.weather.step(dt);
        let w = self.weather.effective();
        // The wind changes over seconds; refreshing its grid 20 times a second is plenty
        self.wind_phase += 1;
        if self.wind_phase >= 3 {
            let wp = self.weather.wind();
            self.wind.update(self.time, dt * self.wind_phase as f64, wp);
            self.wind_phase = 0;
        }
        let density = self.governor.scale() * self.settings.particle_budget;
        let fg = if self.settings.snow_in_front { self.spec.fall.map_or(0.25, |f| f.front) } else { 0.0 };
        let falling = self.falls();
        for d in &mut self.displays {
            d.env.density_scale = density;
            d.env.foreground_fraction = fg;
            if falling {
                d.flakes.step(dt, &d.env, &self.wind, &mut self.surfaces, &w);
            }
            // Rain: a few droplets jump where each streak landed (nothing is recorded for snow)
            for (x, y) in d.flakes.drain_landings() {
                self.powder.emit_splash(x, y);
            }
        }
        if self.spec.fireflies {
            // The season's amount: `effective_settings` puts it in `density` for every season but winter
            let amount = self.settings.density;
            for d in &mut self.displays {
                let n = if self.night { FireflySystem::target_for(amount, d.rect.width, d.rect.height) } else { 0 };
                d.fireflies.set_target(n);
                d.fireflies.step(dt, d.rect);
            }
        }
        self.powder.step(dt, self.time, &self.wind, &mut self.surfaces);

        self.settle_acc += dt;
        if self.settle_acc >= 1.0 / 15.0 {
            // Frost forms faster in heavier weather and on Heavy: about a minute in a storm on Heavy,
            // two to three in gentle snow. It needs the cold, not the snow, so it grows with
            // accumulation switched off too.
            let frost = self.settings.frost;
            let frost_rate = if frost > 0.0 {
                0.006 * (0.5 + frost) * WeatherParams::preset(self.weather.preset()).accumulation
            } else {
                0.0
            };
            let melt = if self.settings.melting { Self::MELT_RATE } else { 0.0 };
            self.surfaces.settle(self.settle_acc, melt, frost_rate);
            self.settle_acc = 0.0;
        }
    }

    /// Play Mode snowballs; called once per rendered frame like `SnowballController.step`
    pub fn step_play(&mut self, dt: f64) {
        let mouse = (self.cursor.x, self.cursor.y);
        for d in &mut self.displays {
            if d.play.is_active() {
                d.play.step(dt, mouse, &mut self.surfaces, &mut self.powder, self.time);
            }
        }
    }

    fn update_cursor(&mut self, dt: f64, host: &mut dyn Host) {
        // Global coordinates, the same space the whole model lives in
        let p = match self.cursor_script {
            Some((f, arg)) => f(self.time, arg),
            None => {
                let p = host.cursor();
                self.typing_acc += dt;
                if self.typing_acc >= 0.1 {
                    self.typing_acc = 0.0;
                    self.cursor.typing = host.typing();
                }
                p
            }
        };
        let c = &mut self.cursor;
        if !self.cursor_started {
            self.cursor_started = true;
            c.x = p.0;
            c.y = p.1;
        }
        let k = (dt * 20.0).min(1.0);
        c.vx += ((p.0 - c.x) / dt - c.vx) * k;
        c.vy += ((p.1 - c.y) / dt - c.vy) * k;
        c.x = p.0;
        c.y = p.1;

        let s = &self.settings;
        let active = (!self.manual_clock || self.cursor_script.is_some()) && !self.reduce_motion && s.cursor_stir > 0.0;
        for d in &mut self.displays {
            d.env.cursor_active = active;
            d.env.cursor_strength = s.cursor_stir;
            d.env.cursor_x = c.x;
            d.env.cursor_y = c.y;
            d.env.cursor_vx = c.vx;
            d.env.cursor_vy = c.vy;
        }
    }

    /// Follow light/dark appearance, Reduce Motion, Low Power Mode and thermal state
    fn update_environment(&mut self, host: &mut dyn Host) {
        let env = if self.manual_clock { Environment::default() } else { host.environment() };
        self.light_background = self.force_light_background.unwrap_or(env.light_background);
        if self.manual_clock {
            return;
        }
        self.reduce_motion = self.settings.respect_reduce_motion && env.reduce_motion;
        self.weather.calm = self.reduce_motion;
        self.constrained = env.low_power || env.thermal_pressure || (self.settings.battery_saver && env.on_battery);
    }

    /// Re-read the environment now (after a settings change) instead of within two seconds
    pub fn refresh_environment(&mut self, host: &mut dyn Host) {
        self.update_environment(host);
    }

    /// No snow on the Dock: stop following it and drop the pile it has. Flakes then fall past it
    /// to the bottom of the screen.
    pub fn ignore_dock(&mut self) {
        self.track_dock = false;
        self.surfaces.set_dock(None, &mut self.powder, self.time);
    }

    fn poll_windows(&mut self, dt: f64, host: &mut dyn Host) {
        let layout = self.surfaces.layout_version();
        let mut buf = std::mem::take(&mut self.window_buf);
        buf.clear();
        host.windows(&mut buf);
        // Mission Control just opened: the windows are about to shrink and fly apart faster than
        // snow can be drawn on them, so it all comes off them here, as it does off a shaken window.
        // Asked after the list, so the list that has lost its windows never comes before the news.
        let spread = host.windows_spread();
        if spread && !self.spread {
            self.surfaces.shed_windows(&mut self.powder, self.time);
        }
        self.spread = spread;
        if !self.settings.window_snow {
            // Snow on windows is off: report none, so snow falls past them and old piles slide off
            buf.clear();
        }
        self.surfaces.update(&buf, dt, self.time, &mut self.powder, |id, elapsed| host.classify(id, elapsed));
        self.window_buf = buf;
        if self.surfaces.layout_version() != layout || self.surfaces.limbo_count() > 0 {
            self.last_layout_change = self.time;
        }

        // The Dock rarely changes; checking twice a second is enough
        self.dock_acc += dt;
        if self.dock_acc >= 0.5 && self.track_dock {
            self.dock_acc = 0.0;
            let rect = host.dock_rect(self.surfaces.displays());
            self.surfaces.set_dock(rect, &mut self.powder, self.time);
        }
        self.prune_acc += dt;
        if self.prune_acc >= 5.0 {
            self.prune_acc = 0.0;
            self.surfaces.prune_hidden(|id| host.window_exists(id));
        }
    }


    /// One line per system: average and worst time
    pub fn performance_report(&self) -> String {
        fn ms(ns: u64, n: u64) -> f64 {
            if n > 0 { ns as f64 / n as f64 / 1e6 } else { 0.0 }
        }
        let s = &self.stats;
        let flakes: usize = self.displays.iter().map(|d| d.flakes.count()).sum();
        format!(
            "step {:.3} ms avg (worst {:.2}), window poll {:.3} ms avg (worst {:.2}) x {} of which {} skipped unchanged, \
             render {:.3} ms per frame, quality {:.2}, {} flakes on {} display(s), {} powder",
            ms(s.step_ns.saturating_sub(s.poll_ns), s.steps),
            s.worst_step_ns as f64 / 1e6,
            ms(s.poll_ns, s.polls),
            s.worst_poll_ns as f64 / 1e6,
            s.polls,
            self.surfaces.skipped_updates(),
            ms(s.sync_ns, s.frames),
            self.governor.scale(),
            flakes,
            self.displays.len(),
            self.powder.count()
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use winter_core::{CursorPreset, LightMode, SeasonTuning, TrailStyle};

    /// A desktop with two windows that never change
    pub struct StillHost {
        pub windows: Vec<WindowInfo>,
        pub cursor: (f64, f64),
    }

    impl Host for StillHost {
        fn windows(&mut self, out: &mut Vec<WindowInfo>) {
            out.extend_from_slice(&self.windows);
        }
        fn classify(&mut self, _: i64, _: f64) -> VanishDecision {
            VanishDecision::Drop
        }
        fn window_exists(&mut self, _: i64) -> bool {
            true
        }
        fn dock_rect(&mut self, _: &[DisplayInfo]) -> Option<Rect> {
            Some(Rect::new(400.0, 0.0, 480.0, 62.0))
        }
        fn cursor(&mut self) -> (f64, f64) {
            self.cursor
        }
        fn mouse_down(&mut self) -> bool {
            false
        }
        fn typing(&mut self) -> bool {
            false
        }
        fn environment(&mut self) -> Environment {
            Environment::default()
        }
    }

    fn host() -> StillHost {
        StillHost {
            windows: vec![
                WindowInfo::new(1, Rect::new(150.0, 230.0, 480.0, 330.0)),
                WindowInfo::new(2, Rect::new(720.0, 300.0, 420.0, 260.0)),
            ],
            cursor: (600.0, 400.0),
        }
    }

    fn display() -> Vec<DisplayInfo> {
        vec![DisplayInfo::new(1, Rect::new(0.0, 0.0, 1280.0, 760.0))]
    }

    #[test]
    fn snow_piles_up_on_windows_dock_and_ground() {
        let mut h = host();
        let mut m = SnowModel::new(&display(), &mut h, SnowPreset::Storm, 7, 10.0);
        for _ in 0..(60 * 60) {
            m.advance(SnowModel::STEP_DT, &mut h, None);
        }
        assert!(m.displays[0].flakes.count() > 50, "flakes {}", m.displays[0].flakes.count());
        assert!(m.surfaces.total_area() > 1000.0, "area {}", m.surfaces.total_area());
        assert_eq!(m.surfaces.window_count(), 2);
        assert!(m.surfaces.dock().is_some());
        assert!(m.stats.polls > 0 && m.surfaces.skipped_updates() > 0);
    }

    /// FNV-1a, 64 bit, fed whole numbers
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    struct Fnv(u64);

    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    impl Fnv {
        fn new() -> Self {
            Fnv(0xcbf2_9ce4_8422_2325)
        }
        fn u64(&mut self, v: u64) {
            for b in v.to_le_bytes() {
                self.0 = (self.0 ^ b as u64).wrapping_mul(0x0000_0100_0000_01b3);
            }
        }
        fn f64(&mut self, v: f64) {
            self.u64(v.to_bits());
        }
    }

    /// One minute of snow from a fixed seed on the still desktop, then every number that decides
    /// what is drawn, hashed: each flake, each powder grain and every pile's heights.
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    fn pinned_state(preset: SnowPreset) -> u64 {
        let mut h = host();
        let mut m = SnowModel::new(&display(), &mut h, preset, 7, 10.0);
        m.manual_clock = true;
        m.apply(&AppSettings { weather: preset, ..AppSettings::default() });
        for _ in 0..3600 {
            m.advance(SnowModel::STEP_DT, &mut h, None);
        }
        let mut f = Fnv::new();
        for d in &m.displays {
            f.u64(d.flakes.count() as u64);
            for k in d.flakes.flakes() {
                for v in [k.x, k.y, k.vx, k.vy, k.size, k.alpha, k.rot] {
                    f.f64(v);
                }
                for v in [k.kind, k.variant, k.band, k.front as u8] {
                    f.u64(v as u64);
                }
            }
        }
        f.u64(m.powder.count() as u64);
        for g in m.powder.grains() {
            for v in [g.x, g.y, g.size] {
                f.f64(v);
            }
            f.u64(g.kind as u64);
        }
        let piles = m.surfaces.windows().chain(m.surfaces.dock()).chain(m.surfaces.grounds());
        for s in piles {
            f.u64(s.field.count() as u64);
            for v in s.field.h() {
                f.f64(*v);
            }
        }
        f.0
    }

    // Pinned on d45790f: winter must stay bit-for-bit the same. If you change snow on purpose, re-pin.
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    const PINNED_STORM: u64 = 0x4392_1eab_2f66_c339;
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    const PINNED_GENTLE: u64 = 0xbe7a_5c75_330b_7401;

    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    #[test]
    fn winter_state_is_pinned() {
        let now = [pinned_state(SnowPreset::Storm), pinned_state(SnowPreset::Gentle)];
        let again = [pinned_state(SnowPreset::Storm), pinned_state(SnowPreset::Gentle)];
        assert_eq!(now, again, "two runs in one process differ");
        assert_eq!(
            now,
            [PINNED_STORM, PINNED_GENTLE],
            "the state changed: Storm is now {:#018x}, Gentle is now {:#018x}",
            now[0],
            now[1]
        );
    }

    #[test]
    fn fixed_steps_drop_time_after_a_stall() {
        let mut h = host();
        let mut m = SnowModel::new(&display(), &mut h, SnowPreset::Gentle, 7, 10.0);
        m.advance(1.0, &mut h, None);
        assert_eq!(m.stats.steps, 4);
        assert!((m.time() - 4.0 * SnowModel::STEP_DT).abs() < 1e-9);
    }

    #[test]
    fn settings_reach_weather_and_piles() {
        let mut h = host();
        let mut m = SnowModel::new(&display(), &mut h, SnowPreset::Gentle, 7, 10.0);
        let s = AppSettings { weather: SnowPreset::Storm, accumulation: false, max_height: 0.5, ..AppSettings::default() };
        m.apply(&s);
        assert_eq!(m.weather.preset(), SnowPreset::Storm);
        assert_eq!(m.weather.tuning.accumulation, 0.0);
        assert_eq!(m.surfaces.height_scale(), 0.5);
    }

    /// The user's settings with Autumn picked and its tuning changed by `tune`
    fn autumn(tune: impl FnOnce(&mut SeasonTuning)) -> AppSettings {
        let mut s = AppSettings { season: Season::Autumn, ..AppSettings::default() };
        tune(s.season_tuning.get_mut(Season::Autumn).unwrap());
        s
    }

    fn run(m: &mut SnowModel, h: &mut StillHost, seconds: u32) {
        for _ in 0..seconds * 60 {
            m.advance(SnowModel::STEP_DT, h, None);
        }
    }

    #[test]
    fn picking_autumn_swaps_snow_for_leaves_and_back() {
        let mut h = host();
        let mut m = SnowModel::new(&display(), &mut h, SnowPreset::Storm, 7, 10.0);
        let winter = AppSettings { weather: SnowPreset::Storm, ..AppSettings::default() };
        m.apply(&winter);
        run(&mut m, &mut h, 40);
        assert!(m.surfaces.total_area() > 500.0, "snow piled first: {}", m.surfaces.total_area());

        m.apply(&autumn(|_| {}));
        let spec = winter_seasons::spec(Season::Autumn);
        let leaves = spec.fall.unwrap();
        assert_eq!(m.season(), Season::Autumn);
        // The old snow is gone from the ground and the air, and the sky holds leaves at once
        assert_eq!((m.surfaces.total_area(), m.powder.count()), (0.0, 0));
        let sky = &m.displays[0].flakes;
        assert!(sky.fall().is_some() && sky.count() > 30, "{} leaves", sky.count());
        assert!(sky.flakes().iter().all(|f| (f.kind as usize) < leaves.pieces.len()));
        let colours: std::collections::BTreeSet<u8> = sky.flakes().iter().map(|f| f.tint).collect();
        assert!(colours.len() >= 4, "leaves in mixed colours: {colours:?}");
        // Leaves heap lower than snow, and they fall in autumn's own weather
        assert_eq!(m.surfaces.height_scale(), spec.pile_height);
        assert_eq!(m.weather.override_params(), spec.weather.as_ref());
        // What belongs to winter is off
        assert_eq!((m.settings().frost, m.settings().characters, m.play_mode()), (0.0, false, false));

        run(&mut m, &mut h, 60);
        assert!(m.surfaces.total_area() > 0.0, "leaves heap up");
        assert!(m.displays[0].flakes.count() > 30);

        // Back to winter: snow again, on bare ground, piling to the full height
        m.apply(&winter);
        assert_eq!(m.season(), Season::Winter);
        assert_eq!(m.surfaces.total_area(), 0.0);
        let sky = &m.displays[0].flakes;
        assert!(sky.fall().is_none() && sky.count() > 200, "{} flakes", sky.count());
        assert!(sky.flakes().iter().all(|f| f.tint == 0));
        assert_eq!(m.surfaces.height_scale(), 1.0);
        assert!(m.weather.override_params().is_none());
        run(&mut m, &mut h, 30);
        assert!(m.surfaces.total_area() > 300.0);
    }

    #[test]
    fn no_season_leaves_the_sky_empty_and_nothing_piles() {
        let mut h = host();
        let mut m = SnowModel::new(&display(), &mut h, SnowPreset::Storm, 7, 10.0);
        run(&mut m, &mut h, 20);
        m.apply(&AppSettings { season: Season::None, weather: SnowPreset::Storm, ..AppSettings::default() });
        assert_eq!(m.season(), Season::None);
        assert_eq!((m.displays[0].flakes.count(), m.powder.count(), m.surfaces.total_area()), (0, 0, 0.0));
        run(&mut m, &mut h, 30);
        assert_eq!((m.displays[0].flakes.count(), m.powder.count(), m.surfaces.total_area()), (0, 0, 0.0));
        // The clock still runs: the Claude status lights are timed by it
        assert!(m.time() > 49.0);
        // A display that joins has an empty sky too
        m.set_displays(&[DisplayInfo::new(1, Rect::new(0.0, 0.0, 1280.0, 760.0)), DisplayInfo::new(2, Rect::new(1280.0, 0.0, 800.0, 600.0))]);
        run(&mut m, &mut h, 5);
        assert!(m.displays.iter().all(|d| d.flakes.count() == 0));
    }

    #[test]
    fn summer_fireflies_come_out_at_night_and_leave_by_day() {
        let mut h = host();
        let mut m = SnowModel::new(&display(), &mut h, SnowPreset::Storm, 7, 10.0);
        m.apply(&AppSettings { season: Season::Summer, ..AppSettings::default() });
        assert!(m.has_fireflies());
        run(&mut m, &mut h, 20);
        assert_eq!(m.displays[0].fireflies.count(), 0, "none by day");
        m.set_night(true);
        run(&mut m, &mut h, 20);
        assert!(m.displays[0].fireflies.count() >= 5, "{} flies at night", m.displays[0].fireflies.count());
        m.set_night(false);
        run(&mut m, &mut h, 30);
        assert_eq!(m.displays[0].fireflies.count(), 0, "gone by day");
        // Leaving summer takes them all at once
        m.set_night(true);
        run(&mut m, &mut h, 20);
        m.apply(&AppSettings::default());
        assert_eq!(m.displays[0].fireflies.count(), 0);
    }

    #[test]
    fn winter_never_steps_the_fireflies() {
        let mut h = host();
        let mut m = SnowModel::new(&display(), &mut h, SnowPreset::Storm, 7, 10.0);
        m.apply(&AppSettings::default());
        m.set_night(true);
        run(&mut m, &mut h, 20);
        assert!(!m.has_fireflies());
        let f = &m.displays[0].fireflies;
        assert_eq!((f.count(), f.target()), (0, 0));
        assert!(m.fireflies(1).is_empty());
    }

    #[test]
    fn autumn_tuning_reaches_the_weather() {
        let mut h = host();
        let mut m = SnowModel::new(&display(), &mut h, SnowPreset::Gentle, 7, 10.0);
        // Winter set thin and small, so anything carried over from it would show
        m.apply(&AppSettings { density: 0.3, flake_size: 0.6, ..AppSettings::default() });
        let user = autumn(|t| *t = SeasonTuning { amount: 1.8, size: 1.5, speed: 0.6, wind: 1.7, piles: true, lights: true });
        m.apply(&user);
        assert_eq!(m.weather.tuning, WeatherTuning { density: 1.8, flake_size: 1.5, fall_speed: 0.6, wind: 1.7, accumulation: 1.0 });
        let base = winter_seasons::spec(Season::Autumn).weather.unwrap();
        let now = m.weather.effective();
        assert_eq!(now.size_scale, 1.5);
        assert!((now.fall_speed - base.fall_speed * 0.6).abs() < 1e-12);
        assert!((now.gust - base.gust * 1.7).abs() < 1e-9);
        assert_eq!(m.settings().lights, LightMode::Harvest);

        // The sky that was filled at the switch already has that amount and that size
        let sky = &m.displays[0].flakes;
        let wanted = sky.target_count(&m.displays[0].env, &now);
        assert!((sky.count() as f64 - wanted).abs() <= 1.0, "{} leaves, the weather wants {wanted:.1}", sky.count());
        let plain = {
            let mut other = SnowModel::new(&display(), &mut h, SnowPreset::Gentle, 7, 10.0);
            other.apply(&autumn(|_| {}));
            let sky = &other.displays[0].flakes;
            (sky.count(), sky.flakes().iter().map(|f| f.size).sum::<f64>() / sky.count() as f64)
        };
        let mean = sky.flakes().iter().map(|f| f.size).sum::<f64>() / sky.count() as f64;
        assert!(sky.count() as f64 > 1.6 * plain.0 as f64, "{} leaves against {} at the middle setting", sky.count(), plain.0);
        assert!(mean > 1.35 * plain.1, "leaves of {mean:.1} px against {:.1} px", plain.1);

        // Piles switched off: leaves still fall and nothing gathers
        m.apply(&autumn(|t| {
            t.piles = false;
            t.lights = false;
        }));
        assert_eq!(m.weather.tuning.accumulation, 0.0);
        run(&mut m, &mut h, 40);
        assert_eq!(m.surfaces.total_area(), 0.0);
        assert!(m.displays[0].flakes.landed() > 0);
        assert_eq!(m.settings().lights, LightMode::Off);
    }

    #[test]
    fn a_display_that_joins_in_autumn_gets_leaves() {
        let mut h = host();
        let mut m = SnowModel::new(&display(), &mut h, SnowPreset::Gentle, 7, 10.0);
        m.apply(&autumn(|_| {}));
        run(&mut m, &mut h, 2);
        m.set_displays(&[DisplayInfo::new(1, Rect::new(0.0, 0.0, 1280.0, 760.0)), DisplayInfo::new(2, Rect::new(1280.0, 0.0, 800.0, 600.0))]);
        let second = &m.displays[1].flakes;
        assert!(second.fall().is_some() && second.count() > 10, "{} pieces on the new display", second.count());
        // Leaves come in several colours; snow has only colour 0
        assert!(second.flakes().iter().any(|f| f.tint > 0));
    }

    #[test]
    fn flyover_crosses_and_ends() {
        let mut h = host();
        let mut m = SnowModel::new(&display(), &mut h, SnowPreset::Gentle, 7, 10.0);
        m.start_flyover();
        assert!(m.festive.flyover_active());
        for _ in 0..(60 * 12) {
            m.advance(SnowModel::STEP_DT, &mut h, None);
        }
        assert!(!m.festive.flyover_active());
    }

    #[test]
    fn events_run() {
        let mut h = host();
        let mut m = SnowModel::new(&display(), &mut h, SnowPreset::Gentle, 7, 10.0);
        m.trigger(AtmosEvent::Formation);
        assert!(m.powder.count() >= 20);
        for e in AtmosEvent::ALL {
            m.trigger(e);
            for _ in 0..30 {
                m.advance(SnowModel::STEP_DT, &mut h, None);
            }
        }
    }

    struct CountAudio(u32, u32);
    impl AudioOut for CountAudio {
        fn update(&mut self, _: f64, _: f64, e: Option<BellEvent>, _: f64) {
            self.0 += 1;
            if e.is_some() {
                self.1 += 1;
            }
        }
        fn running(&self) -> bool {
            false
        }
    }

    #[test]
    fn sleigh_trail_and_bells_follow_the_cursor() {
        let mut h = host();
        let mut m = SnowModel::new(&display(), &mut h, SnowPreset::Gentle, 7, 10.0);
        let s = AppSettings {
            companion: CursorPreset::Sleigh,
            trail: TrailStyle::Festive,
            bells: true,
            ..AppSettings::default()
        };
        m.apply(&s);
        let mut audio = CountAudio(0, 0);
        for i in 0..240 {
            h.cursor = (100.0 + (i % 120) as f64 * 9.0, 400.0);
            m.advance(SnowModel::STEP_DT, &mut h, Some(&mut audio));
        }
        assert!(m.festive.companion_alpha() > 0.9);
        assert!(m.powder.count() > 3, "trail {}", m.powder.count());
        assert_eq!(audio.0, 240);
        assert!(audio.1 > 0, "no bells rang");
    }

    #[test]
    fn muted_bells_stay_silent() {
        let mut h = host();
        let mut m = SnowModel::new(&display(), &mut h, SnowPreset::Gentle, 7, 10.0);
        let s = AppSettings { companion: CursorPreset::Sleigh, bells: true, muted: true, ..AppSettings::default() };
        m.apply(&s);
        let mut audio = CountAudio(0, 0);
        for i in 0..240 {
            h.cursor = (100.0 + (i % 120) as f64 * 9.0, 400.0);
            m.advance(SnowModel::STEP_DT, &mut h, Some(&mut audio));
        }
        assert_eq!(audio.0, 0);
    }

    #[test]
    fn displays_keep_their_snowballs_when_moved() {
        let mut h = host();
        let mut m = SnowModel::new(&display(), &mut h, SnowPreset::Gentle, 7, 10.0);
        m.set_play_mode(true);
        assert!(m.displays[0].play.enabled());
        m.set_displays(&[DisplayInfo::new(1, Rect::new(0.0, 0.0, 1440.0, 900.0))]);
        assert!(m.displays[0].play.enabled());
        m.set_displays(&[
            DisplayInfo::new(1, Rect::new(0.0, 0.0, 1440.0, 900.0)),
            DisplayInfo::new(2, Rect::new(1440.0, 0.0, 800.0, 600.0)),
        ]);
        assert_eq!(m.displays.len(), 2);
        assert!(m.displays[1].play.enabled());
    }
}
