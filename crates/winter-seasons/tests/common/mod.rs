#![allow(dead_code)]
//! A small world for testing a season, shared by every season's test file.
//!
//! It runs a season's real numbers (`winter_seasons::spec`) through the same parts the app uses, in
//! the same order as the app's model: the season's weather, the wind, a `FlakeSystem` set to the
//! season's pieces, and a `SurfaceManager` with a ground, one window and a Dock. It is to the
//! seasons what `winter-core/tests/common/mod.rs` is to snow.
//!
//! Also here: checks every season's look should pass ([`check_look`]), a way to follow single pieces
//! through the air ([`Tracks`]), and a sheet of a season's pictures to look at ([`sheet`]).

use std::collections::HashMap;

use winter_core::*;
use winter_render::looks::{PieceLook, SeasonLook};
use winter_render::{builtin, RecordingSink, Sprite, SpriteSink, NO_SLOT};
use winter_seasons::SeasonSpec;

pub const DT: f64 = 1.0 / 60.0;
/// The screen every test uses: the size the seasons' numbers are written for
pub const WIDTH: f64 = 1440.0;
pub const HEIGHT: f64 = 900.0;
/// The one window: its top edge is 600 points up, clear of the Dock
pub const WINDOW: Rect = Rect::new(240.0, 300.0, 460.0, 300.0);
pub const WINDOW_ID: i64 = 11;
pub const DOCK: Rect = Rect::new(820.0, 0.0, 440.0, 62.0);

fn keep(_: i64, _: f64) -> VanishDecision {
    VanishDecision::Keep
}

pub struct World {
    pub spec: &'static SeasonSpec,
    pub surfaces: SurfaceManager,
    pub wind: WindField,
    pub weather: Weather,
    pub flakes: FlakeSystem,
    pub powder: PowderSystem,
    pub env: FlakeEnvironment,
    pub windows: Vec<WindowInfo>,
    pub time: f64,
    settle: f64,
}

impl World {
    /// The season on a desktop with a window and a Dock
    pub fn new(season: Season, seed: u64) -> Self {
        let mut w = Self::open_sky(season, seed);
        w.windows = vec![WindowInfo::new(WINDOW_ID, WINDOW)];
        w.surfaces.update(&w.windows, DT, 0.0, &mut w.powder, keep);
        w.surfaces.set_dock(Some(DOCK), &mut w.powder, 0.0);
        w
    }

    /// The season over a bare screen: only the ground to land on
    pub fn open_sky(season: Season, seed: u64) -> Self {
        let spec = winter_seasons::spec(season);
        let displays = [DisplayInfo::new(1, Rect::new(0.0, 0.0, WIDTH, HEIGHT))];
        let mut surfaces = SurfaceManager::new(&displays, seed);
        surfaces.corner_radius = 16.0;
        // As the model does: a season's heaps are a share of the snow maximum
        surfaces.set_height_scale(spec.pile_height.max(0.05));
        let mut weather = Weather::new(SnowPreset::Gentle, seed ^ 0x2);
        weather.set_override(spec.weather, true);
        // The app gives a display of this size room for this many pieces
        let capacity = 2600usize.min(300 + (WIDTH * HEIGHT / WeatherParams::REFERENCE_AREA * 1000.0) as usize);
        let mut flakes = FlakeSystem::new(capacity, seed);
        flakes.set_fall(spec.fall);
        let mut env = FlakeEnvironment::new(WIDTH, HEIGHT);
        env.foreground_fraction = spec.fall.map_or(0.25, |f| f.front);
        World {
            spec,
            surfaces,
            wind: WindField::new(WIDTH, HEIGHT, seed ^ 0x1),
            weather,
            flakes,
            powder: PowderSystem::new(2400, seed ^ 0x4),
            env,
            windows: Vec::new(),
            time: 0.0,
            settle: 0.0,
        }
    }

