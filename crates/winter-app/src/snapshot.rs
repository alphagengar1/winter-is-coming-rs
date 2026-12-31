//! Picture-taking mode: `--snapshot DIR [name ...] [--settings FILE] [--scale N]`.
//!
//! Runs a scripted scene through the real model for a fixed number of steps, draws one frame with the
//! real Metal shaders into a texture (nothing goes on screen), lays it over a made-up desktop and
//! writes `DIR/<name>.png`. The same build and the same scene give the same file, byte for byte, so
//! two builds can be compared picture by picture.
//!
//! To add a scene, add one entry to [`scenes`]. Every season other than winter gets its three
//! scenes from its own numbers ([`season_scenes`]), so a new season needs no change here.
//!
//! `--scale N` writes each picture N times as large, every pixel a square of N by N, as
//! `DIR/<name>@Nx.png`, to see exactly what was drawn. The hash that is printed is always that of
//! the picture at its real size.

#![cfg_attr(not(target_os = "macos"), allow(dead_code))]

use winter_core::{AppSettings, DisplayInfo, Rect, Season, SnowPreset, Theme, VanishDecision, WindowInfo};

use crate::model::{CursorScript, Environment, Host, SnowModel};

/// The one display's id in a scene
const DISPLAY_ID: i64 = 1;
/// Window corner radius the snow line follows (the macOS 26 value, see `corner_radius` in `mac/app.rs`)
const CORNER_RADIUS: f64 = 16.0;
/// Height of a made-up window's title bar (pt)
const TITLE_BAR: f64 = 28.0;

/// One scripted picture: what is on the desktop, which settings, and for how long it snows
pub struct Scene {
    pub name: &'static str,
    pub settings: AppSettings,
    /// Display size in points. One display at the origin, drawn at one pixel per point.
    pub size: (f64, f64),
    /// Light desktop (snow is tinted for it) or dark
    pub light: bool,
    /// Front to back, in global points (y up). They stay put for the whole run.
    pub windows: Vec<WindowInfo>,
    /// Where the Dock is, or no Dock
    pub dock: Option<Rect>,
    /// Simulated time before the picture is taken
    pub seconds: f64,
    /// Moves the cursor (time, parameter) -> position; `None` leaves the cursor out of the scene
    pub cursor: Option<(CursorScript, f64)>,
    /// Menu bar height (pt); the lights hang just below it
    pub menu_bar: f64,
    pub seed: u64,
}

impl Scene {
    /// A dark 1440 x 900 desktop with two windows and a Dock; change what differs with `..`
    fn new(name: &'static str, settings: AppSettings, seconds: f64, seed: u64) -> Self {
        Scene {
            name,
            settings,
            size: (1440.0, 900.0),
            light: false,
            windows: windows(&[(140.0, 330.0, 300.0, 320.0), (620.0, 250.0, 560.0, 400.0)]),
            dock: Some(Rect::new(400.0, 0.0, 640.0, 62.0)),
            seconds,
            cursor: None,
            menu_bar: 33.0,
            seed,
        }
    }

    pub fn display(&self) -> Rect {
        Rect::new(0.0, 0.0, self.size.0, self.size.1)
    }
}

/// Windows from (x, y, width, height), front to back, numbered from 1
fn windows(rects: &[(f64, f64, f64, f64)]) -> Vec<WindowInfo> {
    rects.iter().enumerate().map(|(i, r)| WindowInfo::new(i as i64 + 1, Rect::new(r.0, r.1, r.2, r.3))).collect()
}

/// The cursor goes round a slow circle of radius `r` in the middle of the display, a lap in about six
/// seconds: fast enough that the sleigh leaves a trail
fn circle(t: f64, r: f64) -> (f64, f64) {
    (720.0 + r * t.cos(), 470.0 + r * t.sin())
}

