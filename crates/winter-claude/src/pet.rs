//! The desktop pet: the layout of its sprite sheet, the timing of each row, and a clock that says
//! which frame to show at a given time. Pure Rust; the app draws the frames.

use std::path::{Component, Path, PathBuf};

/// Frames across a sheet
pub const COLS: u32 = 8;
/// Size of one frame in pixels
pub const CELL_W: u32 = 192;
pub const CELL_H: u32 = 208;
/// Idle frames are this many times longer than the table says, so Clawd rests
pub const IDLE_SLOWDOWN: u32 = 6;

/// Rows in a sheet of this pixel size: (1536, 1872) -> 9, (1536, 2288) -> 11, anything else None
pub fn sheet_rows(w: u32, h: u32) -> Option<u32> {
    if w != COLS * CELL_W || h % CELL_H != 0 {
        return None;
    }
    match h / CELL_H {
        9 => Some(9),
        11 => Some(11),
        _ => None,
    }
}

/// One row of the sheet, in the order the sheet stores them
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Row {
    Idle = 0,
    RunRight = 1,
    RunLeft = 2,
    Waving = 3,
    Jumping = 4,
    Failed = 5,
    Waiting = 6,
    Running = 7,
    Review = 8,
}

impl Row {
    pub const ALL: [Row; 9] = [
        Row::Idle,
        Row::RunRight,
        Row::RunLeft,
        Row::Waving,
        Row::Jumping,
        Row::Failed,
        Row::Waiting,
        Row::Running,
        Row::Review,
    ];

    /// Frame times in ms; the length is the number of frames used
    pub fn durations_ms(self) -> &'static [u32] {
        match self {
            Row::Idle => &[280, 110, 110, 140, 140, 320],
            Row::RunRight | Row::RunLeft => &[120, 120, 120, 120, 120, 120, 120, 220],
            Row::Waving => &[140, 140, 140, 280],
            Row::Jumping => &[140, 140, 140, 140, 280],
            Row::Failed => &[140, 140, 140, 140, 140, 140, 140, 240],
            Row::Waiting => &[150, 150, 150, 150, 150, 260],
            Row::Running => &[120, 120, 120, 120, 120, 220],
            Row::Review => &[150, 150, 150, 150, 150, 280],
        }
    }
}

/// What the pet is doing, as the app's sessions see it
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Anim {
    Idle,
    Working,
    Waiting,
    Review,
    Failed,
    Greeting,
    Hover,
}

impl Anim {
    fn row(self) -> Row {
        match self {
            Anim::Idle => Row::Idle,
            Anim::Working => Row::Running,
            Anim::Waiting => Row::Waiting,
            Anim::Review => Row::Review,
            Anim::Failed => Row::Failed,
            Anim::Greeting => Row::Waving,
            Anim::Hover => Row::Jumping,
        }
    }
}

/// The picture to show now: which frame, and when it next changes (None = never)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Frame {
    pub row: Row,
    pub col: u32,
    /// Absolute time, on the same clock as `now_ms`
    pub wake_ms: Option<u64>,
}

/// Plays one animation at a time. `frame` is a pure function of the state and the time.
#[derive(Clone, Copy, Debug)]
pub struct Player {
    anim: Anim,
    start_ms: u64,
    /// The animation Hover or Greeting replaced, with its start time, so it can carry on afterwards
    under: Option<(Anim, u64)>,
    reduce_motion: bool,
}

impl Player {
    /// Starts in `Anim::Idle` at time 0
    pub fn new(reduce_motion: bool) -> Self {
        Player { anim: Anim::Idle, start_ms: 0, under: None, reduce_motion }
    }

    /// Switches animation at `now_ms`. Asking for the animation already playing does not restart it.
    /// Hover and Greeting play on top of the animation they replace: when that one is set again, it
    /// carries on from its old start time (a finished Review stays at rest instead of replaying).
    pub fn set(&mut self, a: Anim, now_ms: u64) {
        if a == self.anim {
            return;
        }
        let overlay = |x: Anim| matches!(x, Anim::Hover | Anim::Greeting);
        if overlay(a) {
            if !overlay(self.anim) {
                self.under = Some((self.anim, self.start_ms));
            }
        } else {
            let restored = self.under.take().filter(|(base, _)| overlay(self.anim) && *base == a);
            if let Some((_, start)) = restored {
                self.anim = a;
                self.start_ms = start;
                return;
            }
        }
        self.anim = a;
        self.start_ms = now_ms;
    }

