//! The pet's art: find pet folders, decode a Codex-format sheet with macOS's own image code and cut
//! it into one `CGImage` per animation frame, plus where the frames are drawn in and where each
//! head top is (for the hat), plus hats as images.

use std::cell::RefCell;
use std::ffi::c_void;
use std::path::{Path, PathBuf};

use objc2::AnyThread;
use objc2_app_kit::NSImage;
use objc2_core_foundation::{CFRetained, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{
    kCGColorSpaceSRGB, CGBitmapContextCreateImage, CGBitmapContextGetBytesPerRow, CGBitmapContextGetData, CGColorSpace, CGContext, CGImage,
};
use objc2_foundation::{NSRect, NSString};
use winter_claude::pet::{head_top, parse_manifest, sheet_file, sheet_rows, Row, CELL_H, CELL_W, COLS};

/// One pet folder
#[derive(Clone, Debug)]
pub struct PetInfo {
    pub id: String,
    pub name: String,
    pub dir: PathBuf,
}

/// A pet's frames, ready to draw
pub struct PetArt {
    pub info: PetInfo,
    /// frames[row][col] for the 9 rows of `Row::ALL`, `Row::durations_ms().len()` frames each, kept
    /// packed (see [`pack`]): a frame is unpacked into an image only while it is the one on screen,
    /// so the art costs a few hundred KB instead of two full copies of every frame. The pet never
    /// moves sideways, so the `RunRight` and `RunLeft` rows are not decoded: `frames[1]` and
    /// `frames[2]` (and `head[1]`, `head[2]`) are empty lists.
    frames: Vec<Vec<Vec<u8>>>,
    /// The frame last asked for, so asking again for the frame on screen costs nothing
    last: RefCell<Option<((usize, usize), CFRetained<CGImage>)>>,
    /// The part of a cell anything is ever drawn in, over all frames, as fractions of the cell:
    /// (x, y from the top, w, h)
    pub bbox: (f32, f32, f32, f32),
    /// Per frame: the head top as fractions of the cell (x centre, y from the top); None = no cap
    pub head: Vec<Vec<Option<(f32, f32)>>>,
}

impl PetArt {
    /// Frame `col` of row `row` as tight premultiplied RGBA8, row 0 at the top: (pixels, width, height)
    pub fn pixels(&self, row: usize, col: usize) -> Option<(Vec<u8>, usize, usize)> {
        let (w, h) = (CELL_W as usize, CELL_H as usize);
        Some((unpack(self.frames.get(row)?.get(col)?, w * h * 4)?, w, h))
    }

    /// Frame `col` of row `row` as an image. Only the last one made is kept.
    pub fn image(&self, row: usize, col: usize) -> Option<CFRetained<CGImage>> {
        if let Some((key, img)) = &*self.last.borrow() {
            if *key == (row, col) {
                return Some(img.clone());
            }
        }
        let (rgba, w, h) = self.pixels(row, col)?;
        let img = image_from(&rgba, w, h)?;
        *self.last.borrow_mut() = Some(((row, col), img.clone()));
        Some(img)
    }
}

/// Run-length pack tight RGBA8: each run is a little-endian u16 count (1..=65535) then the pixel.
/// Pet art is flat colour with thin smooth edges, so a 160 KB frame packs to a few KB.
fn pack(rgba: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut px = rgba.chunks_exact(4);
    let Some(mut cur) = px.next() else { return out };
    let mut n: u16 = 1;
    for p in px {
        if p == cur && n < u16::MAX {
            n += 1;
        } else {
            out.extend_from_slice(&n.to_le_bytes());
            out.extend_from_slice(cur);
            (cur, n) = (p, 1);
        }
    }
    out.extend_from_slice(&n.to_le_bytes());
    out.extend_from_slice(cur);
    out.shrink_to_fit();
    out
}

/// Undo [`pack`]; None unless it unpacks to exactly `len` bytes
fn unpack(packed: &[u8], len: usize) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(len);
    for run in packed.chunks_exact(6) {
        let n = u16::from_le_bytes([run[0], run[1]]) as usize;
        if out.len() + n * 4 > len {
            return None;
        }
        for _ in 0..n {
            out.extend_from_slice(&run[2..6]);
        }
    }
    (out.len() == len && packed.len() % 6 == 0).then_some(out)
}