/// Every scene, in the order they are drawn. `saved` is the settings file given with `--settings`;
/// the scene that shows it exists only then.
pub fn scenes(saved: Option<&AppSettings>) -> Vec<Scene> {
    let default = AppSettings::default();
    let mut list = vec![
        Scene::new("winter-gentle", default.clone(), 150.0, 11),
        Scene {
            // The window in front covers the right part of the second window's top edge
            windows: windows(&[(700.0, 300.0, 400.0, 480.0), (500.0, 380.0, 360.0, 300.0), (110.0, 210.0, 300.0, 220.0)]),
            ..Scene::new("winter-storm", AppSettings { weather: SnowPreset::Storm, ..default.clone() }, 120.0, 12)
        },
        Scene {
            light: true,
            windows: windows(&[(200.0, 380.0, 420.0, 300.0), (760.0, 200.0, 480.0, 420.0)]),
            ..Scene::new("winter-light", default.clone(), 150.0, 13)
        },
        Scene {
            cursor: Some((circle, 300.0)),
            ..Scene::new("winter-festive", AppSettings { frost: 1.0, ..Theme::SantasWorkshop.apply(&default) }, 90.0, 14)
        },
    ];
    if let Some(s) = saved {
        list.push(Scene::new("winter-saved", s.clone(), 150.0, 15));
    }
    for season in Season::ALL {
        list.extend(season_scenes(season));
    }
    list
}

/// The names of a season's three scenes: the season itself, on a light desktop, and with full heaps
fn season_names(season: Season) -> Option<[&'static str; 3]> {
    Some(match season {
        Season::None | Season::Winter => return None,
        Season::Autumn => ["autumn", "autumn-light", "autumn-heap"],
        Season::Spring => ["spring", "spring-light", "spring-heap"],
        Season::Summer => ["summer", "summer-light", "summer-heap"],
        Season::Rain => ["rain", "rain-light", "rain-heap"],
        Season::Confetti => ["confetti", "confetti-light", "confetti-heap"],
        Season::Halloween => ["halloween", "halloween-light", "halloween-heap"],
        Season::Valentines => ["valentines", "valentines-light", "valentines-heap"],
        Season::NewYear => ["new-year", "new-year-light", "new-year-heap"],
    })
}

/// How long the heap scene runs, at twice the usual amount: long enough for every heap to fill
const HEAP_SECONDS: f64 = 900.0;

/// The three scenes of a season other than winter, all on the usual desktop with that season
/// picked and its lights on: after two and a half minutes on a dark desktop, the same on a light
/// desktop, and after a long, thick fall, when the heaps are full. Nothing here is written for one
/// season: what falls, how it piles and which lights hang come from the season's own numbers.
/// Winter and "no season" have none (winter's scenes are listed by hand above).
fn season_scenes(season: Season) -> Vec<Scene> {
    let Some([plain, light, heap]) = season_names(season) else { return Vec::new() };
    let mut settings = AppSettings { season, ..AppSettings::default() };
    if let Some(tuning) = settings.season_tuning.get_mut(season) {
        tuning.lights = true;
    }
    let mut thick = settings.clone();
    if let Some(tuning) = thick.season_tuning.get_mut(season) {
        tuning.amount = 2.0;
    }
    // Seeds from 100 up, three to a season, clear of winter's
    let seed = 100 + 3 * season.index() as u64;
    vec![
        Scene::new(plain, settings.clone(), 150.0, seed),
        Scene { light: true, ..Scene::new(light, settings, 150.0, seed + 1) },
        Scene::new(heap, thick, HEAP_SECONDS, seed + 2),
    ]
}

/// A desktop that never changes: the scene's windows and Dock, nobody at the keyboard
pub struct ScriptedHost {
    pub windows: Vec<WindowInfo>,
    pub dock: Option<Rect>,
    pub cursor: (f64, f64),
}

impl ScriptedHost {
    pub fn new(scene: &Scene) -> Self {
        ScriptedHost { windows: scene.windows.clone(), dock: scene.dock, cursor: (scene.size.0 / 2.0, scene.size.1 / 2.0) }
    }
}

