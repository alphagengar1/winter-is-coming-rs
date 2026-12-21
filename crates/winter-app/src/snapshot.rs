//! Picture-taking mode: `--snapshot DIR [name ...] [--settings FILE]`.
//!
//! Runs a scripted scene through the real model for a fixed number of steps, draws one frame with the
//! real Metal shaders into a texture (nothing goes on screen), lays it over a made-up desktop and
//! writes `DIR/<name>.png`. The same build and the same scene give the same file, byte for byte, so
//! two builds can be compared picture by picture.
//!
//! To add a scene, add one entry to [`scenes`].

#![cfg_attr(not(target_os = "macos"), allow(dead_code))]

use winter_core::{AppSettings, DisplayInfo, Rect, SnowPreset, Theme, VanishDecision, WindowInfo};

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
    list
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
            if let Some(d) = model.display(DISPLAY_ID) {
                f.flakes(d.flakes.flakes(), light);
            }
            f.powder(model.powder.grains(), light);
            f.piles(&model.surfaces, light);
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

    /// The `--snapshot` mode. Returns the exit code: 0 done, 1 a picture failed, 2 bad arguments.
    pub fn run(args: &[String]) -> i32 {
        let (mut dir, mut names, mut settings_file) = (None, Vec::new(), None);
        let mut it = args.iter().skip(1);
        while let Some(a) = it.next() {
            match a.as_str() {
                "--snapshot" => {}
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
            eprintln!("usage: winter-is-coming --snapshot DIR [name ...] [--settings FILE]");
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
            let path = Path::new(dir).join(format!("{}.png", scene.name));
            let written = picture(scene).and_then(|p| {
                let png = winter_render::png::encode_rgba(p.width as u32, p.height as u32, &p.rgba);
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
        assert_eq!(list.last().map(|s| s.name), Some("winter-saved"));
        for (i, a) in list.iter().enumerate() {
            assert!(list[i + 1..].iter().all(|b| b.name != a.name), "{} twice", a.name);
        }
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
