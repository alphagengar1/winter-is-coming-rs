//! Pictures of piles of pieces and of falling pieces, drawn off screen with the real shaders.
//!
//! `cargo run -p winter-render --example pile_demo -- <out dir>` writes PNG files into the folder:
//!
//! - `pile-<look>-<dark|light>.png`: a 900 x 420 desktop at one pixel per point. The ground pile runs
//!   from nothing at the left to full at the right; the left window's pile is well filled, the right
//!   window's is thin, the Dock's is about half full. Looks: `leaves`, `petals` (a low pile),
//!   `confetti`.
//! - `falling-<dark|light>.png`: rows of falling pieces: a leaf, a petal and a piece of confetti
//!   turning over (`flip`) at ten phases, and rain streaks (`align`) at ten speeds.
//! - Every picture again with `@3x` in its name: three times as large, each pixel a square, to see
//!   exactly what the shader drew.
//!
//! The art here is test art drawn in white and grey so the looks' colours tint it. The real seasons
//! bring their own.

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("pile_demo draws with Metal and runs on macOS only");
}

#[cfg(target_os = "macos")]
fn main() {
    let Some(dir) = std::env::args().nth(1) else {
        eprintln!("usage: pile_demo <out dir>");
        std::process::exit(2);
    };
    if let Err(e) = demo::run(std::path::Path::new(&dir)) {
        eprintln!("pile_demo: {e}");
        std::process::exit(1);
    }
}

#[cfg(target_os = "macos")]
mod demo {
    use std::f32::consts::{PI, TAU};
    use std::path::Path;

    use winter_core::{DisplayInfo, Flake, PowderSystem, Rect, SurfaceManager, VanishDecision, WindowInfo};
    use winter_render::png::encode_rgba;
    use winter_render::textures::Canvas;
    use winter_render::{DisplayRenderer, Gpu, Image, PieceLook, PileLook, SeasonLook};

    const W: f64 = 900.0;
    const H: f64 = 420.0;
    const LEFT_WINDOW: Rect = Rect::new(70.0, 150.0, 330.0, 170.0);
    const RIGHT_WINDOW: Rect = Rect::new(470.0, 190.0, 300.0, 150.0);
    const DOCK: Rect = Rect::new(520.0, 0.0, 300.0, 58.0);
    const CORNER: f64 = 16.0;

    // MARK: Test art

    fn register(gpu: &mut Gpu, key: &str, cv: &Canvas) -> u16 {
        gpu.atlas_slot(key, cv.size as u32, cv.size as u32, &cv.to_rgba8())
    }

    /// Grey level across a leaf: one half a little darker, and a dark line down the middle
    fn leaf_shade(x: f32, mid: f32) -> ([f32; 3], f32) {
        let d = x - mid;
        let half = if d < 0.0 { 1.0 } else { 0.86 };
        let vein = if d.abs() < 1.1 { 0.68 } else { 1.0 };
        ([half * vein; 3], 1.0)
    }

    /// A pointed oval leaf, tip up
    fn leaf_oval() -> Canvas {
        let mut cv = Canvas::new(32);
        let pts: Vec<(f32, f32)> = (0..40)
            .map(|k| {
                let t = k as f32 / 40.0 * TAU;
                // Two arcs that meet in points at the top and the bottom
                (16.0 + 7.5 * t.sin() * t.sin().abs().sqrt(), 16.0 + 14.0 * t.cos())
            })
            .collect();
        cv.polygon(&pts, |x, _| leaf_shade(x, 16.0));
        cv
    }

    /// A leaf with five points, like a maple's
    fn leaf_star() -> Canvas {
        let mut cv = Canvas::new(32);
        let tips = [(90.0f32, 14.0f32), (30.0, 12.5), (-35.0, 10.0), (215.0, 10.0), (150.0, 12.5)];
        let mut pts = Vec::new();
        let mut order: Vec<(f32, f32)> = tips.to_vec();
        order.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        for (i, &(deg, len)) in order.iter().enumerate() {
            let next = order[(i + 1) % order.len()].0 + if i + 1 == order.len() { 360.0 } else { 0.0 };
            let a = deg.to_radians();
            pts.push((16.0 + len * a.cos(), 15.0 + len * a.sin()));
            // The notch between this tip and the next
            let m = ((deg + next) * 0.5).to_radians();
            pts.push((16.0 + 5.0 * m.cos(), 15.0 + 5.0 * m.sin()));
        }
        cv.polygon(&pts, |x, _| leaf_shade(x, 16.0));
        cv.strokes(&[(16.0, 15.0, 16.0, 2.5, 1.6)], [0.7; 3], 1.0);
        cv
    }