impl Host for ScriptedHost {
    fn windows(&mut self, out: &mut Vec<WindowInfo>) {
        out.extend_from_slice(&self.windows);
    }
    fn classify(&mut self, _: i64, _: f64) -> VanishDecision {
        VanishDecision::Drop // never asked: no window ever leaves
    }
    fn window_exists(&mut self, _: i64) -> bool {
        true
    }
    fn dock_rect(&mut self, _: &[DisplayInfo]) -> Option<Rect> {
        self.dock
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

/// Build the scene's model and let it snow for the scene's time, one fixed step at a time
pub fn simulate(scene: &Scene) -> SnowModel {
    let displays = [DisplayInfo::new(DISPLAY_ID, scene.display())];
    let mut host = ScriptedHost::new(scene);
    let mut m = SnowModel::new(&displays, &mut host, scene.settings.weather, scene.seed, CORNER_RADIUS);
    m.manual_clock = true;
    m.force_light_background = Some(scene.light);
    m.track_dock = scene.dock.is_some();
    m.cursor_script = scene.cursor;
    m.apply(&scene.settings);
    // A season with fireflies is pictured at night, two and a half minutes in, so they are out
    m.set_night(m.has_fireflies());
    let steps = (scene.seconds / SnowModel::STEP_DT).round() as u64;
    for _ in 0..steps {
        m.advance(SnowModel::STEP_DT, &mut host, None);
    }
    m
}

// MARK: The made-up desktop

/// Colours of the desktop under the snow
struct Look {
    background: [u8; 3],
    menu_bar: [u8; 3],
    window: [u8; 3],
    title_bar: [u8; 3],
    dock: [u8; 3],
}

const DARK: Look =
    Look { background: [24, 27, 36], menu_bar: [36, 39, 49], window: [44, 47, 56], title_bar: [60, 63, 73], dock: [58, 61, 72] };
const LIGHT: Look = Look {
    background: [226, 230, 236],
    menu_bar: [240, 242, 245],
    window: [250, 250, 251],
    title_bar: [212, 215, 221],
    dock: [196, 200, 208],
};

/// An opaque RGBA8 picture, top row first
pub struct Picture {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

impl Picture {
    fn filled(width: usize, height: usize, colour: [u8; 3]) -> Self {
        let mut rgba = Vec::with_capacity(width * height * 4);
        for _ in 0..width * height {
            rgba.extend_from_slice(&[colour[0], colour[1], colour[2], 255]);
        }
        Picture { width, height, rgba }
    }

    /// Fill the rounded rectangle `shape` where it lies inside `clip`, with soft edges. Both are in
    /// picture pixels, y down.
    fn round_rect(&mut self, shape: (f64, f64, f64, f64), radius: f64, clip: (f64, f64, f64, f64), colour: [u8; 3]) {
        let (x, y, w, h) = shape;
        let r = radius.min(w / 2.0).min(h / 2.0);
        let (mid_x, mid_y) = (x + w / 2.0, y + h / 2.0);
        let x0 = clip.0.max(x).floor().max(0.0) as usize;
        let y0 = clip.1.max(y).floor().max(0.0) as usize;
        let x1 = ((clip.0 + clip.2).min(x + w).ceil().max(0.0) as usize).min(self.width);
        let y1 = ((clip.1 + clip.3).min(y + h).ceil().max(0.0) as usize).min(self.height);
        for py in y0..y1 {
            for px in x0..x1 {
                // Distance from the pixel's centre to the shape's edge (negative inside)
                let qx = (px as f64 + 0.5 - mid_x).abs() - (w / 2.0 - r);
                let qy = (py as f64 + 0.5 - mid_y).abs() - (h / 2.0 - r);
                let d = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r;
                let cover = (0.5 - d).clamp(0.0, 1.0);
                if cover <= 0.0 {
                    continue;
                }
                let p = &mut self.rgba[(py * self.width + px) * 4..][..3];
                for (d, c) in p.iter_mut().zip(colour) {
                    *d = (*d as f64 + (c as f64 - *d as f64) * cover).round() as u8;
                }
            }
        }
    }

    /// Lay a premultiplied RGBA8 picture `src` (`src_w` wide, top row first) over this one, its
    /// top-left corner at (`x0`, `y0`)
    pub fn over(&mut self, src: &[u8], src_w: usize, x0: usize, y0: usize) {
        if src_w == 0 {
            return;
        }
        for (row, line) in src.chunks_exact(src_w * 4).enumerate() {
            let y = y0 + row;
            if y >= self.height {
                break;
            }
            for (col, s) in line.chunks_exact(4).enumerate() {
                let x = x0 + col;
                if x >= self.width || s[3] == 0 && s[0] == 0 && s[1] == 0 && s[2] == 0 {
                    continue;
                }
                let d = &mut self.rgba[(y * self.width + x) * 4..][..3];
                let keep = 255 - s[3] as u32;
                for (d, s) in d.iter_mut().zip(s) {
                    *d = (*s as u32 + (*d as u32 * keep + 127) / 255).min(255) as u8;
                }
            }
        }
    }

    /// The same picture `n` times as large, every pixel a square of `n` by `n`: no smoothing
    pub fn enlarged(&self, n: usize) -> Picture {
        let n = n.max(1);
        let mut rgba = Vec::with_capacity(self.rgba.len() * n * n);
        for row in self.rgba.chunks_exact(self.width * 4) {
            let start = rgba.len();
            for px in row.chunks_exact(4) {
                for _ in 0..n {
                    rgba.extend_from_slice(px);
                }
            }
            for _ in 1..n {
                rgba.extend_from_within(start..start + self.width * n * 4);
            }
        }
        Picture { width: self.width * n, height: self.height * n, rgba }
    }

    /// FNV-1a, 64 bit, over every byte
    pub fn fnv1a64(&self) -> u64 {
        self.rgba.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ *b as u64).wrapping_mul(0x0000_0100_0000_01b3))
    }
}

/// The desktop the snow is shown on: a flat background, the windows back to front as rounded
/// rectangles with a title bar, the Dock as a rounded bar, and the menu bar along the top
pub fn desktop(scene: &Scene) -> Picture {
    let look = if scene.light { &LIGHT } else { &DARK };
    let (w, h) = (scene.size.0.round() as usize, scene.size.1.round() as usize);
    let mut p = Picture::filled(w, h, look.background);
    // Global points have y up; picture rows run down from the display's top edge
    let flip = |r: Rect| (r.min_x, scene.size.1 - r.max_y(), r.width, r.height);
    for win in scene.windows.iter().rev() {
        let shape = flip(win.rect);
        p.round_rect(shape, CORNER_RADIUS, shape, look.window);
        p.round_rect(shape, CORNER_RADIUS, (shape.0, shape.1, shape.2, TITLE_BAR.min(shape.3)), look.title_bar);
    }
    if let Some(d) = scene.dock {
        let shape = flip(d);
        p.round_rect(shape, CORNER_RADIUS, shape, look.dock);
    }
    let bar = (0.0, 0.0, scene.size.0, scene.menu_bar);
    p.round_rect(bar, 0.0, bar, look.menu_bar);
    p
}

// MARK: Drawing and the command line

#[cfg(target_os = "macos")]
mod metal {
    use std::path::Path;