/// An image of tight premultiplied RGBA8, row 0 at the top (the image has its own copy)
fn image_from(rgba: &[u8], w: usize, h: usize) -> Option<CFRetained<CGImage>> {
    let ctx = bitmap_context(w, h)?;
    let data = CGBitmapContextGetData(Some(&ctx)) as *mut u8;
    let stride = CGBitmapContextGetBytesPerRow(Some(&ctx));
    if data.is_null() || stride < w * 4 || rgba.len() != w * h * 4 {
        return None;
    }
    for y in 0..h {
        unsafe { std::ptr::copy_nonoverlapping(rgba.as_ptr().add(y * w * 4), data.add(y * stride), w * 4) };
    }
    CGBitmapContextCreateImage(Some(&ctx))
}

// kCGImageAlphaPremultipliedLast: RGBA bytes in memory, colour already multiplied by alpha
const PREMULTIPLIED_LAST: u32 = 1;

extern "C-unwind" {
    fn CGBitmapContextCreate(
        data: *mut c_void,
        width: usize,
        height: usize,
        bits_per_component: usize,
        bytes_per_row: usize,
        space: Option<&CGColorSpace>,
        bitmap_info: u32,
    ) -> Option<std::ptr::NonNull<CGContext>>;
}

/// A premultiplied RGBA8 sRGB bitmap context of w x h px; CoreGraphics owns (and zeroes) the memory.
fn bitmap_context(w: usize, h: usize) -> Option<CFRetained<CGContext>> {
    let data = std::ptr::null_mut();
    let space = CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB }))?;
    let raw = unsafe { CGBitmapContextCreate(data, w, h, 8, w * 4, Some(&space), PREMULTIPLIED_LAST) }?;
    Some(unsafe { CFRetained::from_raw(raw) })
}

fn pet_dirs_in(root: &Path, out: &mut Vec<PetInfo>) {
    let Ok(read) = std::fs::read_dir(root) else { return };
    let mut dirs: Vec<PathBuf> = read.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    dirs.sort();
    for dir in dirs {
        let folder = dir.file_name().and_then(|n| n.to_str()).unwrap_or("").to_string();
        let json = std::fs::read_to_string(dir.join("pet.json")).unwrap_or_default();
        let m = parse_manifest(&json, &folder);
        let info = PetInfo { id: m.id, name: m.display_name, dir };
        // A later folder with the same id replaces the earlier one
        match out.iter_mut().find(|p| p.id == info.id) {
            Some(old) => *old = info,
            None => out.push(info),
        }
    }
}

/// Pets in the app bundle (`Contents/Resources/pets/*`) then in
/// `~/Library/Application Support/WinterIsComing/pets/*`; a later id replaces an earlier one
pub fn list() -> Vec<PetInfo> {
    let mut out = Vec::new();
    if let Some(res) = std::env::current_exe().ok().and_then(|exe| exe.parent()?.parent().map(|c| c.join("Resources"))) {
        pet_dirs_in(&res.join("pets"), &mut out);
    }
    if let Some(home) = std::env::var_os("HOME") {
        pet_dirs_in(&Path::new(&home).join("Library/Application Support/WinterIsComing/pets"), &mut out);
    }
    out
}

/// Decode the sheet file into a CGImage
fn decode(path: &Path) -> Option<CFRetained<CGImage>> {
    let path = NSString::from_str(path.to_str()?);
    let image = NSImage::initWithContentsOfFile(NSImage::alloc(), &path)?;
    let mut rect = NSRect::new(CGPoint::new(0.0, 0.0), CGSize::new(0.0, 0.0));
    let cg = unsafe { image.CGImageForProposedRect_context_hints(&mut rect, None, None) }?;
    // Same CF object whichever wrapper handed it out; take our own reference
    let ptr = std::ptr::NonNull::from(&*cg);
    Some(unsafe { CFRetained::retain(ptr) })
}

/// The context's pixels as a tight w x h x 4 buffer, whatever row stride CoreGraphics chose
fn tight_pixels(ctx: &CGContext, w: usize, h: usize) -> Option<Vec<u8>> {
    let data = CGBitmapContextGetData(Some(ctx)) as *const u8;
    let stride = CGBitmapContextGetBytesPerRow(Some(ctx));
    if data.is_null() || stride < w * 4 {
        return None;
    }
    let src = unsafe { std::slice::from_raw_parts(data, stride * h) };
    let mut out = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        out.extend_from_slice(&src[y * stride..y * stride + w * 4]);
    }
    Some(out)
}