    /// A broad leaf with a wavy edge, like an oak's
    fn leaf_wavy() -> Canvas {
        let mut cv = Canvas::new(32);
        let pts: Vec<(f32, f32)> = (0..64)
            .map(|k| {
                let t = k as f32 / 64.0 * TAU;
                let r = 1.0 + 0.16 * (t * 7.0).cos();
                (16.0 + 9.0 * r * t.sin(), 16.0 + 13.0 * r * t.cos())
            })
            .collect();
        cv.polygon(&pts, |x, _| leaf_shade(x, 16.0));
        cv
    }

    /// A small round petal with a notch, lighter toward its edge
    fn petal() -> Canvas {
        let mut cv = Canvas::new(24);
        let pts: Vec<(f32, f32)> = (0..48)
            .map(|k| {
                let t = k as f32 / 48.0 * TAU;
                let notch = 1.0 - 0.22 * (-(t * t) * 9.0).exp() - 0.22 * (-((t - TAU) * (t - TAU)) * 9.0).exp();
                (12.0 + 9.0 * notch * t.sin(), 11.5 + 10.5 * notch * t.cos())
            })
            .collect();
        cv.polygon(&pts, |x, y| {
            let d = ((x - 12.0).powi(2) + (y - 8.0).powi(2)).sqrt() / 14.0;
            ([0.8 + 0.2 * d.min(1.0); 3], 1.0)
        });
        cv
    }

    /// A paper rectangle with a fold: one half darker
    fn confetti(wide: bool) -> Canvas {
        let mut cv = Canvas::new(24);
        let (hw, hh) = if wide { (9.5, 5.5) } else { (6.5, 8.0) };
        let pts = [(12.0 - hw, 12.0 - hh), (12.0 + hw, 12.0 - hh), (12.0 + hw, 12.0 + hh), (12.0 - hw, 12.0 + hh)];
        cv.polygon(&pts, |x, _| ([if x < 12.0 { 1.0 } else { 0.8 }; 3], 1.0));
        cv
    }

    /// A rain streak: fills the width of its square (the look makes it thin), bright at the top,
    /// which is the end that leads, and fading toward the tail
    fn streak() -> Canvas {
        let mut cv = Canvas::new(16);
        let pts = [(5.0, 15.5), (11.0, 15.5), (13.0, 0.5), (3.0, 0.5)];
        cv.polygon(&pts, |_, y| ([1.0; 3], (y / 16.0).powf(1.5)));
        cv
    }

    /// A round droplet
    fn droplet() -> Canvas {
        let mut cv = Canvas::new(16);
        cv.grain(8.0, 8.0, 6.0, 6.0, 0.0, 1.0);
        cv
    }

    // MARK: The looks

    fn colours<const N: usize>(list: [[u8; 3]; N]) -> [[u8; 3]; 8] {
        let mut out = [[255; 3]; 8];
        out[..N].copy_from_slice(&list);
        out
    }

    fn piece(first: u16, variants: u8, tints: u8, dark: [[u8; 3]; 8], light: [[u8; 3]; 8]) -> PieceLook {
        PieceLook { first, variants, scale: 1.0, aspect: 1.0, flip: 0.0, align: false, stretch: 0.0, additive: false, tints, dark, light }
    }

    struct Demo {
        name: &'static str,
        look: SeasonLook,
        /// Pile heights as a share of the snow maximum
        height: f64,
    }