    use winter_core::AppSettings;
    use winter_festive::{DisplayView, FestiveArt, StatusGlow};
    use winter_play::PlayArt;
    use winter_render::{DisplayRenderer, Gpu, Image};

    use super::{desktop, scenes, simulate, Picture, Scene, DISPLAY_ID};
    use crate::mac::strip_rect;
    use crate::model::SnowModel;

    fn view<'a>(scene: &Scene, model: &'a SnowModel) -> DisplayView<'a> {
        DisplayView {
            display_id: DISPLAY_ID,
            display: scene.display(),
            top_inset: scene.menu_bar,
            time: model.time(),
            settings: model.settings(),
            surfaces: &model.surfaces,
            wind: &model.wind,
            status: StatusGlow::None,
            alert_age: f64::INFINITY,
        }
    }

    /// One frame of the model as `App::frame` draws it, off screen: the overlay, and the lights
    /// band at the top that the app draws into a layer of its own
    fn draw(scene: &Scene, model: &mut SnowModel) -> Result<(Image, Image), String> {
        let mut gpu = Gpu::new()?;
        let display = scene.display();
        let band = strip_rect(display, scene.menu_bar);
        let mut overlay = DisplayRenderer::new(&gpu, display, 1.0);
        let mut strip = DisplayRenderer::new(&gpu, band, 1.0);
        let mut festive_art = None;
        let mut play_art = None;
        let mut taken = None;
        // Twice, keeping the second: the art is put into the atlas while the first frame is built
        for _ in 0..2 {
            let light = model.light_background();
            let mut f = overlay.begin(&mut gpu);
            let festive = *festive_art.get_or_insert_with(|| FestiveArt::register(&mut f));
            let play = play_art.get_or_insert_with(|| PlayArt::register(&mut f));
            let look = winter_seasons::look(model.season(), &mut f);
            crate::mac::scene::draw_falling(&mut f, model, DISPLAY_ID, look.as_ref(), light);
            if model.has_fireflies() {
                let flies = winter_seasons::firefly_look(&mut f);
                crate::mac::scene::draw_fireflies(&mut f, model, DISPLAY_ID, &flies, light);
            }
            festive.draw_scene(&mut f, &model.festive, &view(scene, model));
            if let Some(d) = model.display_mut(DISPLAY_ID) {
                if d.play.is_active() {
                    d.play.draw(play, &mut f);
                }
            }
            let main = f.finish_image().ok_or("the overlay frame was not drawn")?;
            // The lights, in their own band
            let mut f = strip.begin(&mut gpu);
            festive.draw_lights(&mut f, &view(scene, model));
            let lights = f.finish_image().ok_or("the lights frame was not drawn")?;
            taken = Some((main, lights));
        }
        taken.ok_or_else(|| "nothing was drawn".to_string())
    }

    /// Simulate and draw one scene: the desktop, the overlay over it, the lights band over that
    fn picture(scene: &Scene) -> Result<Picture, String> {
        let mut model = simulate(scene);
        let (main, lights) = draw(scene, &mut model)?;
        let mut p = desktop(scene);
        if (main.width as usize, main.height as usize) != (p.width, p.height) {
            return Err(format!("the overlay is {}x{}, the desktop {}x{}", main.width, main.height, p.width, p.height));
        }
        p.over(&main.rgba, main.width as usize, 0, 0);
        let (display, band) = (scene.display(), strip_rect(scene.display(), scene.menu_bar));
        let x0 = (band.min_x - display.min_x).round().max(0.0) as usize;
        let y0 = (display.max_y() - band.max_y()).round().max(0.0) as usize;
        p.over(&lights.rgba, lights.width as usize, x0, y0);
        Ok(p)
    }

    /// The most `--scale` takes: at 8 a 1440 x 900 picture is already a 330 MB file
    const MAX_SCALE: usize = 8;

    /// The `--snapshot` mode. Returns the exit code: 0 done, 1 a picture failed, 2 bad arguments.
    pub fn run(args: &[String]) -> i32 {
        let (mut dir, mut names, mut settings_file) = (None, Vec::new(), None);
        let mut scale = 1usize;
        let mut it = args.iter().skip(1);
        while let Some(a) = it.next() {
            match a.as_str() {
                "--snapshot" => {}
                "--scale" => match it.next().and_then(|n| n.parse::<usize>().ok()) {
                    Some(n) if (1..=MAX_SCALE).contains(&n) => scale = n,
                    _ => {
                        eprintln!("snapshot: --scale needs a whole number from 1 to {MAX_SCALE}");
                        return 2;
                    }
                },
                "--settings" => match it.next() {
                    Some(f) => settings_file = Some(f.as_str()),
                    None => {
                        eprintln!("snapshot: --settings needs a file");
                        return 2;
                    }
                },
                a if a.starts_with("--") => {
                    eprintln!("snapshot: unknown option {a}");
                    return 2;
                }
                a if dir.is_none() => dir = Some(a),
                a => names.push(a),
            }
        }
        let Some(dir) = dir else {
            eprintln!("usage: winter-is-coming --snapshot DIR [name ...] [--settings FILE] [--scale N]");
            return 2;
        };
        let saved = match settings_file {
            Some(f) if !Path::new(f).is_file() => {
                eprintln!("snapshot: no settings file at {f}");
                return 2;
            }
            Some(f) => Some(AppSettings::load(Path::new(f))),
            None => None,
        };
        let all = scenes(saved.as_ref());
        if let Some(unknown) = names.iter().find(|n| !all.iter().any(|s| s.name == **n)) {
            let known: Vec<&str> = all.iter().map(|s| s.name).collect();
            eprintln!("snapshot: no scene named {unknown} (scenes: {}; winter-saved needs --settings FILE)", known.join(", "));
            return 2;
        }
        if let Err(e) = std::fs::create_dir_all(dir) {
            eprintln!("snapshot: cannot create {dir}: {e}");
            return 2;
        }
        let mut code = 0;
        for scene in all.iter().filter(|s| names.is_empty() || names.contains(&s.name)) {
            // Enlarged pictures get their own name, so they never replace the real-size ones
            let file = if scale == 1 { format!("{}.png", scene.name) } else { format!("{}@{scale}x.png", scene.name) };
            let path = Path::new(dir).join(file);
            let written = picture(scene).and_then(|p| {
                let png = if scale == 1 {
                    winter_render::png::encode_rgba(p.width as u32, p.height as u32, &p.rgba)
                } else {
                    let big = p.enlarged(scale);
                    winter_render::png::encode_rgba(big.width as u32, big.height as u32, &big.rgba)
                };
                std::fs::write(&path, png).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
                Ok(p)
            });
            match written {
                Ok(p) => println!("snapshot {} {}x{} fnv1a64={:016x}", scene.name, p.width, p.height, p.fnv1a64()),
                Err(e) => {
                    eprintln!("snapshot {}: {e}", scene.name);
                    code = 1;
                }
            }
        }
        code
    }
}