    /// The user's settings for the season, as the model hands them to the weather
    pub fn tune(&mut self, t: SeasonTuning) {
        self.weather.tuning = WeatherTuning {
            density: t.amount,
            flake_size: t.size,
            fall_speed: t.speed,
            wind: t.wind,
            accumulation: if t.piles { 1.0 } else { 0.0 },
        };
    }

    /// Fill the sky as the model does when a season starts
    pub fn populate(&mut self) {
        let w = self.weather.effective();
        self.flakes.populate(&self.env, &w, &self.surfaces);
    }

    /// One step of the model's loop
    pub fn step(&mut self) {
        self.time += DT;
        if !self.windows.is_empty() {
            self.surfaces.update(&self.windows, DT, self.time, &mut self.powder, keep);
        }
        self.weather.step(DT);
        self.wind.update(self.time, DT, self.weather.wind());
        let w = self.weather.effective();
        self.flakes.step(DT, &self.env, &self.wind, &mut self.surfaces, &w);
        for (x, y) in self.flakes.drain_landings() {
            self.powder.emit_splash(x, y);
        }
        self.powder.step(DT, self.time, &self.wind, &mut self.surfaces);
        self.settle += DT;
        if self.settle >= 1.0 / 15.0 {
            self.surfaces.settle(self.settle, 0.0, 0.0);
            self.settle = 0.0;
        }
    }

    pub fn run(&mut self, seconds: f64) {
        self.run_each(seconds, |_| {});
    }

    /// Run, and look at the world after every step
    pub fn run_each(&mut self, seconds: f64, mut each: impl FnMut(&World)) {
        for _ in 0..(seconds / DT).round() as u64 {
            self.step();
            each(self);
        }
    }

    /// How many pieces the weather wants in the air right now
    pub fn target(&self) -> f64 {
        self.flakes.target_count(&self.env, &self.weather.effective())
    }

    pub fn ground(&self) -> &SnowField {
        &self.surfaces.ground().field
    }
    pub fn window(&self) -> &SnowField {
        &self.surfaces.surface(WINDOW_ID).expect("the world has a window").field
    }
    pub fn dock(&self) -> &SnowField {
        &self.surfaces.dock().expect("the world has a Dock").field
    }
}

/// The highest point of a pile
pub fn tallest(field: &SnowField) -> f64 {
    field.h().iter().copied().fold(0.0, f64::max)
}

// MARK: Following single pieces

/// What one piece did while it was watched
#[derive(Clone, Debug, Default)]
pub struct Track {
    pub kind: u8,
    pub size: f64,
    /// Seconds it was watched
    pub seconds: f64,
    /// Where it was first and last seen
    pub first: (f64, f64),
    pub last: (f64, f64),
    /// How often its sideways speed changed direction
    pub turns: u32,
    /// The longest unbroken time it moved upward, seconds
    pub longest_rise: f64,
    /// Every position, when the tracks were asked to keep them: (time, x, y, turn in radians, phase)
    pub path: Vec<(f64, f64, f64, f64, f64)>,
    rising: f64,
    last_vx: f64,
}

/// Follows every piece in the air from step to step. A flake has no name, so a piece is known by
/// three numbers it is given when it appears and keeps for life.
#[derive(Default)]
pub struct Tracks {
    pub by_piece: HashMap<(u64, u64, u64), Track>,
    /// Keep every position (for drawing a path); off, only the summary is kept
    pub keep_paths: bool,
}

