//! The Claude pet: Clawd, Anthropic's character, drawn from Clawd on Desk's SVG art. The art is
//! not in this repo (it is "All Rights Reserved"): `Scripts/bundle.sh` fetches it into the
//! git-ignored `assets/clawd` and copies it into the app, and the app also looks in an installed
//! Clawd on Desk. The app renders one still frame of each pose and puts its own Santa cap on top.
//! Without the art there is no pet.
//!
//! Every Clawd SVG draws the character on the same 15 x 16 unit grid: the head's top edge at y = 6,
//! the feet at y = 15, the middle at x = 7.5. That is how the cap and the feet line up in every pose.

use std::path::Path;

use resvg::{tiny_skia, usvg};

/// Where Clawd on Desk keeps its SVG art inside the app (unpacked from the asar archive)
pub const CLAWD_SVG_DIR: &str = "/Applications/Clawd on Desk.app/Contents/Resources/app.asar.unpacked/assets/svg";

/// Points per Clawd grid unit: the character is 15 units wide, so 45 pt
pub const PT_PER_UNIT: f64 = 3.0;
/// Texture pixels per point
const PX_PER_PT: f64 = 2.0;
/// The feet's middle on the Clawd grid
pub const FEET: (f64, f64) = (7.5, 15.0);
/// The top of the head on the Clawd grid
pub const HEAD_TOP: f64 = 6.0;

/// A pose of the pet
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PetPose {
    Idle,
    Working,
    Waiting,
    Done,
    Error,
}

impl PetPose {
    pub const ALL: [PetPose; 5] = [PetPose::Idle, PetPose::Working, PetPose::Waiting, PetPose::Done, PetPose::Error];

    /// Clawd on Desk files for this pose, best first
    pub fn files(self) -> &'static [&'static str] {
        match self {
            // Still frames of the calm, round-eyed poses read cutest at this size
            PetPose::Idle => &["clawd-static-base.svg", "clawd-idle-living.svg"],
            PetPose::Working => &["clawd-idle-reading.svg", "clawd-working-thinking.svg"],
            PetPose::Waiting => &["clawd-react-drag.svg", "clawd-notification.svg"],
            PetPose::Done => &["clawd-heart-eyes.svg", "clawd-happy.svg"],
            PetPose::Error => &["clawd-dizzy.svg", "clawd-error.svg"],
        }
    }
}

/// One rendered pose, cropped to what it draws
pub struct PetImage {
    pub w_px: u32,
    pub h_px: u32,
    /// Premultiplied RGBA8, row 0 at the top
    pub rgba: Vec<u8>,
    /// Where the feet's middle is, as a fraction of the image from its bottom-left corner
    pub feet: (f64, f64),
    /// Height of the head's top edge above the feet (pt). Most poses stand at 9 units; a pose that
    /// squashes or leans has its own.
    pub head: f64,
}

impl PetImage {
    /// Size in points
    pub fn size_pt(&self) -> (f64, f64) {
        (self.w_px as f64 / PX_PER_PT, self.h_px as f64 / PX_PER_PT)
    }
}

/// The poses in [`PetPose::ALL`] order. A pose whose files are missing uses the idle one.
pub struct PetArt {
    pub poses: Vec<PetImage>,
}

/// Load the pet from `dir`, or `None` when the idle pose can't be read
pub fn load(dir: &Path) -> Option<PetArt> {
    let read = |pose: PetPose| pose.files().iter().find_map(|f| std::fs::read(dir.join(f)).ok().and_then(|d| render(&d)));
    let idle = read(PetPose::Idle)?;
    let mut poses = Vec::with_capacity(5);
    for pose in PetPose::ALL {
        let img = if pose == PetPose::Idle { None } else { read(pose) };
        poses.push(img.unwrap_or_else(|| PetImage { w_px: idle.w_px, h_px: idle.h_px, rgba: idle.rgba.clone(), feet: idle.feet, head: idle.head }));
    }
    Some(PetArt { poses })
}

/// The `viewBox` of an SVG document: x, y, width, height
fn view_box(svg: &str) -> Option<[f64; 4]> {
    let start = svg.find("viewBox=")? + "viewBox=".len();
    let quote = svg[start..].chars().next()?;
    let rest = &svg[start + 1..];
    let end = rest.find(quote)?;
    let v: Vec<f64> = rest[..end].split([' ', ',']).filter(|s| !s.is_empty()).filter_map(|s| s.parse().ok()).collect();
    (v.len() == 4 && v[2] > 0.0 && v[3] > 0.0).then(|| [v[0], v[1], v[2], v[3]])
}