#[cfg(target_os = "macos")]
pub use metal::run;

#[cfg(test)]
mod tests {
    use super::*;

    fn px(p: &Picture, x: usize, y: usize) -> [u8; 4] {
        let i = (y * p.width + x) * 4;
        [p.rgba[i], p.rgba[i + 1], p.rgba[i + 2], p.rgba[i + 3]]
    }

    #[test]
    fn scene_names_are_unique_and_saved_needs_settings() {
        let list = scenes(None);
        assert!(list.iter().all(|s| s.name != "winter-saved"));
        let list = scenes(Some(&AppSettings::default()));
        assert_eq!(list.iter().filter(|s| s.name == "winter-saved").count(), 1);
        for (i, a) in list.iter().enumerate() {
            assert!(list[i + 1..].iter().all(|b| b.name != a.name), "{} twice", a.name);
        }
    }

    #[test]
    fn winter_scenes_come_first_and_are_as_they_were() {
        let list = scenes(Some(&AppSettings::default()));
        let names: Vec<&str> = list.iter().take(5).map(|s| s.name).collect();
        assert_eq!(names, ["winter-gentle", "winter-storm", "winter-light", "winter-festive", "winter-saved"]);
        let seeds: Vec<u64> = list.iter().take(5).map(|s| s.seed).collect();
        assert_eq!(seeds, [11, 12, 13, 14, 15]);
        assert!(list.iter().take(5).all(|s| s.settings.season == Season::Winter));
        assert_eq!(list[0].settings, AppSettings::default());
    }

