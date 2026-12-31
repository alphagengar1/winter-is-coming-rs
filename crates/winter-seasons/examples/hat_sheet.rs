//! Draws every hat on a stand-in head, so the art can be judged by eye.
//!
//!     cargo run -p winter-seasons --example hat_sheet -- out.png
//!
//! Left to right the hats are in the order of `hats::ALL`: Santa cap, acorn cap, flower crown,
//! straw sun hat, rain hat, party cone, witch hat, heart headband, top hat. Top to bottom: the row
//! at 8 times its size on a dark and on a light background, then the same row at actual size
//! (3 pixels per art pixel) on dark and on light.
//!
//! The head is only a stand-in to judge the fit: a clay-orange block as wide as the pet's head
//! with two dark eyes. The real pet is drawn by the app.

use winter_festive::art;
use winter_seasons::hats::{Hat, ALL};

/// The stand-in head, in art pixels
const HEAD_W: usize = 11;
const HEAD_H: usize = 9;
/// One hat's cell, in art pixels: room for the widest and the tallest hat
const CELL_W: usize = 21;
const CELL_H: usize = 26;
/// Rows from the top of a cell to the top of the head
const HEAD_TOP: usize = 15;

const CLAY: [u8; 3] = [217, 119, 87];
const EYE: [u8; 3] = [46, 32, 28];
const DARK: [u8; 3] = [28, 30, 38];
const LIGHT: [u8; 3] = [237, 236, 231];

/// Straight RGBA8 picture, row 0 at the top
struct Sheet {
    w: usize,
    h: usize,
    px: Vec<u8>,
}

impl Sheet {
    fn new(w: usize, h: usize) -> Self {
        Self { w, h, px: vec![255; w * h * 4] }
    }

    /// Fill the box at (x, y), `w` x `h` pixels
    fn fill(&mut self, x: usize, y: usize, w: usize, h: usize, rgb: [u8; 3]) {
        for row in y..(y + h).min(self.h) {
            for col in x..(x + w).min(self.w) {
                self.px[(row * self.w + col) * 4..][..3].copy_from_slice(&rgb);
            }
        }
    }
}

/// The colour of each art pixel of a hat, read back from the picture the app will get
/// (`None` where the hat is empty)
fn art_pixels(hat: &Hat) -> Vec<Vec<Option<[u8; 3]>>> {
    let canvas = hat.canvas();
    let rgba = canvas.to_rgba8();
    let per = (art::PIX * art::SCALE) as usize;
    let (w, h) = hat.size();
    let mut out = Vec::new();
    for r in 0..h {
        let mut row = Vec::new();
        for c in 0..w {
            let k = ((r * per + per / 2) * canvas.pixel_width() as usize + c * per + per / 2) * 4;
            row.push((rgba[k + 3] > 0).then(|| [rgba[k], rgba[k + 1], rgba[k + 2]]));
        }
        out.push(row);
    }
    out
}

/// Draw the head and the hat on it. (x0, y0) is the top-left of the cell; `zoom` is pixels per
/// art pixel.
fn draw_cell(sheet: &mut Sheet, x0: usize, y0: usize, zoom: usize, hat: &Hat) {
    let head_x = (CELL_W - HEAD_W) / 2;
    sheet.fill(x0 + head_x * zoom, y0 + HEAD_TOP * zoom, HEAD_W * zoom, HEAD_H * zoom, CLAY);
    for eye in [3, 7] {
        sheet.fill(x0 + (head_x + eye) * zoom, y0 + (HEAD_TOP + 3) * zoom, zoom, 2 * zoom, EYE);
    }
    let (w, h) = hat.size();
    // The hat's bottom `sit` rows lie over the head's top rows; its middle is the head's middle plus `dx`
    let left = head_x as i32 + (HEAD_W as i32 - w as i32).div_euclid(2) + hat.dx as i32;
    let top = HEAD_TOP as i32 + hat.sit as i32 - h as i32;
    for (r, row) in art_pixels(hat).iter().enumerate() {
        for (c, colour) in row.iter().enumerate() {
            // A hat too big for its cell is cut at the cell's edge, not drawn over its neighbour
            let (x, y) = (left + c as i32, top + r as i32);
            if !(0..CELL_W as i32).contains(&x) || !(0..CELL_H as i32).contains(&y) {
                continue;
            }
            if let Some(rgb) = colour {
                sheet.fill(x0 + x as usize * zoom, y0 + y as usize * zoom, zoom, zoom, *rgb);
            }
        }
    }
}

fn main() {
    let Some(out) = std::env::args().nth(1) else {
        eprintln!("usage: hat_sheet <out.png>");
        std::process::exit(2);
    };
    const BIG: usize = 8;
    const ACTUAL: usize = 3;
    let column = CELL_W * BIG;
    let (big_h, small_h) = (CELL_H * BIG, CELL_H * ACTUAL);
    let mut sheet = Sheet::new(column * ALL.len(), 2 * big_h + 2 * small_h);
    // Four bands: big on dark, big on light, actual size on dark, actual size on light
    let bands = [(0, big_h, BIG, DARK), (big_h, big_h, BIG, LIGHT), (2 * big_h, small_h, ACTUAL, DARK), (2 * big_h + small_h, small_h, ACTUAL, LIGHT)];
    for (y, h, zoom, back) in bands {
        sheet.fill(0, y, sheet.w, h, back);
        for (i, hat) in ALL.iter().enumerate() {
            // Each hat is centred in its column, so the small rows line up under the big ones
            let x = i * column + (column - CELL_W * zoom) / 2;
            draw_cell(&mut sheet, x, y, zoom, hat);
        }
    }
    let png = winter_render::png::encode_rgba(sheet.w as u32, sheet.h as u32, &sheet.px);
    std::fs::write(&out, png).unwrap_or_else(|e| panic!("cannot write {out}: {e}"));
    println!("{out}: {} x {} px, {} hats", sheet.w, sheet.h, ALL.len());
}