    pub fn anim(&self) -> Anim {
        self.anim
    }

    pub fn set_reduce_motion(&mut self, on: bool) {
        self.reduce_motion = on;
    }

    /// The frame to show at `now_ms`. With Reduce Motion, column 0 of the row, and nothing to wake for.
    pub fn frame(&self, now_ms: u64) -> Frame {
        let row = self.anim.row();
        if self.reduce_motion {
            return Frame { row, col: 0, wake_ms: None };
        }
        let now = now_ms.max(self.start_ms);
        let elapsed = now - self.start_ms;
        let durs = row.durations_ms();
        match self.anim {
            Anim::Idle => {
                let (col, wake) = locate(durs, IDLE_SLOWDOWN, self.start_ms, now);
                Frame { row, col, wake_ms: Some(wake) }
            }
            Anim::Working | Anim::Waiting | Anim::Hover => {
                let (col, wake) = locate(durs, 1, self.start_ms, now);
                Frame { row, col, wake_ms: Some(wake) }
            }
            Anim::Review | Anim::Failed | Anim::Greeting => {
                // Play the row three times, then rest in the slow idle loop
                let played = 3 * lap_ms(durs, 1);
                if elapsed < played {
                    let (col, wake) = locate(durs, 1, self.start_ms, now);
                    Frame { row, col, wake_ms: Some(wake) }
                } else {
                    let idle = Row::Idle.durations_ms();
                    let (col, wake) = locate(idle, IDLE_SLOWDOWN, self.start_ms + played, now);
                    Frame { row: Row::Idle, col, wake_ms: Some(wake) }
                }
            }
        }
    }
}

/// Length of one pass over a row, with each frame stretched by `scale`
fn lap_ms(durs: &[u32], scale: u32) -> u64 {
    durs.iter().map(|&d| d as u64 * scale as u64).sum()
}

/// The frame of a looping row that `now` falls in, and the absolute time that frame ends.
/// The caller makes sure `now >= start`.
fn locate(durs: &[u32], scale: u32, start: u64, now: u64) -> (u32, u64) {
    let lap = lap_ms(durs, scale);
    let within = (now - start) % lap;
    let lap_start = now - within;
    let mut end = 0;
    for (i, &d) in durs.iter().enumerate() {
        end += d as u64 * scale as u64;
        if within < end {
            return (i as u32, lap_start + end);
        }
    }
    // Unreachable for a non-empty row, since `within` is below the lap length
    (durs.len().saturating_sub(1) as u32, lap_start + end)
}

/// A pet folder's `pet.json`, with the defaults filled in
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Manifest {
    pub id: String,
    pub display_name: String,
    /// The sheet's file name, relative to the pet folder
    pub sheet: String,
}

/// Reads a pet's `pet.json` text. Missing keys, or text that is not JSON, fall back to the folder
/// name and `spritesheet.webp`.
pub fn parse_manifest(json: &str, folder: &str) -> Manifest {
    let value: serde_json::Value = serde_json::from_str(json).unwrap_or(serde_json::Value::Null);
    let text = |key: &str, default: &str| {
        value
            .get(key)
            .and_then(|v| v.as_str())
            .unwrap_or(default)
            .to_string()
    };
    Manifest {
        id: text("id", folder),
        display_name: text("displayName", folder),
        sheet: text("spritesheetPath", "spritesheet.webp"),
    }
}

/// The sheet's full path inside the pet folder `dir`. None when the sheet name is absolute, is
/// empty, or climbs out of the folder with `..`.
pub fn sheet_file(dir: &Path, m: &Manifest) -> Option<PathBuf> {
    let path = Path::new(&m.sheet);
    let has_name = path.components().any(|c| matches!(c, Component::Normal(_)));
    let plain = path.components().all(|c| matches!(c, Component::Normal(_) | Component::CurDir));
    (has_name && plain).then(|| dir.join(path))
}