    fn looks(gpu: &mut Gpu) -> Vec<Demo> {
        let leaf = register(gpu, "demo.leaf0", &leaf_oval());
        register(gpu, "demo.leaf1", &leaf_star());
        register(gpu, "demo.leaf2", &leaf_wavy());
        let petal = register(gpu, "demo.petal", &petal());
        let paper = register(gpu, "demo.confetti0", &confetti(true));
        register(gpu, "demo.confetti1", &confetti(false));
        let rain = register(gpu, "demo.streak", &streak());
        let drop = register(gpu, "demo.droplet", &droplet());

        let autumn_dark = colours([[226, 120, 40], [200, 70, 36], [236, 176, 58], [160, 96, 46], [214, 146, 44], [178, 52, 40]]);
        let autumn_light = colours([[196, 92, 24], [172, 52, 26], [204, 140, 30], [128, 74, 34], [184, 116, 28], [150, 40, 32]]);
        let leaf_look = PieceLook { flip: 1.0, ..piece(leaf, 3, 6, autumn_dark, autumn_light) };
        let leaves = SeasonLook {
            pieces: [leaf_look; 4],
            shed: leaf_look,
            splash: piece(drop, 1, 1, colours([[255; 3]]), colours([[120, 140, 170]])),
            pile: Some(PileLook {
                slots: [leaf, leaf + 1, leaf + 2, leaf],
                variants: 3,
                piece: 15.0,
                squash: 0.62,
                cover: 0.85,
                tints: 6,
                dark: autumn_dark,
                light: autumn_light,
                bed_dark: [52, 30, 18, 235],
                bed_light: [84, 50, 26, 235],
            }),
        };

        let pink_dark = colours([[255, 196, 214], [255, 226, 234], [248, 168, 196], [255, 244, 246]]);
        let pink_light = colours([[236, 132, 168], [244, 168, 192], [222, 104, 150], [240, 150, 180]]);
        let petal_look = PieceLook { flip: 1.3, ..piece(petal, 1, 4, pink_dark, pink_light) };
        let petals = SeasonLook {
            pieces: [petal_look; 4],
            shed: petal_look,
            splash: piece(drop, 1, 1, colours([[255; 3]]), colours([[120, 140, 170]])),
            pile: Some(PileLook {
                slots: [petal; 4],
                variants: 1,
                piece: 9.0,
                squash: 0.68,
                cover: 0.8,
                tints: 4,
                dark: pink_dark,
                light: pink_light,
                bed_dark: [190, 120, 146, 200],
                bed_light: [200, 110, 146, 215],
            }),
        };

        let party = colours([[255, 86, 96], [255, 196, 48], [72, 200, 120], [70, 150, 255], [190, 110, 255], [255, 130, 200], [64, 214, 220], [255, 150, 60]]);
        let paper_look = PieceLook { flip: 2.0, ..piece(paper, 2, 8, party, party) };
        let confetti = SeasonLook {
            pieces: [paper_look; 4],
            shed: paper_look,
            splash: piece(drop, 1, 1, colours([[255; 3]]), colours([[120, 140, 170]])),
            pile: Some(PileLook {
                slots: [paper, paper + 1, paper, paper + 1],
                variants: 2,
                piece: 9.0,
                squash: 0.6,
                cover: 0.85,
                tints: 8,
                dark: party,
                light: party,
                bed_dark: [70, 62, 96, 220],
                bed_light: [120, 110, 150, 220],
            }),
        };

        let rain_look = PieceLook {
            scale: 1.0,
            aspect: 6.0,
            align: true,
            stretch: 0.02,
            ..piece(rain, 1, 1, colours([[200, 220, 255]]), colours([[90, 116, 160]]))
        };
        let rain = SeasonLook { pieces: [rain_look; 4], shed: rain_look, splash: rain_look, pile: None };

        vec![
            Demo { name: "leaves", look: leaves, height: 1.0 },
            Demo { name: "petals", look: petals, height: 0.35 },
            Demo { name: "confetti", look: confetti, height: 0.6 },
            Demo { name: "rain", look: rain, height: 0.0 },
        ]
    }

    // MARK: The scene

    /// Fill a pile to `share(x)` of what each column can hold, where x runs 0...1 along it
    fn fill(field: &mut winter_core::SnowField, share: impl Fn(f64) -> f64) {
        let n = field.count();
        for c in 0..n {
            let x = (c as f64 + 0.5) / n as f64;
            let dh = field.caps()[c] * share(x).clamp(0.0, 1.0);
            field.add_height(c, dh);
        }
        // Let it slump a little, as a pile that grew by itself would have
        for _ in 0..6 {
            field.relax();
        }
    }

    fn surfaces(height: f64) -> SurfaceManager {
        let mut sm = SurfaceManager::new(&[DisplayInfo::new(1, Rect::new(0.0, 0.0, W, H))], 5);
        sm.corner_radius = CORNER;
        let mut powder = PowderSystem::new(16, 1);
        let windows = [WindowInfo::new(1, LEFT_WINDOW), WindowInfo::new(2, RIGHT_WINDOW)];
        sm.update(&windows, 1.0 / 60.0, 0.0, &mut powder, |_, _| VanishDecision::Drop);
        sm.set_dock(Some(DOCK), &mut powder, 0.0);
        sm.set_height_scale(height);
        // The ground: nothing at the left, full at the right
        fill(&mut sm.ground_mut(0).field, |x| ((x - 0.04) / 0.9).max(0.0));
        if let Some(s) = sm.surface_mut(1) {
            fill(&mut s.field, |_| 0.8);
        }
        if let Some(s) = sm.surface_mut(2) {
            // Thin: bare at the left end, a few points deep at the right
            fill(&mut s.field, |x| 0.22 * x * x);
        }
        if let Some(s) = sm.surface_mut(SurfaceManager::DOCK_ID) {
            fill(&mut s.field, |x| 0.3 + 0.3 * x);
        }
        sm
    }