/// Opaque bounds (x0, y0, x1, y1 exclusive) of premultiplied RGBA8, None when fully clear
fn opaque_bounds(rgba: &[u8], w: usize, h: usize) -> Option<(usize, usize, usize, usize)> {
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
    for y in 0..h {
        for x in 0..w {
            if rgba[(y * w + x) * 4 + 3] > 0 {
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x + 1);
                y1 = y1.max(y + 1);
            }
        }
    }
    (x1 > x0).then_some((x0, y0, x1, y1))
}

/// None when the folder has no readable sheet of a size `sheet_rows` accepts
pub fn load(info: &PetInfo) -> Option<PetArt> {
    let folder = info.dir.file_name().and_then(|n| n.to_str()).unwrap_or("");
    let json = std::fs::read_to_string(info.dir.join("pet.json")).unwrap_or_default();
    let manifest = parse_manifest(&json, folder);
    let file = sheet_file(&info.dir, &manifest)?;
    let sheet = decode(&file)?;
    let (sw, sh) = (CGImage::width(Some(&sheet)), CGImage::height(Some(&sheet)));
    sheet_rows(u32::try_from(sw).ok()?, u32::try_from(sh).ok()?)?;

    let (cw, ch) = (CELL_W as usize, CELL_H as usize);
    let mut frames = Vec::new();
    let mut head = Vec::new();
    let (mut bx0, mut by0, mut bx1, mut by1) = (cw, ch, 0usize, 0usize);
    for (r, row) in Row::ALL.iter().enumerate() {
        // The pet never runs sideways: leave those two rows undecoded (see `PetArt::frames`)
        let n = if matches!(row, Row::RunRight | Row::RunLeft) { 0 } else { row.durations_ms().len().min(COLS as usize) };
        let (mut images, mut heads) = (Vec::new(), Vec::new());
        for c in 0..n {
            let ctx = bitmap_context(cw, ch)?;
            // CoreGraphics counts y up from the bottom: put this cell's region of the sheet on the context
            let dest = CGRect::new(
                CGPoint::new(-((c * cw) as f64), -((sh - (r + 1) * ch) as f64)),
                CGSize::new(sw as f64, sh as f64),
            );
            CGContext::draw_image(Some(&ctx), dest, Some(&sheet));
            let rgba = tight_pixels(&ctx, cw, ch)?;
            if let Some((x0, y0, x1, y1)) = opaque_bounds(&rgba, cw, ch) {
                (bx0, by0, bx1, by1) = (bx0.min(x0), by0.min(y0), bx1.max(x1), by1.max(y1));
            }
            heads.push(head_top(&rgba, CELL_W, CELL_H).map(|(x, y)| (x / cw as f32, y as f32 / ch as f32)));
            images.push(pack(&rgba));
        }
        frames.push(images);
        head.push(heads);
    }
    // The full sheet goes out of scope here; only the frames stay
    let bbox = if bx1 > bx0 {
        let (x0, y0) = (bx0.saturating_sub(2), by0.saturating_sub(2));
        let (x1, y1) = ((bx1 + 2).min(cw), (by1 + 2).min(ch));
        (x0 as f32 / cw as f32, y0 as f32 / ch as f32, (x1 - x0) as f32 / cw as f32, (y1 - y0) as f32 / ch as f32)
    } else {
        (0.0, 0.0, 1.0, 1.0)
    };
    Some(PetArt { info: info.clone(), frames, last: RefCell::new(None), bbox, head })
}

/// A hat for the pet's head, ready to draw. Every number is in points at pet size 96; the corner
/// scales them with the pet.
pub struct HatImage {
    pub image: CFRetained<CGImage>,
    /// Width and height
    pub size: (f64, f64),
    /// How far the bottom of the hat reaches below the top of the head
    pub sit: f64,
    /// How far the hat is moved to the right of the head's centre
    pub dx: f64,
}

/// A hat drawn on `canvas`, shown `size` points big, overlapping the head by `sit` points and
/// moved `dx` points to the right (all at pet size 96)
pub fn hat_image(canvas: &winter_festive::raster::Canvas, size: (f64, f64), sit: f64, dx: f64) -> HatImage {
    let (w, h) = (canvas.pixel_width() as usize, canvas.pixel_height() as usize);
    let rgba = canvas.to_rgba8();
    debug_assert_eq!(rgba.len(), w * h * 4);
    let ctx = bitmap_context(w, h).expect("bitmap context for the hat");
    // The context owns its buffer; fill it row by row (its stride may be wider than w * 4)
    let data = CGBitmapContextGetData(Some(&ctx)) as *mut u8;
    let stride = CGBitmapContextGetBytesPerRow(Some(&ctx));
    assert!(!data.is_null() && stride >= w * 4, "hat context buffer");
    for y in 0..h {
        unsafe { std::ptr::copy_nonoverlapping(rgba.as_ptr().add(y * w * 4), data.add(y * stride), w * 4) };
    }
    let image = CGBitmapContextCreateImage(Some(&ctx)).expect("hat image");
    HatImage { image, size, sit, dx }
}

