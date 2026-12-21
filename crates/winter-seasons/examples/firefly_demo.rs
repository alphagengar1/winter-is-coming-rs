//! Pictures of summer's fireflies, drawn off screen with the real shaders, so the motion, the
//! blinking and the look can be judged by eye.
//!
//!     cargo run -p winter-seasons --example firefly_demo -- <out dir>
//!
//! runs the flies for a minute on a 1440 x 900 screen at the middle amount (14 flies), then writes
//! PNG files into the folder:
//!
//! - `fireflies-dark.png`: one instant over a dark desktop. The instant is the first one after the
//!   minute at which at least five flies glow, so the picture shows a handful; usually three or
//!   four glow at once.
//! - `fireflies-light.png`: the same instant over a light desktop.
//! - `fireflies-paths.png`: a long exposure. Every frame of the ten seconds after the minute is
//!   added up over the dark desktop, so each pulse leaves a short glowing dash along the fly's path.
//! - `fireflies-glow-dark.png` and `fireflies-glow-light.png`: a far fly (top row) and a near fly
//!   (bottom row) at ten strengths of glow from 0.1 to 1, four times enlarged with each pixel a
//!   square, to see exactly what one fly looks like.
//!
//! The desktops are stand-ins drawn here: a plain background, two windows, a menu bar and a Dock.

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("firefly_demo draws with Metal and runs on macOS only");
}

#[cfg(target_os = "macos")]
fn main() {
    let Some(dir) = std::env::args().nth(1) else {
        eprintln!("usage: firefly_demo <out dir>");
        std::process::exit(2);
    };
    if let Err(e) = demo::run(std::path::Path::new(&dir)) {
        eprintln!("firefly_demo: {e}");
        std::process::exit(1);
    }
}

// The summer file is built into this example as it stands: the crate does not hand
// `firefly_look` on to the outside yet. Once it does, use `winter_seasons::firefly_look`.
#[cfg(target_os = "macos")]
use winter_seasons::SeasonSpec;
#[cfg(target_os = "macos")]
#[allow(dead_code)]
#[path = "../src/summer.rs"]
mod summer;

#[cfg(target_os = "macos")]
mod demo {
    use std::path::Path;

    use winter_core::{Firefly, FireflySystem, Rect};
    use winter_render::looks::FireflyLook;
    use winter_render::png::encode_rgba;
    use winter_render::{DisplayRenderer, Gpu, Image};

    const W: f64 = 1440.0;
    const H: f64 = 900.0;
    const SCREEN: Rect = Rect::new(0.0, 0.0, W, H);
    const DT: f64 = 1.0 / 60.0;
    const SEED: u64 = 2027;

    struct Desk {
        top: [u8; 3],
        bottom: [u8; 3],
        window: [u8; 3],
        title: [u8; 3],
        bar: [u8; 3],
    }
    const DARK: Desk = Desk { top: [18, 24, 38], bottom: [10, 14, 20], window: [38, 41, 50], title: [54, 57, 67], bar: [30, 33, 42] };
    const LIGHT: Desk = Desk { top: [214, 226, 238], bottom: [232, 234, 228], window: [250, 250, 251], title: [214, 217, 223], bar: [200, 204, 212] };

    /// An opaque picture, top row first
    struct Picture {
        w: usize,
        h: usize,
        rgba: Vec<u8>,
    }

