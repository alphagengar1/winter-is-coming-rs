//! Pictures of the light strand and the Claude pet in each status, drawn on the CPU the same way
//! the Metal shader draws sprites. Run by hand:
//!
//!     WINTER_SNAPSHOT_DIR=/some/dir cargo test --release -p winter-festive --test snapshot -- --ignored
//!
//! Writes one .tga per picture (convert with `sips -s format png`).

use std::path::PathBuf;

use winter_core::*;
use winter_festive::*;
use winter_render::atlas::builtin;
use winter_render::{Sprite, SpriteSink};

/// Records sprites and keeps the art's pixels, so they can be drawn
#[derive(Default)]
struct PixelSink {
    sprites: Vec<Sprite>,
    art: Vec<(String, u32, u32, Vec<u8>)>,
}

impl SpriteSink for PixelSink {
    fn push(&mut self, s: Sprite) {
        self.sprites.push(s);
    }
    fn atlas_slot(&mut self, key: &str, w: u32, h: u32, rgba: &[u8]) -> u16 {
        if let Some(i) = self.art.iter().position(|a| a.0 == key) {
            return i as u16 + builtin::COUNT;
        }
        self.art.push((key.to_string(), w, h, rgba.to_vec()));
        (self.art.len() - 1) as u16 + builtin::COUNT
    }
}

/// An RGB picture of a region of the display, `scale` pixels per point, premultiplied blending
struct Picture {
    w: usize,
    h: usize,
    px: Vec<[f32; 3]>,
    origin: (f64, f64),
    scale: f64,
}

impl Picture {
    /// A dark desktop with a menu bar `menu` points tall along the display's top (`display_top`)
    fn new(region: Rect, scale: f64, display_top: f64, menu: f64) -> Picture {
        let (w, h) = ((region.width * scale) as usize, (region.height * scale) as usize);
        let mut px = vec![[0.0; 3]; w * h];
        for row in 0..h {
            let y = region.max_y() - (row as f64 + 0.5) / scale;
            let c = if y > display_top - menu { [0.16, 0.17, 0.2] } else { [0.08, 0.1, 0.15] };
            for col in 0..w {
                px[row * w + col] = c;
            }
        }
        Picture { w, h, px, origin: (region.min_x, region.max_y()), scale }
    }

    fn draw(&mut self, sink: &PixelSink) {
        for layer in 0..winter_render::layer::COUNT as u8 {
            for s in sink.sprites.iter().filter(|s| s.layer == layer) {
                if s.tex < builtin::COUNT {
                    continue;
                }
                let Some((_, aw, ah, art)) = sink.art.get((s.tex - builtin::COUNT) as usize) else { continue };
                self.sprite(s, *aw as usize, *ah as usize, art);
            }
        }
    }

    fn sprite(&mut self, s: &Sprite, aw: usize, ah: usize, art: &[u8]) {
        let a = s.rgba[3] as f32 / 255.0;
        let tint = [s.rgba[0] as f32 / 255.0 * a, s.rgba[1] as f32 / 255.0 * a, s.rgba[2] as f32 / 255.0 * a];
        let tint_a = if s._pad & winter_render::flags::ADDITIVE != 0 { 0.0 } else { a };
        let (c, sn) = ((s.rot as f64).cos(), (s.rot as f64).sin());
        let r = 0.5 * (s.w as f64).hypot(s.h as f64);
        let to_px = |x: f64, y: f64| ((x - self.origin.0) * self.scale, (self.origin.1 - y) * self.scale);
        let (x0, y0) = to_px(s.x as f64 - r, s.y as f64 + r);
        let (x1, y1) = to_px(s.x as f64 + r, s.y as f64 - r);
        for row in (y0.floor().max(0.0) as usize)..(y1.ceil().min(self.h as f64) as usize) {
            for col in (x0.floor().max(0.0) as usize)..(x1.ceil().min(self.w as f64) as usize) {
                // Pixel centre in points, then in the sprite's own unrotated frame
                let px = self.origin.0 + (col as f64 + 0.5) / self.scale - s.x as f64;
                let py = self.origin.1 - (row as f64 + 0.5) / self.scale - s.y as f64;
                let lx = px * c + py * sn;
                let ly = -px * sn + py * c;
                let u = lx / s.w as f64 + 0.5;
                let v = 1.0 - (ly / s.h as f64 + 0.5);
                if !(0.0..1.0).contains(&u) || !(0.0..1.0).contains(&v) {
                    continue;
                }
                let t = sample(art, aw, ah, u, v);
                let src = [t[0] * tint[0], t[1] * tint[1], t[2] * tint[2]];
                let src_a = t[3] * tint_a;
                let d = &mut self.px[row * self.w + col];
                for k in 0..3 {
                    d[k] = src[k] + d[k] * (1.0 - src_a);
                }
            }
        }
    }