    #[test]
    fn every_other_season_has_three_scenes_made_from_its_numbers() {
        let list = scenes(None);
        for season in Season::ALL {
            let mine: Vec<&Scene> = list.iter().filter(|s| s.settings.season == season).collect();
            if matches!(season, Season::None | Season::Winter) {
                assert!(season_scenes(season).is_empty());
                continue;
            }
            assert_eq!(mine.len(), 3, "{season:?}");
            let base = season.display_name().to_lowercase().replace("'s day", "s").replace(' ', "-");
            let names: Vec<String> = mine.iter().map(|s| s.name.to_string()).collect();
            assert_eq!(names, [base.clone(), format!("{base}-light"), format!("{base}-heap")]);
            assert_eq!((mine[0].light, mine[1].light, mine[2].light), (false, true, false));
            for s in &mine {
                // The usual desktop, the season's lights on, and what the model will run on
                assert_eq!((s.windows.len(), s.dock.is_some(), s.size), (2, true, (1440.0, 900.0)));
                let run = winter_seasons::effective_settings(&s.settings);
                assert_eq!(run.lights, winter_seasons::spec(season).lights);
            }
            assert_eq!((mine[0].seconds, mine[1].seconds), (150.0, 150.0));
            assert!(mine[2].seconds > 4.0 * mine[0].seconds && mine[2].settings.season_tuning.get(season).amount == 2.0);
        }
        assert!(list.iter().any(|s| s.name == "new-year") && list.iter().any(|s| s.name == "valentines-heap"));
    }