impl Tracks {
    /// Call after every step
    pub fn watch(&mut self, world: &World) {
        for f in world.flakes.flakes() {
            let key = (f.terminal.to_bits(), f.flutter_amp.to_bits(), f.flutter_freq.to_bits());
            let t = self.by_piece.entry(key).or_insert_with(|| Track {
                kind: f.kind,
                size: f.size,
                first: (f.x, f.y),
                last_vx: f.vx,
                ..Track::default()
            });
            t.seconds += DT;
            // A piece that left one side of the screen and came back on the other did not turn
            if (f.x - t.last.0).abs() < 200.0 && f.vx * t.last_vx < 0.0 {
                t.turns += 1;
            }
            if f.vx != 0.0 {
                t.last_vx = f.vx;
            }
            t.rising = if f.vy > 0.0 { t.rising + DT } else { 0.0 };
            t.longest_rise = t.longest_rise.max(t.rising);
            t.last = (f.x, f.y);
            if self.keep_paths {
                t.path.push((world.time, f.x, f.y, f.rot, f.phase));
            }
        }
    }

    /// The pieces that were watched for at least `seconds`
    pub fn watched_for(&self, seconds: f64) -> Vec<&Track> {
        self.by_piece.values().filter(|t| t.seconds >= seconds).collect()
    }
}

// MARK: The look

/// A sink that keeps the pictures it is given, so they can be looked at
#[derive(Default)]
pub struct KeepingSink {
    /// (name, width, height, premultiplied pixels), in slot order after the built-in snow art
    pub pictures: Vec<(String, u32, u32, Vec<u8>)>,
}

impl SpriteSink for KeepingSink {
    fn push(&mut self, _: Sprite) {}
    fn atlas_slot(&mut self, key: &str, w: u32, h: u32, rgba: &[u8]) -> u16 {
        assert_eq!(rgba.len(), (w * h * 4) as usize, "wrong number of bytes for {key}");
        let at = match self.pictures.iter().position(|p| p.0 == key) {
            Some(i) => i,
            None => {
                self.pictures.push((key.to_string(), w, h, rgba.to_vec()));
                self.pictures.len() - 1
            }
        };
        (at + builtin::COUNT as usize) as u16
    }
}

impl KeepingSink {
    pub fn picture(&self, slot: u16) -> Option<&(String, u32, u32, Vec<u8>)> {
        (slot as usize).checked_sub(builtin::COUNT as usize).and_then(|i| self.pictures.get(i))
    }
}

/// Every picture a piece look can ask for was given to the sink
#[track_caller]
fn check_piece_look(name: &str, look: &PieceLook, sink: &RecordingSink) {
    assert!(look.variants >= 1, "{name}: no pictures");
    assert!((1..=8).contains(&look.tints), "{name}: {} colours", look.tints);
    assert!(look.scale > 0.0 && look.aspect > 0.0, "{name}: no size");
    let end = builtin::COUNT as usize + sink.slots.len();
    for v in 0..look.variants {
        let slot = look.slot(v);
        assert!(slot != NO_SLOT && (builtin::COUNT as usize..end).contains(&(slot as usize)), "{name}: picture {v} is slot {slot}, not one of the season's");
    }
}

/// What must hold for any season's look: every kind of piece the numbers can make has its
/// pictures and colours in the look, and every picture the look names was really put in the atlas.
#[track_caller]
pub fn check_look(spec: &SeasonSpec, look: &SeasonLook, sink: &RecordingSink) {
    let fall = spec.fall.expect("the season has something that falls");
    assert!((1..=FallSpec::MAX_PIECES).contains(&fall.pieces.len()), "{} kinds of piece", fall.pieces.len());
    for (kind, piece) in fall.used_pieces().iter().enumerate() {
        let drawn = &look.pieces[kind];
        check_piece_look(&format!("piece {kind}"), drawn, sink);
        assert!(piece.variants >= 1 && piece.variants <= drawn.variants, "piece {kind}: the numbers pick from {} pictures, the look has {}", piece.variants, drawn.variants);
        assert!(piece.tints >= 1 && piece.tints <= drawn.tints, "piece {kind}: the numbers pick from {} colours, the look has {}", piece.tints, drawn.tints);
    }
    check_piece_look("shed", &look.shed, sink);
    check_piece_look("splash", &look.splash, sink);
    match &look.pile {
        Some(pile) => {
            assert!(spec.pile_height > 0.0, "a pile look, but the season never piles");
            assert!((1..=4).contains(&pile.variants) && (1..=8).contains(&pile.tints));
            let end = builtin::COUNT as usize + sink.slots.len();
            for slot in &pile.slots[..pile.variants as usize] {
                assert!((builtin::COUNT as usize..end).contains(&(*slot as usize)), "pile picture in slot {slot}");
            }
            assert!(pile.piece > 0.0 && (0.0..=1.0).contains(&pile.squash) && (0.0..=1.0).contains(&pile.cover));
        }
        None => assert!(fall.landing != Landing::Pile, "pieces pile up, but there is no pile look"),
    }
}