/// The Santa cap: its bottom is one art pixel (3 points) below the head top, centred on the head
pub fn santa_hat() -> HatImage {
    hat_image(&winter_festive::art::santa_cap(), winter_festive::art::SANTA_CAP, 3.0, 0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Removes its folder when dropped, so a failed assert leaves nothing behind
    struct TempDir(std::path::PathBuf);
    impl TempDir {
        fn new(tag: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("winter-petart-{tag}-{}", std::process::id()));
            std::fs::remove_dir_all(&dir).ok();
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            std::fs::remove_dir_all(&self.0).ok();
        }
    }

    fn fetched_dir() -> Option<std::path::PathBuf> {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/pets/clawd");
        if dir.join("spritesheet.webp").exists() {
            Some(dir)
        } else {
            eprintln!("no pet art fetched; skipped");
            None
        }
    }

    fn info(d: &std::path::Path) -> PetInfo {
        PetInfo { id: "x".into(), name: "x".into(), dir: d.to_path_buf() }
    }

    #[test]
    fn loads_the_fetched_clawd() {
        let Some(dir) = fetched_dir() else { return };
        let art = load(&PetInfo { id: "clawd".into(), name: "Clawd".into(), dir }).unwrap();
        assert_eq!(art.frames.len(), 9);
        assert_eq!(art.head.len(), 9);
        assert_eq!(art.frames[0].len(), 6);
        assert!(art.frames[1].is_empty() && art.frames[2].is_empty(), "sideways rows are not decoded");
        assert!(art.head[1].is_empty() && art.head[2].is_empty());
        assert_eq!(art.frames[5].len(), 8);
        assert!(art.head[0][0].is_some(), "idle frame 0 has a head");
        let (x, y, w, h) = art.bbox;
        assert!(w < 0.9 && h < 0.9 && x >= 0.0 && y >= 0.0, "Clawd fills only part of the cell: {:?}", art.bbox);
    }

    #[test]
    fn packing_round_trips() {
        // Runs of every kind: single pixels, a long run past one u16 count, and a change at the end
        let mut rgba = Vec::new();
        for i in 0..70_000u32 {
            rgba.extend_from_slice(&[7, 7, 7, 255]);
            if i == 3 {
                rgba.extend_from_slice(&[1, 2, 3, 4]);
            }
        }
        rgba.extend_from_slice(&[9, 9, 9, 9]);
        let packed = pack(&rgba);
        assert!(packed.len() < 100, "long runs pack small: {} bytes", packed.len());
        assert_eq!(unpack(&packed, rgba.len()).as_deref(), Some(&rgba[..]));
        assert!(unpack(&packed, rgba.len() - 4).is_none(), "a wrong length is refused");
        assert!(unpack(&packed[..packed.len() - 1], rgba.len()).is_none(), "a cut-off run is refused");
        assert_eq!(pack(&[]), Vec::<u8>::new());
    }

    #[test]
    fn the_fetched_clawd_packs_small_and_unpacks_the_same() {
        let Some(dir) = fetched_dir() else { return };
        let art = load(&PetInfo { id: "clawd".into(), name: "Clawd".into(), dir: dir.clone() }).unwrap();
        let packed: usize = art.frames.iter().flatten().map(Vec::len).sum();
        let count = art.frames.iter().map(Vec::len).sum::<usize>();
        let full = count * CELL_W as usize * CELL_H as usize * 4;
        eprintln!("{count} frames: {packed} bytes packed, {full} unpacked");
        assert!(packed * 10 < full, "packed {packed} of {full}");
        // A frame unpacks to exactly the cell cut from the sheet
        let sheet = decode(&dir.join("spritesheet.webp")).unwrap();
        let (sw, sh) = (CGImage::width(Some(&sheet)), CGImage::height(Some(&sheet)));
        let (cw, ch) = (CELL_W as usize, CELL_H as usize);
        let (r, c) = (3usize, 2usize);
        let ctx = bitmap_context(cw, ch).unwrap();
        let dest = CGRect::new(CGPoint::new(-((c * cw) as f64), -((sh - (r + 1) * ch) as f64)), CGSize::new(sw as f64, sh as f64));
        CGContext::draw_image(Some(&ctx), dest, Some(&sheet));
        let want = tight_pixels(&ctx, cw, ch).unwrap();
        let (got, w, h) = art.pixels(r, c).unwrap();
        assert_eq!((w, h), (cw, ch));
        assert!(got == want, "frame ({r}, {c}) differs from the sheet");
        // The image is that size, and asking twice gives the same image
        let a = art.image(r, c).unwrap();
        assert_eq!((CGImage::width(Some(&a)), CGImage::height(Some(&a))), (cw, ch));
        let b = art.image(r, c).unwrap();
        assert!(std::ptr::eq(&*a, &*b), "the frame on screen is not rebuilt");
        assert!(art.image(1, 0).is_none() && art.pixels(99, 0).is_none(), "no frame, no image");
    }

    #[test]
    fn bad_folders_give_no_pet() {
        let tmp = TempDir::new("bad");
        let dir = &tmp.0;
        assert!(load(&info(dir)).is_none(), "no sheet");
        std::fs::write(dir.join("spritesheet.webp"), b"not an image").unwrap();
        assert!(load(&info(dir)).is_none(), "corrupt sheet");
    }

    #[test]
    fn a_path_out_of_the_folder_is_refused() {
        let Some(real) = fetched_dir() else { return };
        let tmp = TempDir::new("escape");
        let pet = tmp.0.join("pet");
        std::fs::create_dir_all(&pet).unwrap();
        // A good sheet sits outside the pet folder; only the escape check keeps it from loading
        std::fs::copy(real.join("spritesheet.webp"), tmp.0.join("outside.webp")).unwrap();
        std::fs::write(pet.join("pet.json"), br#"{"spritesheetPath":"../outside.webp"}"#).unwrap();
        assert!(load(&info(&pet)).is_none(), "path escapes the folder");
        // Control: the same sheet inside the folder loads
        std::fs::copy(real.join("spritesheet.webp"), pet.join("spritesheet.webp")).unwrap();
        std::fs::write(pet.join("pet.json"), br#"{"spritesheetPath":"spritesheet.webp"}"#).unwrap();
        assert!(load(&info(&pet)).is_some(), "control sheet inside the folder");
    }

    #[test]
    fn a_valid_image_of_the_wrong_size_gives_no_pet() {
        // A real 1 x 1 PNG
        const PNG: [u8; 70] = [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0xF8, 0xCF, 0xC0, 0xF0, 0x1F, 0x00, 0x05, 0x00, 0x01, 0xFF, 0x89, 0x99, 0x3D, 0x1D, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82];
        let tmp = TempDir::new("size");
        let png = PNG.to_vec();
        std::fs::write(tmp.0.join("spritesheet.webp"), &png).unwrap();
        // Prove the fixture decodes, so `None` below is the size check
        assert!(decode(&tmp.0.join("spritesheet.webp")).is_some(), "fixture PNG decodes");
        assert!(load(&info(&tmp.0)).is_none(), "wrong size");
    }

    #[test]
    fn santa_hat_matches_its_canvas() {
        let canvas = winter_festive::art::santa_cap();
        let hat = santa_hat();
        let img = &hat.image;
        let (w, h) = (canvas.pixel_width() as usize, canvas.pixel_height() as usize);
        assert_eq!((CGImage::width(Some(img)), CGImage::height(Some(img))), (w, h));
        assert_eq!(hat.size, winter_festive::art::SANTA_CAP);
        assert_eq!((hat.sit, hat.dx), (3.0, 0.0));
        // Read the pixels back: draw the image into a fresh context and compare with the canvas
        let ctx = bitmap_context(w, h).unwrap();
        CGContext::draw_image(Some(&ctx), CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(w as f64, h as f64)), Some(img));
        let back = tight_pixels(&ctx, w, h).unwrap();
        let want = canvas.to_rgba8();
        assert!(want.chunks(4).any(|p| p[3] > 0), "the cap has opaque pixels");
        for (i, (a, b)) in back.iter().zip(&want).enumerate() {
            assert!((*a as i32 - *b as i32).abs() <= 2, "byte {i}: read {a}, canvas {b}");
        }
    }
}