/// Render one still frame of a Clawd SVG at [`PT_PER_UNIT`], cropped to its drawn pixels
pub fn render(data: &[u8]) -> Option<PetImage> {
    let text = std::str::from_utf8(data).ok()?;
    let [vx, vy, vw, vh] = view_box(text)?;
    let tree = usvg::Tree::from_data(data, &usvg::Options::default(), &usvg::Resolvers::default()).ok()?;
    let px = PT_PER_UNIT * PX_PER_PT;
    let (w, h) = ((vw * px).round() as u32, (vh * px).round() as u32);
    if w == 0 || h == 0 || w > 2048 || h > 2048 {
        return None;
    }
    let mut pixmap = tiny_skia::Pixmap::new(w, h)?;
    let size = tree.size();
    let t = tiny_skia::Transform::from_scale((w as f64 / size.width() as f64) as f32, (h as f64 / size.height() as f64) as f32);
    resvg::render(&tree, t, &mut pixmap.as_mut());

    // Crop to the drawn pixels
    let data = pixmap.data();
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
    for y in 0..h {
        for x in 0..w {
            if data[((y * w + x) * 4 + 3) as usize] > 0 {
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x + 1);
                y1 = y1.max(y + 1);
            }
        }
    }
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    let (cw, ch) = (x1 - x0, y1 - y0);
    let mut rgba = Vec::with_capacity((cw * ch * 4) as usize);
    for y in y0..y1 {
        let row = ((y * w + x0) * 4) as usize;
        rgba.extend_from_slice(&data[row..row + (cw * 4) as usize]);
    }
    // Feet in pixels from the full image's top-left, then as a fraction of the crop from bottom-left
    let fx = (FEET.0 - vx) * px - x0 as f64;
    let fy = (FEET.1 - vy) * px - y0 as f64;
    let head = head_top(data, w, ((FEET.0 - vx) * px) as u32, px)
        .map(|y| (fy + y0 as f64 - y as f64) / PX_PER_PT)
        .unwrap_or((FEET.1 - HEAD_TOP) * PT_PER_UNIT);
    Some(PetImage { w_px: cw, h_px: ch, rgba, feet: (fx / cw as f64, 1.0 - fy / ch as f64), head })
}

/// The highest row with Clawd's body colour (a clay orange) within 3 units of the middle column `cx`
fn head_top(data: &[u8], w: u32, cx: u32, px: f64) -> Option<u32> {
    let h = data.len() as u32 / (w * 4);
    let reach = (3.0 * px) as u32;
    let (a, b) = (cx.saturating_sub(reach), (cx + reach).min(w));
    (0..h).find(|&y| {
        (a..b).any(|x| {
            let i = ((y * w + x) * 4) as usize;
            let al = data[i + 3] as f64;
            if al < 200.0 {
                return false;
            }
            let (r, g, bl) = (data[i] as f64 * 255.0 / al, data[i + 1] as f64 * 255.0 / al, data[i + 2] as f64 * 255.0 / al);
            r > 170.0 && (90.0..170.0).contains(&g) && (60.0..140.0).contains(&bl) && r - g > 50.0
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A stand-in for a Clawd SVG: a body block on the same grid, with the same viewBox
    const FIXTURE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="-15 -25 45 45" width="500" height="500">
      <rect x="2" y="6" width="11" height="7" fill="#808080"/>
      <rect x="3" y="13" width="9" height="2" fill="#808080"/>
    </svg>"##;

    #[test]
    fn renders_and_crops_to_the_character() {
        let img = render(FIXTURE.as_bytes()).unwrap();
        // 11 x 9 units at 6 px a unit
        assert_eq!((img.w_px, img.h_px), (66, 54));
        assert_eq!(img.rgba.len(), 66 * 54 * 4);
        // Feet: the middle of the bottom edge
        assert!((img.feet.0 - 0.5).abs() < 0.01, "{:?}", img.feet);
        assert!(img.feet.1.abs() < 0.01, "{:?}", img.feet);
        assert_eq!(img.size_pt(), (33.0, 27.0));
        // The fixture is grey, so the head falls back to the standard 9 units
        assert_eq!(img.head, 27.0);
    }

    #[test]
    fn finds_a_lower_head_in_a_squashed_pose() {
        let svg = FIXTURE.replace("#808080", "#DE886D").replace(r#"y="6" width="11" height="7""#, r#"y="10" width="11" height="3""#);
        let img = render(svg.as_bytes()).unwrap();
        assert_eq!(img.head, 15.0, "head 5 units above the feet");
    }

    #[test]
    fn missing_poses_fall_back_to_idle_and_no_idle_means_no_pet() {
        let dir = std::env::temp_dir().join(format!("winter-pet-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(load(&dir).is_none());
        std::fs::write(dir.join("clawd-static-base.svg"), FIXTURE).unwrap();
        let art = load(&dir).unwrap();
        assert_eq!(art.poses.len(), 5);
        assert!(art.poses.iter().all(|p| p.w_px == 66));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn bad_files_are_skipped() {
        assert!(render(b"not svg").is_none());
        assert!(render(br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"></svg>"#).is_none());
    }
}