/// Every piece in the air uses a kind, a picture and a colour the look has
#[track_caller]
pub fn check_pieces_in_the_air(world: &World, look: &SeasonLook) {
    let kinds = world.spec.fall.map_or(0, |f| f.used_pieces().len());
    for f in world.flakes.flakes() {
        assert!((f.kind as usize) < kinds, "kind {} of {kinds}", f.kind);
        let drawn = &look.pieces[f.kind as usize];
        assert!(f.variant < drawn.variants, "kind {}: picture {} of {}", f.kind, f.variant, drawn.variants);
        assert!(f.tint < drawn.tints, "kind {}: colour {} of {}", f.kind, f.tint, drawn.tints);
    }
}

// MARK: A sheet of the pictures

/// Write `<dir>/<name>-sheet.png`: every picture the season put in the atlas, one row for each, in
/// every colour of `colours`, over `background`. Each is shown at the size it is drawn and, beside
/// that, enlarged eight times with no smoothing. For looking at, not for checking.
pub fn sheet(dir: &std::path::Path, name: &str, sink: &KeepingSink, colours: &[[u8; 3]], background: [u8; 3]) {
    const ZOOM: usize = 8;
    let side = sink.pictures.iter().map(|p| p.1.max(p.2) as usize).max().unwrap_or(1);
    let (cell_w, cell_h) = (side + 8 + side * ZOOM + 16, side * ZOOM + 8);
    let (w, h) = (colours.len().max(1) * cell_w + 8, sink.pictures.len() * cell_h + 8);
    let mut out = vec![0u8; w * h * 4];
    for px in out.chunks_exact_mut(4) {
        px.copy_from_slice(&[background[0], background[1], background[2], 255]);
    }
    let mut put = |x: usize, y: usize, src: &[u8], tint: [u8; 3]| {
        if x >= w || y >= h {
            return;
        }
        let d = &mut out[(y * w + x) * 4..][..3];
        let keep = 255 - src[3] as u32;
        for k in 0..3 {
            let s = src[k] as u32 * tint[k] as u32 / 255;
            d[k] = (s + (d[k] as u32 * keep + 127) / 255).min(255) as u8;
        }
    };
    for (pi, (_, pw, ph, rgba)) in sink.pictures.iter().enumerate() {
        for (ci, tint) in colours.iter().enumerate() {
            let (x0, y0) = (8 + ci * cell_w, 8 + pi * cell_h);
            for y in 0..*ph as usize {
                for x in 0..*pw as usize {
                    let src = &rgba[(y * *pw as usize + x) * 4..][..4];
                    put(x0 + x, y0 + y, src, *tint);
                    for zy in 0..ZOOM {
                        for zx in 0..ZOOM {
                            put(x0 + side + 8 + x * ZOOM + zx, y0 + y * ZOOM + zy, src, *tint);
                        }
                    }
                }
            }
        }
    }
    std::fs::create_dir_all(dir).expect("the sheet's folder");
    let path = dir.join(format!("{name}-sheet.png"));
    std::fs::write(&path, winter_render::png::encode_rgba(w as u32, h as u32, &out)).expect("writing the sheet");
    println!("wrote {}", path.display());
}