    #[test]
    fn enlarging_repeats_every_pixel() {
        let mut p = Picture::filled(2, 1, [10, 20, 30]);
        p.rgba[4..7].copy_from_slice(&[200, 100, 50]);
        let big = p.enlarged(3);
        assert_eq!((big.width, big.height), (6, 3));
        for y in 0..3 {
            for x in 0..6 {
                assert_eq!(px(&big, x, y), if x < 3 { [10, 20, 30, 255] } else { [200, 100, 50, 255] });
            }
        }
        assert_eq!(p.enlarged(1).rgba, p.rgba);
    }

    #[test]
    fn desktop_is_the_right_way_up() {
        let scene = &scenes(None)[0];
        let p = desktop(scene);
        assert_eq!((p.width, p.height), (1440, 900));
        assert_eq!(px(&p, 5, 5), [36, 39, 49, 255], "menu bar along the top");
        assert_eq!(px(&p, 5, 100), [24, 27, 36, 255], "background");
        // First window: 300 x 320 at (140, 330), y up, so its top edge is 250 rows down
        assert_eq!(px(&p, 290, 260), [60, 63, 73, 255], "title bar at the window's top");
        assert_eq!(px(&p, 290, 560), [44, 47, 56, 255], "window body below it");
        assert_eq!(px(&p, 140, 250), [24, 27, 36, 255], "the corner is rounded off");
        assert_eq!(px(&p, 720, 880), [58, 61, 72, 255], "Dock at the bottom");
        assert!(p.rgba.chunks(4).all(|c| c[3] == 255));
    }

    #[test]
    fn over_blends_premultiplied_pixels() {
        let mut p = Picture::filled(2, 2, [100, 100, 100]);
        // Opaque white, half white, nothing, and light added with no alpha
        let src = [255, 255, 255, 255, 128, 128, 128, 128, 0, 0, 0, 0, 50, 0, 0, 0];
        p.over(&src, 2, 0, 0);
        assert_eq!(px(&p, 0, 0), [255, 255, 255, 255]);
        assert_eq!(px(&p, 1, 0), [178, 178, 178, 255]);
        assert_eq!(px(&p, 0, 1), [100, 100, 100, 255]);
        assert_eq!(px(&p, 1, 1), [150, 100, 100, 255]);
        assert_eq!(Picture::filled(1, 1, [0, 0, 0]).fnv1a64(), {
            [0u8, 0, 0, 255].iter().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ *b as u64).wrapping_mul(0x100_0000_01b3))
        });
    }
}