    impl Picture {
        /// A stand-in desktop: a background that changes a little from top to bottom, a menu bar,
        /// two windows and a Dock
        fn desktop(desk: &Desk) -> Self {
            let (w, h) = (W as usize, H as usize);
            let mut rgba = Vec::with_capacity(w * h * 4);
            for row in 0..h {
                let t = row as f64 / (h - 1) as f64;
                let c: Vec<u8> = (0..3).map(|i| (desk.top[i] as f64 + (desk.bottom[i] as f64 - desk.top[i] as f64) * t).round() as u8).collect();
                for _ in 0..w {
                    rgba.extend_from_slice(&[c[0], c[1], c[2], 255]);
                }
            }
            let mut p = Picture { w, h, rgba };
            p.rect(Rect::new(0.0, H - 25.0, W, 25.0), 0.0, desk.bar);
            for win in [Rect::new(120.0, 330.0, 560.0, 400.0), Rect::new(780.0, 200.0, 520.0, 420.0)] {
                p.rect(win, 12.0, desk.title);
                p.rect(Rect::new(win.min_x, win.min_y, win.width, win.height - 28.0), 12.0, desk.window);
                p.rect(Rect::new(win.min_x, win.min_y + 12.0, win.width, win.height - 40.0), 0.0, desk.window);
            }
            p.rect(Rect::new(420.0, 6.0, 600.0, 62.0), 18.0, desk.bar);
            p
        }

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

        /// Lay a premultiplied picture of the same size over this one. Added light has no
        /// alpha of its own, so it is simply added.
        fn over(&mut self, img: &Image) {
            for (d, s) in self.rgba.chunks_exact_mut(4).zip(img.rgba.chunks_exact(4)) {
                let keep = 255 - s[3] as u32;
                for i in 0..3 {
                    d[i] = (s[i] as u32 + (d[i] as u32 * keep + 127) / 255).min(255) as u8;
                }
            }
        }

        /// Add light that was summed over many frames, each frame counting for `share`
        fn expose(&mut self, sum: &[f32], share: f32) {
            for (d, s) in self.rgba.chunks_exact_mut(4).zip(sum.chunks_exact(3)) {
                for i in 0..3 {
                    d[i] = (d[i] as f32 + s[i] * share).min(255.0).round() as u8;
                }
            }
        }

        /// `times` as large, each pixel a square
        fn zoomed(&self, times: usize) -> Picture {
            let mut out = Picture { w: self.w * times, h: self.h * times, rgba: Vec::with_capacity(self.rgba.len() * times * times) };
            for row in self.rgba.chunks_exact(self.w * 4) {
                let wide: Vec<u8> = row.chunks_exact(4).flat_map(|p| p.repeat(times)).collect();
                for _ in 0..times {
                    out.rgba.extend_from_slice(&wide);
                }
            }
            out
        }

        fn save(&self, dir: &Path, name: &str) -> Result<(), String> {
            let path = dir.join(name);
            std::fs::write(&path, encode_rgba(self.w as u32, self.h as u32, &self.rgba)).map_err(|e| format!("{}: {e}", path.display()))?;
            println!("wrote {}", path.display());
            Ok(())
        }
    }

    /// Draw the flies once, off screen
    fn draw(gpu: &mut Gpu, r: &mut DisplayRenderer, flies: &[Firefly], look: &FireflyLook, light: bool) -> Result<Image, String> {
        let mut f = r.begin(gpu);
        f.fireflies(flies, look, light);
        f.finish_image().ok_or_else(|| "the frame was not drawn".to_string())
    }

    /// A far fly and a near fly at ten strengths of glow, enlarged
    fn glow_strip(gpu: &mut Gpu, look: &FireflyLook, light: bool) -> Result<Picture, String> {
        let (w, h) = (420.0, 100.0);
        let mut r = DisplayRenderer::new(gpu, Rect::new(0.0, 0.0, w, h), 1.0);
        let mut flies = Vec::new();
        for k in 0..10 {
            let glow = (k + 1) as f64 / 10.0;
            let x = 24.0 + k as f64 * 41.0;
            flies.push(Firefly { x, y: 74.0, size: 1.5, glow, near: false, id: k });
            flies.push(Firefly { x, y: 30.0, size: 2.5, glow, near: true, id: 10 + k });
        }
        let img = draw(gpu, &mut r, &flies, look, light)?;
        let desk = if light { &LIGHT } else { &DARK };
        let mut p = Picture::flat(w as usize, h as usize, desk.top);
        // The right half over a window's colour, since that is what flies are mostly seen against
        p.rect(Rect::new(w / 2.0, 0.0, w / 2.0, h), 0.0, desk.window);
        p.over(&img);
        Ok(p.zoomed(4))
    }