    fn save(&self, path: &PathBuf) {
        let mut out = vec![0u8; 18];
        out[2] = 2; // uncompressed true colour
        out[12..14].copy_from_slice(&(self.w as u16).to_le_bytes());
        out[14..16].copy_from_slice(&(self.h as u16).to_le_bytes());
        out[16] = 24;
        out[17] = 0x20; // rows top to bottom
        for p in &self.px {
            let b = |v: f32| (v.clamp(0.0, 1.0).powf(1.0) * 255.0).round() as u8;
            out.extend_from_slice(&[b(p[2]), b(p[1]), b(p[0])]);
        }
        std::fs::write(path, out).expect("write picture");
    }
}

/// Bilinear sample of premultiplied RGBA art at (u, v), v from the top
fn sample(art: &[u8], w: usize, h: usize, u: f64, v: f64) -> [f32; 4] {
    let fx = (u * w as f64 - 0.5).clamp(0.0, (w - 1) as f64);
    let fy = (v * h as f64 - 0.5).clamp(0.0, (h - 1) as f64);
    let (x0, y0) = (fx.floor() as usize, fy.floor() as usize);
    let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
    let (tx, ty) = ((fx - x0 as f64) as f32, (fy - y0 as f64) as f32);
    let at = |x: usize, y: usize, k: usize| art[(y * w + x) * 4 + k] as f32 / 255.0;
    let mut o = [0.0; 4];
    for (k, slot) in o.iter_mut().enumerate() {
        let top = at(x0, y0, k) * (1.0 - tx) + at(x1, y0, k) * tx;
        let bot = at(x0, y1, k) * (1.0 - tx) + at(x1, y1, k) * tx;
        *slot = top * (1.0 - ty) + bot * ty;
    }
    o
}

#[test]
#[ignore]
fn snapshots() {
    let Some(dir) = std::env::var_os("WINTER_SNAPSHOT_DIR").map(PathBuf::from) else { return };
    let display = Rect::new(0.0, 0.0, 1440.0, 900.0);
    let displays = vec![DisplayInfo::new(1, display)];
    let mut powder = PowderSystem::new(10, 7);
    let mut surfaces = SurfaceManager::new(&displays, 7);
    surfaces.update(&[], 1.0 / 60.0, 0.0, &mut powder, |_, _| VanishDecision::Keep);
    let wind = WindField::new(1440.0, 900.0, 7);
    let festive = Festive::new(7);
    let mut settings = AppSettings { events: false, flyover_gap: 0.0, ..Default::default() };
    settings.lights = if std::env::var_os("WINTER_SNAPSHOT_WARM").is_some() { LightMode::Warm } else { LightMode::Multi };

    let mut sink = PixelSink::default();
    let mut art = FestiveArt::register(&mut sink);
    if let Some(p) = pet::load(std::path::Path::new(pet::CLAWD_SVG_DIR)) {
        art.register_pet(&mut sink, &p);
    }
    let t = 100.0;
    let menu = 33.0;
    let strip = Rect::new(0.0, display.max_y() - menu - 60.0, 560.0, menu + 60.0);
    let corner = Rect::new(display.max_x() - 150.0, 0.0, 150.0, 120.0);
    let shots: [(&str, StatusGlow, PetMood); 8] = [
        ("1-normal", StatusGlow::None, PetMood::Idle),
        ("2-working", StatusGlow::Working, PetMood::Working),
        ("3-needs-ok", StatusGlow::Waiting, PetMood::Waiting),
        ("4-question", StatusGlow::Input, PetMood::Waiting),
        ("5-done-flash", StatusGlow::Done { since: t - 0.8 }, PetMood::Done { since: t - 0.8 }),
        ("6-done-unread", StatusGlow::Unread, PetMood::Idle),
        ("7-error", StatusGlow::Error { since: t - 0.8 }, PetMood::Error { since: t - 0.8 }),
        ("8-card-pops-up", StatusGlow::Unread, PetMood::Idle),
    ];
    for (name, status, pet) in shots {
        let v = DisplayView {
            display_id: 1,
            display,
            top_inset: menu,
            time: t,
            settings: &settings,
            surfaces: &surfaces,
            wind: &wind,
            status,
            alert_age: if name.contains("pops-up") { 0.3 } else { f64::INFINITY },
            pet,
        };
        sink.sprites.clear();
        art.draw_lights(&mut sink, &v);
        let mut pic = Picture::new(strip, 2.0, display.max_y(), menu);
        pic.draw(&sink);
        pic.save(&dir.join(format!("lights-{name}.tga")));

        sink.sprites.clear();
        art.draw_pet(&mut sink, &v);
        let mut pic = Picture::new(corner, 2.0, display.max_y(), menu);
        pic.draw(&sink);
        pic.save(&dir.join(format!("pet-{name}.tga")));
    }
    let _ = festive;
}