    /// A few pieces in the air above the piles, so the heap can be compared with what falls
    fn air(look: &SeasonLook) -> Vec<Flake> {
        (0..14)
            .map(|k| {
                let k = k as f64;
                Flake {
                    x: 40.0 + k * 61.0,
                    y: 90.0 + ((k * 2.39).sin() * 0.5 + 0.5) * 300.0,
                    vy: -60.0,
                    // As wide in the air as it will lie in the pile
                    size: look.pile.map_or(6.0, |p| p.piece as f64 * 0.5),
                    alpha: 1.0,
                    fade: 1.0,
                    rot: k * 0.9,
                    phase: k * 0.55,
                    variant: (k as u8) % 3,
                    band: if (k as u8) % 3 == 0 { 2 } else { 1 },
                    tint: k as u8,
                    ..Default::default()
                }
            })
            .collect()
    }

    // MARK: Pictures

    struct Desk {
        background: [u8; 3],
        window: [u8; 3],
        title: [u8; 3],
        dock: [u8; 3],
    }
    const DARK: Desk = Desk { background: [24, 27, 36], window: [44, 47, 56], title: [60, 63, 73], dock: [58, 61, 72] };
    const LIGHT: Desk = Desk { background: [226, 230, 236], window: [250, 250, 251], title: [212, 215, 221], dock: [196, 200, 208] };

    /// An opaque picture, top row first
    struct Picture {
        w: usize,
        h: usize,
        rgba: Vec<u8>,
    }

    impl Picture {
        fn flat(w: usize, h: usize, c: [u8; 3]) -> Self {
            Picture { w, h, rgba: [c[0], c[1], c[2], 255].repeat(w * h) }
        }

        /// A rectangle given in points with y up, with rounded corners
        fn rect(&mut self, r: Rect, radius: f64, c: [u8; 3]) {
            let (x0, y0) = (r.min_x, self.h as f64 - r.max_y());
            for py in y0.floor().max(0.0) as usize..((y0 + r.height).ceil() as usize).min(self.h) {
                for px in r.min_x.floor().max(0.0) as usize..(r.max_x().ceil() as usize).min(self.w) {
                    let qx = (px as f64 + 0.5 - (x0 + r.width / 2.0)).abs() - (r.width / 2.0 - radius);
                    let qy = (py as f64 + 0.5 - (y0 + r.height / 2.0)).abs() - (r.height / 2.0 - radius);
                    let d = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - radius;
                    let cover = (0.5 - d).clamp(0.0, 1.0);
                    let p = &mut self.rgba[(py * self.w + px) * 4..][..3];
                    for (d, c) in p.iter_mut().zip(c) {
                        *d = (*d as f64 + (c as f64 - *d as f64) * cover).round() as u8;
                    }
                }
            }
        }

        /// Lay a premultiplied picture of the same size over this one
        fn over(&mut self, img: &Image) {
            for (d, s) in self.rgba.chunks_exact_mut(4).zip(img.rgba.chunks_exact(4)) {
                let keep = 255 - s[3] as u32;
                for i in 0..3 {
                    d[i] = (s[i] as u32 + (d[i] as u32 * keep + 127) / 255).min(255) as u8;
                }
            }
        }

        /// Three times as large, each pixel a square
        fn zoomed(&self) -> Picture {
            let mut out = Picture { w: self.w * 3, h: self.h * 3, rgba: Vec::with_capacity(self.rgba.len() * 9) };
            for row in self.rgba.chunks_exact(self.w * 4) {
                let wide: Vec<u8> = row.chunks_exact(4).flat_map(|p| [p, p, p].concat()).collect();
                for _ in 0..3 {
                    out.rgba.extend_from_slice(&wide);
                }
            }
            out
        }

        fn save(&self, dir: &Path, name: &str) -> Result<(), String> {
            for (p, file) in [(None, format!("{name}.png")), (Some(self.zoomed()), format!("{name}@3x.png"))] {
                let p = p.as_ref().unwrap_or(self);
                let path = dir.join(file);
                std::fs::write(&path, encode_rgba(p.w as u32, p.h as u32, &p.rgba)).map_err(|e| format!("{}: {e}", path.display()))?;
                println!("wrote {}", path.display());
            }
            Ok(())
        }
    }