    pub fn run(dir: &Path) -> Result<(), String> {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let mut gpu = Gpu::new()?;
        let mut r = DisplayRenderer::new(&gpu, SCREEN, 1.0);
        // The first frame only puts the glow picture into the atlas
        let look = {
            let mut f = r.begin(&mut gpu);
            let look = crate::summer::firefly_look(&mut f);
            f.finish_image().ok_or("the first frame was not drawn")?;
            look
        };

        let mut flies = FireflySystem::new(48, SEED);
        flies.set_target(FireflySystem::target_for(0.5, W, H));
        for _ in 0..60 * 60 {
            flies.step(DT, SCREEN);
        }
        println!("{} flies out after a minute", flies.count());

        // The long exposure: ten seconds, every frame added up
        let mut sum = vec![0f32; W as usize * H as usize * 3];
        let (mut lit_frames, mut lit_sum) = (0u32, 0usize);
        // Pixels already added from this frame, so two flies close together are not counted twice
        let mut done = vec![false; W as usize * H as usize];
        let mut touched: Vec<usize> = Vec::new();
        for _ in 0..10 * 60 {
            flies.step(DT, SCREEN);
            let lit = flies.flies().iter().filter(|f| f.glow > 0.0).count();
            lit_sum += lit;
            lit_frames += (lit > 0) as u32;
            if lit == 0 {
                continue;
            }
            let img = draw(&mut gpu, &mut r, flies.flies(), &look, false)?;
            // Only the rows a glowing fly can reach are added (the rest of the frame is empty)
            let reach = 3.2 * look.dark_glow.scale as f64 + 2.0;
            for f in flies.flies().iter().filter(|f| f.glow > 0.0) {
                let (top, bottom) = ((H - f.y - reach).max(0.0) as usize, ((H - f.y + reach).min(H)) as usize);
                let (left, right) = ((f.x - reach).max(0.0) as usize, ((f.x + reach).min(W)) as usize);
                for row in top..bottom {
                    for col in left..right {
                        let at = row * W as usize + col;
                        if !done[at] {
                            done[at] = true;
                            touched.push(at);
                            for i in 0..3 {
                                sum[at * 3 + i] += img.rgba[at * 4 + i] as f32;
                            }
                        }
                    }
                }
            }
            for at in touched.drain(..) {
                done[at] = false;
            }
        }
        println!("ten seconds: {:.1} flies glowing on average, something glowing in {lit_frames} of 600 frames", lit_sum as f64 / 600.0);
        let mut paths = Picture::desktop(&DARK);
        paths.expose(&sum, 1.0 / 22.0);
        paths.save(dir, "fireflies-paths.png")?;

        // One instant: the first with a handful glowing
        let mut waited = 0;
        while flies.flies().iter().filter(|f| f.glow > 0.15).count() < 5 && waited < 60 * 60 {
            flies.step(DT, SCREEN);
            waited += 1;
        }
        let now: Vec<Firefly> = flies.flies().to_vec();
        println!("the instant is {:.2} s after the long exposure; glowing:", waited as f64 * DT);
        for f in now.iter().filter(|f| f.glow > 0.0) {
            println!("  fly {:2} at ({:6.1}, {:5.1})  size {:.2}  glow {:.2}{}", f.id, f.x, f.y, f.size, f.glow, if f.near { "  near" } else { "" });
        }
        for (light, desk, name) in [(false, &DARK, "fireflies-dark.png"), (true, &LIGHT, "fireflies-light.png")] {
            let img = draw(&mut gpu, &mut r, &now, &look, light)?;
            let mut p = Picture::desktop(desk);
            p.over(&img);
            p.save(dir, name)?;
        }

        glow_strip(&mut gpu, &look, false)?.save(dir, "fireflies-glow-dark.png")?;
        glow_strip(&mut gpu, &look, true)?.save(dir, "fireflies-glow-light.png")?;
        Ok(())
    }
}