/// The top of Clawd's head in one frame: (x centre in px, y in px from the top), from
/// premultiplied RGBA8 with row 0 at the top. None when the frame has no body colour.
pub fn head_top(rgba: &[u8], w: u32, h: u32) -> Option<(f32, u32)> {
    let (w, h) = (w as usize, h as usize);
    if rgba.len() < w * h * 4 {
        return None;
    }
    let is_body = |x: usize, y: usize| -> bool {
        let i = (y * w + x) * 4;
        let a = rgba[i + 3] as u32;
        if a < 200 {
            return false;
        }
        // Un-premultiply to get the colour as it is drawn
        let unpm = |c: u8| (c as u32 * 255 / a).min(255) as i32;
        let (r, g, b) = (unpm(rgba[i]), unpm(rgba[i + 1]), unpm(rgba[i + 2]));
        r > 170 && (90..170).contains(&g) && (60..140).contains(&b) && r - g > 50
    };
    for y in 0..h {
        let row_hits: Vec<usize> = (0..w).filter(|&x| is_body(x, y)).collect();
        if row_hits.len() < 8 {
            continue;
        }
        // The centre is the mean x of this row and the 3 rows below it
        let (mut sum, mut count) = (0usize, 0usize);
        for yy in y..(y + 4).min(h) {
            for x in (0..w).filter(|&x| is_body(x, yy)) {
                sum += x;
                count += 1;
            }
        }
        return Some((sum as f32 / count as f32, y as u32));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test] fn sheet_sizes() {
        assert_eq!(sheet_rows(1536, 1872), Some(9));
        assert_eq!(sheet_rows(1536, 2288), Some(11));
        assert_eq!(sheet_rows(1536, 1871), None);
        assert_eq!(sheet_rows(768, 936), None);
        assert_eq!(sheet_rows(0, 0), None);
    }
    #[test] fn row_tables_match_codex() {
        assert_eq!(Row::Idle.durations_ms(), &[280, 110, 110, 140, 140, 320]);
        assert_eq!(Row::Running.durations_ms(), &[120, 120, 120, 120, 120, 220]);
        assert_eq!(Row::Waiting.durations_ms(), &[150, 150, 150, 150, 150, 260]);
        assert_eq!(Row::Failed.durations_ms().len(), 8);
        assert_eq!(Row::Waving.durations_ms(), &[140, 140, 140, 280]);
    }
    #[test] fn idle_is_six_times_slower_and_loops() {
        let p = Player::new(false);
        assert_eq!(p.frame(0), Frame { row: Row::Idle, col: 0, wake_ms: Some(1680) });
        assert_eq!(p.frame(1680).col, 1);
        assert_eq!(p.frame(6599).col, 5);
        assert_eq!(p.frame(6600), Frame { row: Row::Idle, col: 0, wake_ms: Some(6600 + 1680) });
    }
    #[test] fn working_loops_its_row() {
        let mut p = Player::new(false);
        p.set(Anim::Working, 1000);
        assert_eq!(p.frame(1000), Frame { row: Row::Running, col: 0, wake_ms: Some(1120) });
        assert_eq!(p.frame(1000 + 820).col, 0); // one lap is 5 * 120 + 220
        assert_eq!(p.frame(1000 + 820 * 7 + 130).col, 1);
    }
    #[test] fn review_plays_three_times_then_idles() {
        let mut p = Player::new(false);
        p.set(Anim::Review, 0);
        let lap = 5 * 150 + 280;
        assert_eq!(p.frame(3 * lap - 1).row, Row::Review);
        assert_eq!(p.frame(3 * lap), Frame { row: Row::Idle, col: 0, wake_ms: Some(3 * lap + 1680) });
        assert_eq!(p.anim(), Anim::Review); // the state holds; only the picture idles
    }
    #[test] fn same_anim_does_not_restart() {
        let mut p = Player::new(false);
        p.set(Anim::Waiting, 0);
        p.set(Anim::Waiting, 400);
        assert_eq!(p.frame(400).col, 2);
    }
    #[test] fn reduce_motion_is_one_still_frame() {
        let mut p = Player::new(true);
        p.set(Anim::Failed, 50);
        assert_eq!(p.frame(9999), Frame { row: Row::Failed, col: 0, wake_ms: None });
    }
    #[test] fn manifest_defaults_and_escape() {
        let m = parse_manifest(r#"{"displayName":"Clawd"}"#, "clawd");
        assert_eq!((m.id.as_str(), m.display_name.as_str(), m.sheet.as_str()), ("clawd", "Clawd", "spritesheet.webp"));
        assert_eq!(parse_manifest("not json", "x").sheet, "spritesheet.webp");
        let dir = std::path::Path::new("/pets/clawd");
        let with = |s: &str| Manifest { id: "a".into(), display_name: "a".into(), sheet: s.into() };
        assert_eq!(sheet_file(dir, &with("s.png")), Some(dir.join("s.png")));
        assert_eq!(sheet_file(dir, &with("../s.png")), None);
        assert_eq!(sheet_file(dir, &with("/etc/s.png")), None);
    }
    #[test] fn head_top_finds_the_body() {
        // 40 x 40, a clay block from x 10..30, y 12..30, with one stray clay pixel above it
        let (w, h) = (40u32, 40u32);
        let mut px = vec![0u8; (w * h * 4) as usize];
        let mut put = |x: u32, y: u32| { let i = ((y * w + x) * 4) as usize; px[i..i + 4].copy_from_slice(&[222, 136, 109, 255]); };
        for y in 12..30 { for x in 10..30 { put(x, y); } }
        put(20, 5);
        let (cx, top) = head_top(&px, w, h).unwrap();
        assert_eq!(top, 12);
        assert!((cx - 19.5).abs() < 0.01);
        assert!(head_top(&vec![0u8; (w * h * 4) as usize], w, h).is_none());
    }

    #[test] fn finished_review_stays_at_rest_after_hover() {
        let mut p = Player::new(false);
        p.set(Anim::Review, 0);
        let lap = 5 * 150 + 280;
        p.set(Anim::Hover, 3 * lap + 500);
        assert_eq!(p.frame(3 * lap + 600).row, Row::Jumping);
        p.set(Anim::Review, 3 * lap + 1000);
        assert_eq!(p.frame(3 * lap + 1000).row, Row::Idle);
    }
    #[test] fn review_mid_lap_continues_after_hover() {
        let mut p = Player::new(false);
        p.set(Anim::Review, 1000);
        p.set(Anim::Greeting, 1300);
        p.set(Anim::Hover, 1400); // overlay to overlay keeps the base
        p.set(Anim::Review, 1800);
        assert_eq!(p.frame(1800), Player { anim: Anim::Review, start_ms: 1000, under: None, reduce_motion: false }.frame(1800));
        assert_eq!(p.frame(1800).col, 5); // 800 ms in: 4 frames of 150, then the fifth
    }
    #[test] fn a_base_set_again_after_another_base_starts_fresh() {
        let mut p = Player::new(false);
        p.set(Anim::Working, 0);
        p.set(Anim::Review, 100);
        p.set(Anim::Working, 200);
        p.set(Anim::Review, 300);
        assert_eq!(p.frame(300), Frame { row: Row::Review, col: 0, wake_ms: Some(450) });
        // a different base after an overlay also starts fresh
        p.set(Anim::Hover, 400);
        p.set(Anim::Failed, 500);
        assert_eq!(p.frame(500).col, 0);
        assert_eq!(p.frame(500).row, Row::Failed);
    }
    #[test] fn a_time_before_the_start_shows_the_first_frame() {
        let mut p = Player::new(false);
        p.set(Anim::Working, 1000);
        assert_eq!(p.frame(500), p.frame(1000));
    }
    #[test] fn the_next_change_is_always_in_the_future() {
        for anim in [Anim::Idle, Anim::Working, Anim::Waiting, Anim::Review, Anim::Failed, Anim::Greeting, Anim::Hover] {
            let mut p = Player::new(false);
            p.set(anim, 1000);
            for now in (0..30_000u64).step_by(37) {
                let f = p.frame(now);
                assert!(f.wake_ms.unwrap() > now, "{anim:?} at {now}: {f:?}");
            }
        }
    }
    #[test] fn greeting_and_failed_rest_in_idle_after_three_laps() {
        for (anim, row, lap) in [(Anim::Greeting, Row::Waving, 140 * 3 + 280), (Anim::Failed, Row::Failed, 140 * 7 + 240)] {
            let mut p = Player::new(false);
            p.set(anim, 0);
            assert_eq!(p.frame(3 * lap - 1).row, row);
            assert_eq!(p.frame(3 * lap), Frame { row: Row::Idle, col: 0, wake_ms: Some(3 * lap + 1680) });
        }
    }
}