    /// Draw one frame off screen. Twice, keeping the second: the first puts new art into the atlas.
    fn draw(gpu: &mut Gpu, r: &mut DisplayRenderer, mut build: impl FnMut(&mut winter_render::Frame)) -> Result<Image, String> {
        let mut last = None;
        for _ in 0..2 {
            let mut f = r.begin(gpu);
            build(&mut f);
            last = Some(f.finish_image().ok_or("the frame was not drawn")?);
        }
        last.ok_or_else(|| "nothing was drawn".to_string())
    }

    fn pile_picture(gpu: &mut Gpu, demo: &Demo, light: bool) -> Result<Picture, String> {
        let Some(pile) = demo.look.pile else { return Err(format!("{} has no pile", demo.name)) };
        let sm = surfaces(demo.height);
        let flakes = air(&demo.look);
        let mut r = DisplayRenderer::new(gpu, Rect::new(0.0, 0.0, W, H), 1.0);
        let img = draw(gpu, &mut r, |f| {
            f.pieces(&flakes, &demo.look, light);
            f.piles_as(&sm, light, &pile);
        })?;
        let desk = if light { &LIGHT } else { &DARK };
        let mut p = Picture::flat(W as usize, H as usize, desk.background);
        for win in [LEFT_WINDOW, RIGHT_WINDOW] {
            // The whole window in the title bar's colour, then the part below the title bar over it
            p.rect(win, CORNER, desk.title);
            p.rect(Rect::new(win.min_x, win.min_y, win.width, win.height - 28.0), CORNER, desk.window);
            p.rect(Rect::new(win.min_x, win.min_y + CORNER, win.width, win.height - 28.0 - CORNER), 0.0, desk.window);
        }
        p.rect(DOCK, CORNER, desk.dock);
        p.over(&img);
        Ok(p)
    }

    /// Rows of falling pieces: `flip` at ten phases for three looks, and `align` at ten speeds
    fn falling_picture(gpu: &mut Gpu, demos: &[Demo], light: bool) -> Result<Picture, String> {
        let (w, h) = (900.0, 300.0);
        let mut r = DisplayRenderer::new(gpu, Rect::new(0.0, 0.0, w, h), 1.0);
        let mut rows: Vec<(SeasonLook, Vec<Flake>)> = Vec::new();
        for (row, demo) in demos.iter().enumerate() {
            let y = h - 45.0 - row as f64 * 62.0;
            let flakes = (0..10)
                .map(|k| {
                    let k = k as f64;
                    let mut f = Flake { x: 60.0 + k * 86.0, y, alpha: 1.0, fade: 1.0, band: 2, tint: k as u8, variant: (k as u8) % 3, ..Default::default() };
                    if demo.look.pieces[0].align {
                        // Faster to the right, and leaning more
                        let speed = 100.0 + k * 100.0;
                        let lean = (k * 0.045) as f32;
                        f.vx = speed * lean.sin() as f64;
                        f.vy = -speed * lean.cos() as f64;
                        f.size = 1.5;
                        f.y -= 40.0;
                    } else {
                        // Half a turn across the row; the flip speed is divided out so every look shows the same turn
                        f.phase = k / 9.0 * PI as f64 / demo.look.pieces[0].flip.max(0.01) as f64;
                        f.size = demo.look.pile.map_or(6.0, |p| p.piece as f64 * 0.75);
                        f.rot = 0.25;
                    }
                    f
                })
                .collect();
            rows.push((demo.look, flakes));
        }
        let img = draw(gpu, &mut r, |f| {
            for (look, flakes) in &rows {
                f.pieces(flakes, look, light);
            }
        })?;
        let mut p = Picture::flat(w as usize, h as usize, if light { LIGHT.background } else { DARK.background });
        p.over(&img);
        Ok(p)
    }

    pub fn run(dir: &Path) -> Result<(), String> {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let mut gpu = Gpu::new()?;
        let demos = looks(&mut gpu);
        for light in [false, true] {
            let tone = if light { "light" } else { "dark" };
            for demo in demos.iter().filter(|d| d.look.pile.is_some()) {
                pile_picture(&mut gpu, demo, light)?.save(dir, &format!("pile-{}-{tone}", demo.name))?;
            }
            falling_picture(&mut gpu, &demos, light)?.save(dir, &format!("falling-{tone}"))?;
        }
        Ok(())
    }
}
