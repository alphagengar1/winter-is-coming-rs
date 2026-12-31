//! The corner: the animated pet in its own small panel at the bottom right of the main display,
//! and above it the tray's panel with one row per Claude Code session. Each panel is exactly as
//! big as what it draws, so empty space never swallows clicks. Left of the pet stands the limits
//! gauge, pixel-art bars in a panel of their own; a click on it opens and closes the numbers
//! card to its left, a fourth panel that takes no clicks at all. The pet, the gauge and the card
//! rest see-through and turn solid while the pointer is on them or something needs the user.
//!
//! The pet view is also the frame timer's target and reports timer, hover and clicks to the app
//! (`claude_corner_tick`, `claude_corner_hover`, `claude_pet_clicked`); the app calls back into
//! [`Corner::tick`] and [`Corner::hover`]. The gauge view reports its hover and clicks the same way
//! (`claude_gauge_hover`, `claude_limits_clicked`).

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::c_void;
use std::ptr::NonNull;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::Instant;

use block2::RcBlock;
use objc2::rc::{Retained, Weak};
use objc2::runtime::AnyObject;
use objc2::{define_class, msg_send, sel, AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, Message};
use objc2_app_kit::{
    NSAnimatablePropertyContainer, NSAnimationContext, NSBackingStoreType, NSBitmapImageFileType, NSBitmapImageRep, NSButton,
    NSColor, NSEvent, NSFont, NSFontAttributeName, NSFontWeightMedium, NSForegroundColorAttributeName, NSPanel, NSResponder,
    NSScreen, NSScrollElasticity, NSScrollView, NSStatusWindowLevel, NSText, NSTextField, NSTrackingArea, NSTrackingAreaOptions, NSView,
    NSViewBoundsDidChangeNotification, NSWindowStyleMask,
};
use objc2_core_foundation::{CFRetained, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{CGBitmapContextCreateImage, CGColorSpace, CGContext, CGImage};
use objc2_foundation::{
    NSAttributedString, NSDictionary, NSNotification, NSNotificationCenter, NSPoint, NSRect, NSRunLoop, NSRunLoopCommonModes,
    NSRange, NSSize, NSString, NSTimer,
};
use objc2_quartz_core::{kCAFilterNearest, kCAGravityResize, CALayer, CATransaction};
use winter_claude::limits::{self, GaugeBar, Level};
use winter_claude::pet::{Anim, Player};
use winter_claude::tray::{Row, RowKind};

use super::delegate::Delegate;
use super::petart::{self, PetArt};
use super::rowlook::{self, RowState, ROW_GAP, TRAY_W};

/// Distance of the pet's centre from the main display's right edge (where the old still pet stood)
pub const PET_INSET: f64 = 56.0;
/// The tray's right edge from the screen's right edge, and its top from the visible top
const TRAY_MARGIN: f64 = 12.0;
/// Space between the pet (or the screen's bottom) and the tray
const TRAY_LIFT: f64 = 6.0;
/// Rows shown before the tray scrolls
const TRAY_ROWS: usize = 4;
/// Space between the numbers card and the gauge
const LIMITS_GAP: f64 = 6.0;
/// Badge diameter
/// Seconds rows and the tray take to fade in or out
const FADE: f64 = 0.18;
/// How see-through the pet, the gauge and the numbers card are at rest
const REST_ALPHA: f64 = 0.35;
/// Seconds they stay solid after the latest wake
const AWAKE_FOR: f64 = 3.0;
/// Seconds they take to turn solid, and to go back to rest
const WAKE_FADE: f64 = 0.25;
const REST_FADE: f64 = 0.8;
/// One lap of the wave is 140 * 3 + 280 ms; a greeting is three laps
const GREET_MS: u64 = 3 * 700;
const PILL_W: f64 = 84.0;
/// The tray never gets shorter than this (or than its rows), however little room the screen has
const MIN_TRAY_H: f64 = 80.0;
const PILL_H: f64 = 20.0;

// MARK: Placement maths (pure)

/// A rectangle in a cell's points, y counted down from the cell's top
#[derive(Clone, Copy, Debug, PartialEq)]
struct Rect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

impl Rect {
    fn union(self, o: Rect) -> Rect {
        let (x0, y0) = (self.x.min(o.x), self.y.min(o.y));
        let (x1, y1) = ((self.x + self.w).max(o.x + o.w), (self.y + self.h).max(o.y + o.h));
        Rect { x: x0, y: y0, w: x1 - x0, h: y1 - y0 }
    }
}

fn cell_h(cell_pt: f64) -> f64 {
    cell_pt * 208.0 / 192.0
}

/// The part of the cell anything is drawn in, in cell points
fn bbox_rect(bbox: (f32, f32, f32, f32), cell_pt: f64) -> Rect {
    let ch = cell_h(cell_pt);
    Rect { x: bbox.0 as f64 * cell_pt, y: bbox.1 as f64 * ch, w: bbox.2 as f64 * cell_pt, h: bbox.3 as f64 * ch }
}

/// Where a hat goes, in points at pet size 96: its size, how far its bottom reaches below the head
/// top, and how far it is moved right of the head's centre (see `petart::HatImage`)
#[derive(Clone, Copy, Debug, PartialEq)]
struct HatFit {
    size: (f64, f64),
    sit: f64,
    dx: f64,
}

/// The hat for a head top (fractions of the cell): its bottom `hat.sit` below the head top, its
/// centre `hat.dx` right of the head's centre, everything scaled by `cell_pt / 96`
fn cap_rect(head: (f32, f32), cell_pt: f64, hat: HatFit) -> Rect {
    let s = cell_pt / 96.0;
    let (w, h) = (hat.size.0 * s, hat.size.1 * s);
    let (hx, hy) = (head.0 as f64 * cell_pt, head.1 as f64 * cell_h(cell_pt));
    Rect { x: hx - w / 2.0 + hat.dx * s, y: hy + hat.sit * s - h, w, h }
}

// MARK: The badge, in pixel art

/// The badge's outline and digits: the near-black warm brown of Clawd's eyes
const BADGE_INK: [u8; 3] = [34, 24, 20];
/// The badge's fill for Working rows: a light neutral grey
const BADGE_WORKING: [f64; 3] = [0.78, 0.78, 0.8];
/// Badge height in art pixels: the outline, a row of fill, the 5-pixel digit, a row of fill, the
/// outline. (At 7 rows the digit touched the outline and an "8" or "0" lost its shape.)
const BADGE_H: usize = 9;
/// One digit's badge width in art pixels (the badge's left edge is placed for this width)
const BADGE_W1: usize = 7;
/// Pixel values in `badge_pixels`
const PX_CLEAR: u8 = 0;
const PX_INK: u8 = 1;
const PX_FILL: u8 = 2;

/// A 3 x 5 pixel font: each row's three bits, left pixel in the high bit
fn glyph(c: char) -> [u8; 5] {
    match c {
        '0' => [0b111, 0b101, 0b101, 0b101, 0b111],
        '1' => [0b010, 0b110, 0b010, 0b010, 0b111],
        '2' => [0b111, 0b001, 0b111, 0b100, 0b111],
        '3' => [0b111, 0b001, 0b111, 0b001, 0b111],
        '4' => [0b101, 0b101, 0b111, 0b001, 0b001],
        '5' => [0b111, 0b100, 0b111, 0b001, 0b111],
        '6' => [0b111, 0b100, 0b111, 0b101, 0b111],
        '7' => [0b111, 0b001, 0b001, 0b001, 0b001],
        '8' => [0b111, 0b101, 0b111, 0b101, 0b111],
        '9' => [0b111, 0b101, 0b111, 0b001, 0b111],
        '+' => [0b000, 0b010, 0b111, 0b010, 0b000],
        _ => [0; 5],
    }
}

/// The badge for `count` (1 or more) as art pixels, row 0 at the top: (width, height, pixels),
/// each `PX_CLEAR`, `PX_INK` or `PX_FILL`. A rounded box (corners cut by one pixel), 9 tall, with
/// a one-pixel ink outline, filled, with the number in ink and a pixel of fill all round it: 1-9
/// as one digit (7 wide), more as "9+" (11 wide).
fn badge_pixels(count: usize) -> (usize, usize, Vec<u8>) {
    let text: Vec<char> = if count > 9 { vec!['9', '+'] } else { count.to_string().chars().collect() };
    let w = text.len() * 3 + (text.len() - 1) + 4;
    let h = BADGE_H;
    let mut px = vec![PX_FILL; w * h];
    for y in 0..h {
        for x in 0..w {
            let edge_x = x == 0 || x == w - 1;
            let edge_y = y == 0 || y == h - 1;
            px[y * w + x] = if edge_x && edge_y {
                PX_CLEAR
            } else if edge_x || edge_y {
                PX_INK
            } else {
                PX_FILL
            };
        }
    }
    for (i, c) in text.iter().enumerate() {
        let x0 = 2 + i * 4;
        for (row, bits) in glyph(*c).iter().enumerate() {
            for col in 0..3 {
                if bits & (0b100 >> col) != 0 {
                    px[(2 + row) * w + x0 + col] = PX_INK;
                }
            }
        }
    }
    (w, h, px)
}

// MARK: The awake mark, in pixel art

/// The awake mark's fill: a warm yellow
const AWAKE_FILL: [f64; 3] = [0.98, 0.82, 0.40];
/// Steam pixels in `awake_pixels`, and the colour they are drawn in
const PX_STEAM: u8 = 3;
const AWAKE_STEAM: [u8; 3] = [250, 248, 244];
/// The awake mark's size in art pixels
const AWAKE_W: usize = 7;
const AWAKE_H: usize = 7;

/// The awake mark, a coffee cup with steam, as art pixels, row 0 at the top: (width, height,
/// pixels), each `PX_CLEAR`, `PX_INK`, `PX_FILL` or `PX_STEAM`. Two wisps of steam over a cup with
/// a handle on its right, in a one-pixel ink outline.
fn awake_pixels() -> (usize, usize, Vec<u8>) {
    const ROWS: [&str; AWAKE_H] = ["..w.w..", ".w.w...", "#####..", "#ooo###", "#ooo#.#", "#ooo###", ".###..."];
    let mut px = Vec::with_capacity(AWAKE_W * AWAKE_H);
    for row in ROWS {
        px.extend(row.chars().map(|c| match c {
            '#' => PX_INK,
            'o' => PX_FILL,
            'w' => PX_STEAM,
            _ => PX_CLEAR,
        }));
    }
    (AWAKE_W, AWAKE_H, px)
}

// MARK: The limits gauge, in pixel art

/// Cells in one bar of the gauge: 10% each
const GAUGE_CELLS: usize = 10;
/// One cell in art pixels
const GAUGE_CELL_W: usize = 2;
const GAUGE_CELL_H: usize = 3;
/// One bar in art pixels: the cells inside a one-pixel outline
const GAUGE_W: usize = GAUGE_CELLS * GAUGE_CELL_W + 2;
const GAUGE_BAR_H: usize = GAUGE_CELL_H + 2;
/// Space between the gauge and the resting body, in art pixels
const GAUGE_GAP_PX: f64 = 2.0;
/// An unlit cell: a dark slate, lighter than the outline and far from every lit colour
const GAUGE_UNLIT: [u8; 3] = [68, 70, 82];
const PX_UNLIT: u8 = 3;

/// Height of a gauge of `bars` bars in art pixels: the bars with one clear row between them
fn gauge_h(bars: usize) -> usize {
    bars * GAUGE_BAR_H + bars.saturating_sub(1)
}

/// The gauge as art pixels, row 0 at the top: (width, height, pixels), each `PX_CLEAR`, `PX_INK`,
/// `PX_FILL` (a lit cell) or `PX_UNLIT`. One bar per entry of `lit`, the first on top, each a
/// rounded box (corners cut by one pixel) with a one-pixel ink outline around ten cells, each two
/// pixels wide and three high; `lit[i]` cells of bar `i` are lit, from the left.
fn gauge_pixels(lit: &[usize]) -> (usize, usize, Vec<u8>) {
    let (w, h) = (GAUGE_W, gauge_h(lit.len()));
    let mut px = vec![PX_CLEAR; w * h];
    for (bar, lit) in lit.iter().enumerate() {
        let y0 = bar * (GAUGE_BAR_H + 1);
        for y in 0..GAUGE_BAR_H {
            for x in 0..w {
                let edge_x = x == 0 || x == w - 1;
                let edge_y = y == 0 || y == GAUGE_BAR_H - 1;
                px[(y0 + y) * w + x] = if edge_x && edge_y {
                    PX_CLEAR
                } else if edge_x || edge_y {
                    PX_INK
                } else if (x - 1) / GAUGE_CELL_W < *lit {
                    PX_FILL
                } else {
                    PX_UNLIT
                };
            }
        }
    }
    (w, h, px)
}

/// The gauge's colours, one RGBA per art pixel: the badge's ink for the outline, each bar's lit
/// cells in its level's colour (the rows' green, amber and red), unlit cells in `GAUGE_UNLIT`.
/// `key` is one (lit cells, level) per bar.
fn gauge_rgba(key: &[(usize, Level)]) -> (usize, usize, Vec<[u8; 4]>) {
    let lit: Vec<usize> = key.iter().map(|k| k.0).collect();
    let (w, h, px) = gauge_pixels(&lit);
    let rgba = px
        .iter()
        .enumerate()
        .map(|(i, p)| match *p {
            PX_INK => [BADGE_INK[0], BADGE_INK[1], BADGE_INK[2], 255],
            PX_FILL => {
                let c = rowlook::level_accent(key[i / w / (GAUGE_BAR_H + 1)].1);
                [to8(c[0]), to8(c[1]), to8(c[2]), 255]
            }
            PX_UNLIT => [GAUGE_UNLIT[0], GAUGE_UNLIT[1], GAUGE_UNLIT[2], 255],
            _ => [0, 0, 0, 0],
        })
        .collect();
    (w, h, rgba)
}

/// What the gauge draws for these bars: lit cells and level per bar. It is redrawn only when
/// this changes, not with every percent.
fn gauge_key(bars: &[GaugeBar]) -> Vec<(usize, Level)> {
    bars.iter().map(|b| (limits::cells(b.percent, GAUGE_CELLS), b.level)).collect()
}

/// Whether the pet and the gauge let clicks through and hear nothing of the pointer: only with
/// hover switched off (`hover_mode` false), and then whenever nothing keeps them solid: no answer
/// waited for, no wake still running (`now` before `awake_until`), and no pointer on them since
/// they turned solid. Once solid for news they behave as with hover on, until they rest again.
fn passes_through(hover_mode: bool, needs_answer: bool, pointer_on_it: bool, now: f64, awake_until: f64) -> bool {
    !hover_mode && !(needs_answer || pointer_on_it || now < awake_until)
}

/// Whether point `p` (x, y) is inside rectangle `r` (x, y, w, h)
fn point_in(p: (f64, f64), r: (f64, f64, f64, f64)) -> bool {
    p.0 >= r.0 && p.1 >= r.1 && p.0 < r.0 + r.2 && p.1 < r.1 + r.3
}

/// How solid the pet, the gauge and the numbers card are: full while `held` (the pointer is on
/// the pet or the gauge, or a session waits for an answer) and until `awake_until` (the latest
/// wake plus `AWAKE_FOR`), else at rest. Times in seconds on one clock.
fn target_alpha(held: bool, now: f64, awake_until: f64) -> f64 {
    if held || now < awake_until {
        1.0
    } else {
        REST_ALPHA
    }
}

fn to8(v: f64) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// The resting body's box, from one frame's alpha (row 0 at the top): from the first to the last
/// row with a solid run of pixels (not a stray pixel), as wide as the solid pixels in those rows.
/// (left, top, right, bottom) in pixels, right and bottom exclusive.
fn body_box(alpha: &[u8], w: usize, h: usize) -> Option<(usize, usize, usize, usize)> {
    let solid = |x: usize, y: usize| alpha[y * w + x] > 128;
    let run = |y: &usize| (0..w).filter(|&x| solid(x, *y)).count() >= 8;
    let top = (0..h).find(run)?;
    let bottom = (0..h).rev().find(run)?;
    let (left, right) = (top..=bottom).flat_map(|y| (0..w).filter(move |&x| solid(x, y))).fold((w, 0), |(l, r), x| (l.min(x), r.max(x)));
    Some((left, top, right + 1, bottom + 1))
}

/// Bottom-left of the gauge (`gauge`: w, h): left of the resting body (`body`: x, y, w, h, global
/// points) by `gap`, centred on its height, in whole points, kept inside the screen's visible
/// frame (`vis`: x, y, w, h)
fn gauge_place(body: (f64, f64, f64, f64), gauge: (f64, f64), gap: f64, vis: (f64, f64, f64, f64)) -> (f64, f64) {
    let x = (body.0 - gap - gauge.0).round().min(vis.0 + vis.2 - gauge.0).max(vis.0);
    let y = (body.1 + (body.3 - gauge.1) / 2.0).round().min(vis.1 + vis.3 - gauge.1).max(vis.1);
    (x, y)
}

/// The top-right corner of the resting body, from one frame's alpha (row 0 at the top): the
/// first row with a solid run of pixels (the head top, not a stray pixel) and the rightmost solid
/// pixel within the four rows from there (the head's side, not the arms further down). (right
/// edge exclusive, top) in pixels.
fn head_corner(alpha: &[u8], w: usize, h: usize) -> Option<(usize, usize)> {
    let solid = |x: usize, y: usize| alpha[y * w + x] > 128;
    let top = (0..h).find(|&y| (0..w).filter(|&x| solid(x, y)).count() >= 8)?;
    let right = (top..(top + 4).min(h)).flat_map(|y| (0..w).filter(move |&x| solid(x, y))).max()?;
    Some((right + 1, top))
}

/// The top-left corner of the resting body, as `head_corner` finds the top-right: (left edge, top)
/// in pixels.
fn head_corner_left(alpha: &[u8], w: usize, h: usize) -> Option<(usize, usize)> {
    let solid = |x: usize, y: usize| alpha[y * w + x] > 128;
    let top = (0..h).find(|&y| (0..w).filter(|&x| solid(x, y)).count() >= 8)?;
    let left = (top..(top + 4).min(h)).flat_map(|y| (0..w).filter(move |&x| solid(x, y))).min()?;
    Some((left, top))
}

/// Where the awake mark sits, in cell points: about half over the head's top-left corner (`corner`,
/// cell points), moved left to clear the cap on the resting frame, in whole points
fn awake_rect(corner: (f64, f64), cap: Option<Rect>, px: f64) -> Rect {
    let (w, h) = (AWAKE_W as f64 * px, AWAKE_H as f64 * px);
    let mut x = corner.0 - w / 2.0;
    if let Some(c) = cap {
        x = x.min(c.x - w);
    }
    Rect { x: x.round(), y: (corner.1 - h / 2.0).round(), w, h }
}

/// Where the badge sits, in cell points: about half over the head's top-right corner (`corner`,
/// cell points), its left edge placed for a one-digit badge (a wider "9+" grows to the right),
/// kept clear of the cap on the resting frame, in whole points. `px` is one art pixel in points.
fn badge_rect(corner: (f64, f64), cap: Option<Rect>, px: f64, w_px: usize) -> Rect {
    let (w1, h) = (BADGE_W1 as f64 * px, BADGE_H as f64 * px);
    let mut x = corner.0 - w1 / 2.0;
    if let Some(c) = cap {
        x = x.max(c.x + c.w);
    }
    Rect { x: x.round(), y: (corner.1 - h / 2.0).round(), w: w_px as f64 * px, h }
}

/// What the pet panel must hold, in cell points: the body over all frames, the hat on every head
/// (none with no hat), the badge at its widest (`badge`) and the awake mark (`awake`), grown out
/// to whole points. Its bottom edge is the feet (the bottom of `bbox`). Rows without frames (the
/// sideways runs are not loaded) are skipped.
fn content_rect(
    bbox: (f32, f32, f32, f32),
    heads: &[Vec<Option<(f32, f32)>>],
    cell_pt: f64,
    hat: Option<HatFit>,
    badge: Option<Rect>,
    awake: Option<Rect>,
) -> Rect {
    let body = bbox_rect(bbox, cell_pt);
    let mut r = body;
    for b in [badge, awake].into_iter().flatten() {
        r = r.union(b);
    }
    if let Some(hat) = hat {
        for head in heads.iter().flatten().flatten() {
            r = r.union(cap_rect(*head, cell_pt, hat));
        }
    }
    let bottom = body.y + body.h;
    let (x0, y0, x1) = (r.x.floor(), r.y.floor(), (r.x + r.w).ceil());
    Rect { x: x0, y: y0, w: x1 - x0, h: (bottom - y0).ceil() }
}

/// Bottom-left of the pet panel (global points): the pet's centre (`pet_cx` into the panel)
/// `PET_INSET` from the right edge, moved left if the panel would cross that edge
fn pet_origin(content: Rect, pet_cx: f64, screen_max_x: f64, feet_y: f64) -> (f64, f64) {
    let mut x = (screen_max_x - PET_INSET - pet_cx).round();
    if x + content.w > screen_max_x {
        x = screen_max_x - content.w;
    }
    (x, feet_y.round())
}

/// Rows stacked with gaps: total height
fn stack_height(heights: &[f64]) -> f64 {
    if heights.is_empty() {
        return 0.0;
    }
    heights.iter().sum::<f64>() + ROW_GAP * (heights.len() - 1) as f64
}

/// The tray's height: every row, but no more than the first four and `max_h` (never below
/// `MIN_TRAY_H`). A first row taller than that scrolls.
fn tray_height(heights: &[f64], max_h: f64) -> f64 {
    let all = stack_height(heights);
    let four = stack_height(&heights[..heights.len().min(TRAY_ROWS)]);
    all.min(four).min(max_h.max(MIN_TRAY_H.min(all)))
}

/// The rows' visible height and, when rows overflow it, the strip under them for the "+N more"
/// pill (the pill never covers a row, so it can never hide a button)
fn tray_view(heights: &[f64], max_h: f64) -> (f64, f64) {
    let h = tray_height(heights, max_h);
    if stack_height(heights) > h + 0.5 {
        let strip = PILL_H + ROW_GAP;
        (tray_height(heights, max_h - strip), strip)
    } else {
        (h, 0.0)
    }
}

/// Where the tray goes: (left x, bottom y, the most height it may take), from the top of what it
/// sits on (`anchor_top`) and the screen's visible frame (x, y, w, h). It stays inside the visible
/// frame: right edge `TRAY_MARGIN` in from its right side (a Dock on the right does not cover it),
/// bottom never below its bottom plus the lift (a tall Dock does not either).
fn tray_place(anchor_top: f64, vis: (f64, f64, f64, f64)) -> (f64, f64, f64) {
    let bottom = anchor_top.max(vis.1) + TRAY_LIFT;
    let x = vis.0 + vis.2 - TRAY_MARGIN - TRAY_W;
    (x, bottom, vis.1 + vis.3 - TRAY_MARGIN - bottom)
}

/// Bottom-left of the numbers card (`card`: w, h): left of the gauge (`gauge`: x, y, w, h) by
/// `LIMITS_GAP`, bottoms level, kept inside the screen's visible frame (`vis`: x, y, w, h)
fn limits_place(gauge: (f64, f64, f64, f64), card: (f64, f64), vis: (f64, f64, f64, f64)) -> (f64, f64) {
    let x = (gauge.0 - LIMITS_GAP - card.0).min(vis.0 + vis.2 - card.0).max(vis.0);
    let y = gauge.1.min(vis.1 + vis.3 - card.1).max(vis.1);
    (x, y)
}

/// A Permission row is out of sight above the scroll view's visible part (scrolled `scroll_y`
/// down, `view_h` high): one that fits but whose top is cut, or one taller than the view whose
/// bottom (its buttons) is above the visible bottom. Then the tray scrolls to the top.
fn permission_lost(heights: &[f64], permission: &[bool], scroll_y: f64, view_h: f64) -> bool {
    row_tops(heights).iter().zip(heights).zip(permission).any(|((t, h), p)| {
        *p && if *h <= view_h + 0.5 { *t < scroll_y - 0.5 } else { t + h < scroll_y + view_h - 0.5 }
    })
}

/// Whether a layout scrolls the tray to the top, and whether a jump stays owed afterwards. It
/// jumps when the first row changed, when a Permission row that is new or rebuilt in this update
/// would be out of sight, or when such a jump was held back earlier. While the user is typing in
/// the tray it never jumps (that would pull their field out of view); the jump is owed instead and
/// happens on the first layout after they stop.
fn decide_jump(first_changed: bool, fresh_permission_lost: bool, typing: bool, owed: bool) -> (bool, bool) {
    let want = first_changed || fresh_permission_lost || owed;
    if typing {
        (false, want)
    } else {
        (want, false)
    }
}

/// Whether a rebuilt row's reply field gets the keyboard back: the row was rebuilt while its reply
/// field had the keyboard in the key tray panel, it is still replying, and its new view really has
/// a reply field (a row that became a Permission row has none: its box counts as closed)
fn should_refocus(rebuilt: bool, replying: bool, had_keyboard: bool, new_has_field: bool) -> bool {
    rebuilt && replying && had_keyboard && new_has_field
}

/// The keyboard invariant, checked after every `set_rows` and every tray layout: the tray panel
/// keeps the keyboard only while a text view or field inside a live row has it (a reply field's
/// editor, or an expanded detail box with a selection). Otherwise it gives the keyboard back,
/// unless the panel is about to hide (no rows, or the tray off): then the fade-out ends with the
/// panel ordered out, which drops the keyboard itself, and a row arriving before that is checked
/// again on its own layout.
fn must_release(panel_key: bool, responder_in_live_row: bool, rows_left: bool, hiding: bool) -> bool {
    panel_key && !responder_in_live_row && rows_left && !hiding
}

/// Text typed in reply boxes that are not on screen right now (the row turned into a Permission
/// row while replying), by row number, to put back when the row gets a reply field again
#[derive(Debug, Default)]
struct ReplyStash(HashMap<u64, String>);

impl ReplyStash {
    /// One rebuilt row: `typed` is what its old reply field held. Returns the text to put into the
    /// new view's field; with no field, the text is kept here for later.
    fn rebuilt(&mut self, row_no: u64, replying: bool, typed: Option<String>, new_has_field: bool) -> Option<String> {
        if !replying {
            self.0.remove(&row_no);
            return None;
        }
        let text = typed.or_else(|| self.0.remove(&row_no));
        if new_has_field {
            text
        } else {
            if let Some(t) = text {
                self.0.insert(row_no, t);
            }
            None
        }
    }

    /// Keep only rows that are still there and still replying
    fn keep(&mut self, replying_rows: &[u64]) {
        self.0.retain(|n, _| replying_rows.contains(n));
    }
}

/// Which incoming rows are Permission rows new or rebuilt in this update (only those may pull the
/// tray to the top)
fn fresh_permission(kinds: &[RowKind], plans: &[Plan]) -> Vec<bool> {
    kinds.iter().zip(plans).map(|(k, p)| *k == RowKind::Permission && matches!(p, Plan::Build(_))).collect()
}

/// Whether a row below the fold is a Permission row (then the "+N more" pill takes its colour)
fn permission_below(heights: &[f64], permission: &[bool], scroll_y: f64, view_h: f64) -> bool {
    let fold = scroll_y + view_h + 0.5;
    row_tops(heights).iter().zip(heights).zip(permission).any(|((t, h), p)| *p && t + h > fold)
}

/// Where the caret goes in a reply field given back the keyboard after a rebuild: the saved
/// selection (location, length) cut to the text's length (UTF-16 units), or the end of the text
fn caret(saved: Option<(usize, usize)>, len: usize) -> (usize, usize) {
    match saved {
        Some((loc, n)) => {
            let loc = loc.min(len);
            (loc, n.min(len - loc))
        }
        None => (len, 0),
    }
}

/// Where the pet's feet stand: on the snow under it (one point into it) when there is a ground;
/// with none (snow paused), on the visible frame's bottom, which is above a Dock at the bottom and
/// the screen's bottom edge otherwise
fn feet_y(ground: Option<f64>, frame_min_y: f64, visible_min_y: f64) -> f64 {
    ground.map(|g| g - 1.0).unwrap_or(visible_min_y.max(frame_min_y))
}

/// Whether moving the tray (the ground under the pet changed) needs a full layout: only when the
/// panel is now taller than the room it has; otherwise moving its origin is enough
fn needs_full_layout(panel_h: f64, max_h: f64) -> bool {
    panel_h > max_h + 0.5
}

/// What decides whether a row's view can be kept: everything drawn. Hover lives in the row view
/// itself, and `updated` changes on every event of the session while nothing drawn changes, so
/// neither forces a rebuild.
fn row_key(row: &Row, st: &RowState, placeholder: &'static str) -> (Row, RowState, &'static str) {
    (Row { updated: 0.0, ..row.clone() }, RowState { hovered: false, ..*st }, placeholder)
}

/// What to do with one incoming row's view
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Plan {
    /// Reuse the view at this index of the old list
    Keep(usize),
    /// Build a new view; `Some(i)` when it replaces the old view at index `i` (same row, changed)
    Build(Option<usize>),
}

/// Match the new rows against the old ones by row number: an unchanged row (equal key) keeps its
/// view, a changed or new one is built. Also returns the old indices whose row number is gone.
fn plan_rows<K: PartialEq>(old: &[(u64, K)], new: &[(u64, K)]) -> (Vec<Plan>, Vec<usize>) {
    let plans = new
        .iter()
        .map(|(n, k)| match old.iter().position(|(o, _)| o == n) {
            Some(i) if old[i].1 == *k => Plan::Keep(i),
            Some(i) => Plan::Build(Some(i)),
            None => Plan::Build(None),
        })
        .collect();
    let gone = old.iter().enumerate().filter(|(_, (o, _))| !new.iter().any(|(n, _)| n == o)).map(|(i, _)| i).collect();
    (plans, gone)
}

/// Top of each row in the stack
fn row_tops(heights: &[f64]) -> Vec<f64> {
    let mut y = 0.0;
    heights
        .iter()
        .map(|h| {
            let top = y;
            y += h + ROW_GAP;
            top
        })
        .collect()
}

/// Rows whose bottom is below the visible part (scrolled `scroll_y` down, `view_h` high)
fn more_count(heights: &[f64], scroll_y: f64, view_h: f64) -> usize {
    let fold = scroll_y + view_h + 0.5;
    row_tops(heights).iter().zip(heights).filter(|(t, h)| *t + *h > fold).count()
}

/// Scroll offset one row further down: the top of the next row, no further than the end
fn next_scroll(heights: &[f64], scroll_y: f64, view_h: f64) -> f64 {
    let end = (stack_height(heights) - view_h).max(0.0);
    let next = row_tops(heights).into_iter().find(|t| *t > scroll_y + 0.5).unwrap_or(end);
    next.min(end)
}

// MARK: Classes

define_class!(
    /// A corner window. It can take keys when a reply box in it is clicked (borderless panels cannot
    /// by default), without making this app the active app. One that ignores the mouse (the numbers
    /// card) never takes them.
    #[unsafe(super(NSPanel))]
    #[thread_kind = MainThreadOnly]
    #[name = "WinterCornerPanel"]
    pub struct CornerPanel;

    impl CornerPanel {
        #[unsafe(method(canBecomeKeyWindow))]
        fn can_become_key(&self) -> bool {
            !self.ignoresMouseEvents()
        }
    }
);

/// Retries for a pet callback that found the app busy, spaced `RETRY_MS` apart (about 5 s in all)
const RETRIES: u32 = 100;
const RETRY_MS: u64 = 50;
/// Whether the pointer is over the pet, as last reported by AppKit
static HOVER_INSIDE: AtomicBool = AtomicBool::new(false);
/// Clicks on the pet not yet handed to the app
static CLICKS: AtomicU32 = AtomicU32::new(0);
/// Whether the pointer is over the limits gauge, as last reported by AppKit
static GAUGE_HOVER_INSIDE: AtomicBool = AtomicBool::new(false);
/// Clicks on the limits gauge not yet handed to the app
static GAUGE_CLICKS: AtomicU32 = AtomicU32::new(0);
/// One queued retry at most per kind of callback: [tick, hover, click, gauge click, gauge hover]
static PENDING: [AtomicBool; 5] =
    [AtomicBool::new(false), AtomicBool::new(false), AtomicBool::new(false), AtomicBool::new(false), AtomicBool::new(false)];

/// What the pet view and the gauge view report to the app
#[derive(Clone, Copy)]
enum Report {
    Tick = 0,
    Hover = 1,
    Click = 2,
    GaugeClick = 3,
    GaugeHover = 4,
}

/// Hand `r` to the app. The state is read when it runs, so one late delivery carries every
/// event of its kind since: hover takes the latest inside/outside, clicks are counted (an even
/// number cancels out), and a tick just shows the frame for now.
fn run_report(r: Report, a: &mut super::App) {
    match r {
        Report::Tick => a.claude_corner_tick(),
        Report::Hover => a.claude_corner_hover(HOVER_INSIDE.load(Ordering::Relaxed)),
        Report::Click => {
            if CLICKS.swap(0, Ordering::Relaxed) % 2 == 1 {
                a.claude_pet_clicked();
            }
        }
        Report::GaugeClick => {
            if GAUGE_CLICKS.swap(0, Ordering::Relaxed) % 2 == 1 {
                a.claude_limits_clicked();
            }
        }
        Report::GaugeHover => a.claude_gauge_hover(GAUGE_HOVER_INSIDE.load(Ordering::Relaxed)),
    }
}

/// Run `r` on the app; when the app is busy further up the stack, try again a little later (one
/// queued retry per kind), so a lost timer tick, hover or click never freezes the pet. Gives up
/// after `RETRIES` when there is no app at all.
fn deliver(r: Report) {
    if PENDING[r as usize].load(Ordering::Relaxed) {
        return; // the queued retry will carry this event
    }
    if super::with_app(|a| run_report(r, a)).is_none() {
        PENDING[r as usize].store(true, Ordering::Relaxed);
        retry(r, RETRIES);
    }
}

fn retry(r: Report, tries: u32) {
    let Ok(when) = dispatch2::DispatchTime::try_from(std::time::Duration::from_millis(RETRY_MS)) else {
        give_up(r);
        return;
    };
    let _ = dispatch2::DispatchQueue::main().after(when, move || {
        if super::with_app(|a| run_report(r, a)).is_some() {
            PENDING[r as usize].store(false, Ordering::Relaxed);
        } else if tries == 0 {
            give_up(r);
        } else {
            retry(r, tries - 1);
        }
    });
}

/// Stop retrying `r`: clear its pending mark, and forget clicks that were never handed over
fn give_up(r: Report) {
    PENDING[r as usize].store(false, Ordering::Relaxed);
    match r {
        Report::Click => CLICKS.store(0, Ordering::Relaxed),
        Report::GaugeClick => GAUGE_CLICKS.store(0, Ordering::Relaxed),
        _ => {}
    }
}

define_class!(
    /// The pet: draws through its layers, and is the frame timer's target
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "WinterPetView"]
    pub struct PetView;

    impl PetView {
        #[unsafe(method(cornerTick:))]
        fn corner_tick(&self, _t: &NSTimer) {
            deliver(Report::Tick);
        }

        #[unsafe(method(mouseEntered:))]
        fn mouse_entered(&self, _e: &NSEvent) {
            HOVER_INSIDE.store(true, Ordering::Relaxed);
            deliver(Report::Hover);
        }

        #[unsafe(method(mouseExited:))]
        fn mouse_exited(&self, _e: &NSEvent) {
            HOVER_INSIDE.store(false, Ordering::Relaxed);
            deliver(Report::Hover);
        }

        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _e: Option<&NSEvent>) -> bool {
            true
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, _e: &NSEvent) {}

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, _e: &NSEvent) {
            CLICKS.fetch_add(1, Ordering::Relaxed);
            deliver(Report::Click);
        }
    }
);

define_class!(
    /// The limits gauge: draws through its layers; a click on it opens or closes the numbers card,
    /// and the pointer on it keeps the corner solid
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "WinterGaugeView"]
    pub struct GaugeView;

    impl GaugeView {
        #[unsafe(method(mouseEntered:))]
        fn mouse_entered(&self, _e: &NSEvent) {
            GAUGE_HOVER_INSIDE.store(true, Ordering::Relaxed);
            deliver(Report::GaugeHover);
        }

        #[unsafe(method(mouseExited:))]
        fn mouse_exited(&self, _e: &NSEvent) {
            GAUGE_HOVER_INSIDE.store(false, Ordering::Relaxed);
            deliver(Report::GaugeHover);
        }

        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _e: Option<&NSEvent>) -> bool {
            true
        }

        /// Taken so the matching mouse up comes here
        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, _e: &NSEvent) {}

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, _e: &NSEvent) {
            GAUGE_CLICKS.fetch_add(1, Ordering::Relaxed);
            deliver(Report::GaugeClick);
        }
    }
);

define_class!(
    /// The tray's rows, top to bottom
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "WinterTrayStack"]
    pub struct TrayStack;

    impl TrayStack {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        // No hitTest override here: the clip view above would take a click in a gap anyway. The
        // gaps draw nothing, so a click there goes through the window's transparent pixels.
    }
);

define_class!(
    /// The tray panel's content: the rows' scroll view and the pill. Its own empty parts (the
    /// strip beside the pill) take no clicks.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "WinterTrayBox"]
    pub struct TrayBox;

    impl TrayBox {
        #[unsafe(method(hitTest:))]
        fn hit_test(&self, p: NSPoint) -> *mut NSView {
            let hit: *mut NSView = unsafe { msg_send![super(self), hitTest: p] };
            if std::ptr::eq(hit.cast::<AnyObject>(), (self as *const Self).cast::<AnyObject>()) {
                std::ptr::null_mut()
            } else {
                hit
            }
        }
    }
);

pub struct MoreIvars {
    scroll: RefCell<Option<Weak<NSScrollView>>>,
    heights: RefCell<Vec<f64>>,
    /// Per row: is it a Permission row
    permission: RefCell<Vec<bool>>,
}

define_class!(
    /// The "+N more" pill along the tray's bottom edge. It follows the scroll position itself and
    /// scrolls one row when clicked.
    #[unsafe(super(NSButton))]
    #[thread_kind = MainThreadOnly]
    #[name = "WinterTrayMore"]
    #[ivars = MoreIvars]
    pub struct TrayMore;

    impl TrayMore {
        #[unsafe(method(moreClicked:))]
        fn more_clicked(&self, _sender: &AnyObject) {
            self.scroll_one();
        }

        #[unsafe(method(trayScrolled:))]
        fn tray_scrolled(&self, _n: &NSNotification) {
            self.refresh();
        }

        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _e: Option<&NSEvent>) -> bool {
            true
        }
    }
);

impl TrayMore {
    fn new(mtm: MainThreadMarker, scroll: &NSScrollView) -> Retained<Self> {
        let this = Self::alloc(mtm)
            .set_ivars(MoreIvars { scroll: RefCell::new(Some(Weak::new(scroll))), heights: RefCell::default(), permission: RefCell::default() });
        let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(PILL_W, PILL_H));
        let me: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: frame] };
        me.setBordered(false);
        let me_obj: &AnyObject = &me;
        unsafe {
            me.setTarget(Some(me_obj));
            me.setAction(Some(sel!(moreClicked:)));
        }
        me.setWantsLayer(true);
        if let Some(l) = me.layer() {
            l.setCornerRadius(PILL_H / 2.0);
            l.setBackgroundColor(Some(&NSColor::colorWithSRGBRed_green_blue_alpha(0.24, 0.25, 0.3, 0.96).CGColor()));
        }
        let clip = scroll.contentView();
        clip.setPostsBoundsChangedNotifications(true);
        unsafe {
            let clip_obj: &AnyObject = &clip;
            NSNotificationCenter::defaultCenter().addObserver_selector_name_object(
                me_obj,
                sel!(trayScrolled:),
                Some(NSViewBoundsDidChangeNotification),
                Some(clip_obj),
            );
        }
        me.setHidden(true);
        me
    }

    fn scroll(&self) -> Option<Retained<NSScrollView>> {
        self.ivars().scroll.borrow().as_ref().and_then(|w| w.load())
    }

    fn set_rows(&self, h: &[f64], permission: &[bool]) {
        *self.ivars().heights.borrow_mut() = h.to_vec();
        *self.ivars().permission.borrow_mut() = permission.to_vec();
        self.refresh();
    }

    /// Show the count of rows below the fold, or hide when there are none
    fn refresh(&self) {
        let Some(scroll) = self.scroll() else { return };
        let b = scroll.contentView().bounds();
        let heights = self.ivars().heights.borrow();
        let n = more_count(&heights, b.origin.y, b.size.height);
        self.setHidden(n == 0);
        if n > 0 {
            // A hidden request is never behind a neutral pill
            let urgent = permission_below(&heights, &self.ivars().permission.borrow(), b.origin.y, b.size.height);
            let (bg, ink, alpha) = if urgent {
                (rowlook::accent(RowKind::Permission), [0.1, 0.08, 0.06], 0.95)
            } else {
                ([0.24, 0.25, 0.3], [0.92, 0.93, 0.95], 0.96)
            };
            if let Some(l) = self.layer() {
                l.setBackgroundColor(Some(&NSColor::colorWithSRGBRed_green_blue_alpha(bg[0], bg[1], bg[2], alpha).CGColor()));
            }
            let font = NSFont::systemFontOfSize_weight(11.0, unsafe { NSFontWeightMedium });
            let ink = NSColor::colorWithSRGBRed_green_blue_alpha(ink[0], ink[1], ink[2], 1.0);
            let keys = unsafe { [NSFontAttributeName, NSForegroundColorAttributeName] };
            let (f, i): (&AnyObject, &AnyObject) = (&font, &ink);
            let attrs = NSDictionary::from_slices(&keys, &[f, i]);
            let text = unsafe {
                NSAttributedString::initWithString_attributes(
                    NSAttributedString::alloc(),
                    &NSString::from_str(&format!("+{n} more")),
                    Some(&attrs),
                )
            };
            self.setAttributedTitle(&text);
        }
    }

    fn scroll_one(&self) {
        let Some(scroll) = self.scroll() else { return };
        let clip = scroll.contentView();
        let b = clip.bounds();
        let y = next_scroll(&self.ivars().heights.borrow(), b.origin.y, b.size.height);
        clip.scrollToPoint(NSPoint::new(0.0, y));
        scroll.reflectScrolledClipView(&clip);
        self.refresh();
    }
}

// MARK: Helpers

fn make_panel(mtm: MainThreadMarker, shadow: bool) -> Retained<CornerPanel> {
    let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(10.0, 10.0));
    let panel: Retained<CornerPanel> = unsafe {
        msg_send![
            CornerPanel::alloc(mtm),
            initWithContentRect: frame,
            styleMask: NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel,
            backing: NSBackingStoreType::Buffered,
            defer: false
        ]
    };
    unsafe { panel.setReleasedWhenClosed(false) };
    panel.setHidesOnDeactivate(false);
    panel.setBecomesKeyOnlyIfNeeded(true);
    panel.setFloatingPanel(true);
    panel.setLevel(NSStatusWindowLevel);
    panel.setOpaque(false);
    panel.setBackgroundColor(Some(&NSColor::clearColor()));
    panel.setHasShadow(shadow);
    panel.setCollectionBehavior(super::overlay::all_spaces());
    panel
}

/// The display at the global origin (the one with the menu bar at launch)
fn main_screen(mtm: MainThreadMarker) -> Option<Retained<NSScreen>> {
    let screens = NSScreen::screens(mtm);
    screens
        .iter()
        .find(|s| {
            let f = s.frame();
            f.origin.x == 0.0 && f.origin.y == 0.0
        })
        .or_else(|| NSScreen::mainScreen(mtm))
}

/// Row `row_no`'s reply field: an editable text field with that tag (a request button's tag can
/// be the same number, so the tag alone is not enough). The same test `rowlook` uses.
fn find_reply_field(view: &NSView, row_no: u64) -> Option<Retained<NSTextField>> {
    for sub in view.subviews().iter() {
        if let Some(f) = sub.downcast_ref::<NSTextField>() {
            if f.tag() == row_no as isize && f.isEditable() {
                return Some(f.retain());
            }
            continue;
        }
        if let Some(f) = find_reply_field(&sub, row_no) {
            return Some(f);
        }
    }
    None
}

fn ns_rect(x: f64, y: f64, w: f64, h: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
}

fn image_obj(img: &CGImage) -> &AnyObject {
    // A CGImage is a CF object, which is an Objective-C object
    unsafe { &*(img as *const CGImage).cast::<AnyObject>() }
}

/// An image of `w` x `h` art pixels from `badge_pixels`, in the badge's colours (see `art_image`)
fn badge_image(w: usize, h: usize, px: &[u8], fill: [f64; 3], block: usize) -> Option<CFRetained<CGImage>> {
    let fill = [to8(fill[0]), to8(fill[1]), to8(fill[2])];
    let art: Vec<[u8; 4]> = px
        .iter()
        .map(|p| match *p {
            PX_INK => [BADGE_INK[0], BADGE_INK[1], BADGE_INK[2], 255],
            PX_FILL => [fill[0], fill[1], fill[2], 255],
            _ => [0, 0, 0, 0],
        })
        .collect();
    art_image(w, h, &art, block)
}

/// An image of `w` x `h` art pixels (`art`: one RGBA each, row 0 at the top), each art pixel a
/// `block` x `block` square of image pixels. Drawing the blocks into the image keeps the edges
/// crisp wherever it is scaled with smoothing (renderInContext ignores the nearest filter).
fn art_image(w: usize, h: usize, art: &[[u8; 4]], block: usize) -> Option<CFRetained<CGImage>> {
    let block = block.max(1);
    let (iw, ih) = (w * block, h * block);
    let mut rgba = vec![0u8; iw * ih * 4];
    for y in 0..ih {
        for x in 0..iw {
            let c = art[(y / block) * w + x / block];
            rgba[(y * iw + x) * 4..(y * iw + x) * 4 + 4].copy_from_slice(&c);
        }
    }
    let space = CGColorSpace::new_device_rgb()?;
    let raw = unsafe { CGBitmapContextCreate(rgba.as_mut_ptr().cast(), iw, ih, 8, iw * 4, Some(&space), PREMULTIPLIED_LAST) }?;
    let ctx: CFRetained<CGContext> = unsafe { CFRetained::from_raw(raw) };
    // CreateImage copies the pixels, so `rgba` may go afterwards
    CGBitmapContextCreateImage(Some(&ctx))
}

/// The resting frame's (idle, first) alpha, row 0 at the top: (alpha, width, height)
fn rest_alpha(art: &PetArt) -> Option<(Vec<u8>, usize, usize)> {
    let (rgba, w, h) = art.pixels(0, 0)?;
    Some((rgba.chunks_exact(4).map(|p| p[3]).collect(), w, h))
}

fn new_layer() -> Retained<CALayer> {
    let l = CALayer::new();
    l.setContentsGravity(unsafe { kCAGravityResize });
    l.setMagnificationFilter(unsafe { kCAFilterNearest });
    l.setMinificationFilter(unsafe { kCAFilterNearest });
    l
}

/// Animate `change` (an alpha change through an `animator()` proxy) over [`FADE`], then run `done`
fn fade(change: impl Fn() + 'static, done: Option<Box<dyn Fn()>>) {
    fade_over(FADE, change, done);
}

/// Animate `change` over `secs` seconds, then run `done`
fn fade_over(secs: f64, change: impl Fn() + 'static, done: Option<Box<dyn Fn()>>) {
    let changes = RcBlock::new(move |ctx: NonNull<NSAnimationContext>| {
        unsafe { ctx.as_ref() }.setDuration(secs);
        change();
    });
    let done = done.map(RcBlock::new);
    NSAnimationContext::runAnimationGroup_completionHandler(&changes, done.as_deref());
}

// MARK: Corner

pub struct Corner {
    mtm: MainThreadMarker,
    delegate: Retained<Delegate>,
    clock: Instant,
    /// Snapshot mode: lay out, never order panels on screen
    offscreen: bool,

    pet_panel: Retained<CornerPanel>,
    pet_view: Retained<PetView>,
    root: Retained<CALayer>,
    sprite: Retained<CALayer>,
    /// The hat's layer: hidden with no hat, or on a frame without a head
    cap: Retained<CALayer>,
    /// Where the hat goes; None = no hat
    hat: Option<HatFit>,
    badge: Retained<CALayer>,
    /// The awake mark (a coffee cup), and whether it is shown
    awake: Retained<CALayer>,
    awake_on: bool,
    /// The resting head's top-left corner (fractions of the cell), where the awake mark sits
    rest_corner_left: Option<(f64, f64)>,
    /// The resting head's top-right corner (fractions of the cell), where the badge sits
    rest_corner: Option<(f64, f64)>,
    /// The badge's width in art pixels as last drawn
    badge_w_px: usize,
    art: Option<PetArt>,
    cell_pt: f64,
    content: Rect,
    pet_on: bool,
    reduce_motion: bool,
    player: Player,
    /// What the sessions say; hover and the greeting sit on top of it
    base: Anim,
    greet_until: Option<u64>,
    hovering: bool,
    timer: Option<Retained<NSTimer>>,
    ground: Option<f64>,
    /// Display asleep or locked: no frame timer
    suspended: bool,
    /// A jump to the top held back while the user typed in the tray
    jump_owed: bool,
    /// Typed replies of rows that have no reply field right now
    stash: ReplyStash,

    tray_panel: Retained<CornerPanel>,
    tray_box: Retained<TrayBox>,
    scroll: Retained<NSScrollView>,
    stack: Retained<TrayStack>,
    more: Retained<TrayMore>,
    tray_on: bool,
    rows: Vec<(u64, Retained<NSView>)>,
    /// What `rows` was built from (the previous `set_rows` call), to reuse unchanged views
    last: Vec<(Row, u64, RowState, &'static str)>,
    heights: Vec<f64>,
    /// Bumped on every show or hide of the tray, so a stale fade-out does not hide it
    tray_gen: Rc<Cell<u64>>,

    /// The limits gauge left of the pet, up whenever the pet is
    gauge_panel: Retained<CornerPanel>,
    gauge_view: Retained<GaugeView>,
    gauge_root: Retained<CALayer>,
    gauge: Retained<CALayer>,
    /// What the gauge draws now (`gauge_key`): one entry per bar
    gauge_key: Vec<(usize, Level)>,
    /// The pointer is over the gauge
    gauge_hover: bool,
    /// The resting body's box (left, top, right, bottom; fractions of the cell), which the gauge
    /// stands beside
    rest_body: Option<(f64, f64, f64, f64)>,

    /// The numbers card left of the gauge, up while `limits_open`
    limits_panel: Retained<CornerPanel>,
    limits_open: bool,
    /// The card is up or fading in (false while it fades out)
    limits_shown: bool,
    /// What the card was last built from; None before the first `set_limits`
    limits_last: Option<limits::View>,
    /// Bumped on every show or hide of the card, so a stale fade-out does not hide it
    limits_gen: Rc<Cell<u64>>,

    /// A session waits for the user's answer: the corner stays solid
    needs_answer: bool,
    /// `claude_pet_hover`: the pointer on the pet or the gauge turns them solid and they take
    /// clicks. Off, they do neither until something needs attention.
    hover_mode: bool,
    /// The pet and gauge panels ignore the mouse now (`passes_through`)
    pass_through: bool,
    /// Until when the corner stays solid after the latest wake, in seconds on `clock`
    awake_until: f64,
    /// How solid the pet, gauge and card panels are (set) now: 1, or `REST_ALPHA`. The one place
    /// their alpha comes from; only `update_alpha` and the card's show change it.
    alpha: f64,
}

impl Corner {
    pub fn new(mtm: MainThreadMarker, delegate: Retained<Delegate>) -> Self {
        // Pet
        let pet_panel = make_panel(mtm, false);
        // Setting this at all, even to false, turns off AppKit's rule that a click on a see-through
        // pixel falls through to the window below. The pet jumps on hover, so the spot under the
        // pointer is often empty, and the click must still fold the tray: the whole box counts.
        pet_panel.setIgnoresMouseEvents(false);
        let pet_view: Retained<PetView> = unsafe { msg_send![PetView::alloc(mtm), initWithFrame: ns_rect(0.0, 0.0, 10.0, 10.0)] };
        let root = CALayer::new();
        pet_view.setLayer(Some(&root));
        pet_view.setWantsLayer(true);
        let sprite = new_layer();
        let cap = new_layer();
        let santa = petart::santa_hat();
        unsafe { cap.setContents(Some(image_obj(&santa.image))) };
        cap.setHidden(true);
        // A bitmap at art-pixel size, scaled up with the nearest filter like the sprite and the cap
        let badge = new_layer();
        badge.setHidden(true);
        root.addSublayer(&sprite);
        root.addSublayer(&cap);
        let awake = new_layer();
        awake.setHidden(true);
        root.addSublayer(&badge);
        root.addSublayer(&awake);
        let opts = NSTrackingAreaOptions::MouseEnteredAndExited | NSTrackingAreaOptions::ActiveAlways | NSTrackingAreaOptions::InVisibleRect;
        let owner: &AnyObject = &pet_view;
        let area = unsafe {
            NSTrackingArea::initWithRect_options_owner_userInfo(NSTrackingArea::alloc(), ns_rect(0.0, 0.0, 0.0, 0.0), opts, Some(owner), None)
        };
        pet_view.addTrackingArea(&area);
        pet_panel.setContentView(Some(&pet_view));

        // Tray
        let tray_panel = make_panel(mtm, true);
        let tray_box: Retained<TrayBox> = unsafe { msg_send![TrayBox::alloc(mtm), initWithFrame: ns_rect(0.0, 0.0, TRAY_W, 10.0)] };
        let scroll = NSScrollView::initWithFrame(NSScrollView::alloc(mtm), ns_rect(0.0, 0.0, TRAY_W, 10.0));
        scroll.setDrawsBackground(false);
        scroll.setHasVerticalScroller(false);
        scroll.setHasHorizontalScroller(false);
        scroll.contentView().setDrawsBackground(false);
        let stack: Retained<TrayStack> = unsafe { msg_send![TrayStack::alloc(mtm), initWithFrame: ns_rect(0.0, 0.0, TRAY_W, 10.0)] };
        scroll.setDocumentView(Some(&stack));
        let more = TrayMore::new(mtm, &scroll);
        tray_box.addSubview(&scroll);
        tray_box.addSubview(&more);
        tray_panel.setContentView(Some(&tray_box));

        // Limits gauge: like the pet panel, the whole box takes the click (see above), a click
        // never gives it the keyboard (nothing in it wants keys), and it hears the pointer come
        // and go
        let gauge_panel = make_panel(mtm, false);
        gauge_panel.setIgnoresMouseEvents(false);
        let gauge_view: Retained<GaugeView> = unsafe { msg_send![GaugeView::alloc(mtm), initWithFrame: ns_rect(0.0, 0.0, 10.0, 10.0)] };
        let gauge_root = CALayer::new();
        gauge_view.setLayer(Some(&gauge_root));
        gauge_view.setWantsLayer(true);
        let gauge = new_layer();
        gauge_root.addSublayer(&gauge);
        let owner: &AnyObject = &gauge_view;
        let area = unsafe {
            NSTrackingArea::initWithRect_options_owner_userInfo(NSTrackingArea::alloc(), ns_rect(0.0, 0.0, 0.0, 0.0), opts, Some(owner), None)
        };
        gauge_view.addTrackingArea(&area);
        gauge_panel.setContentView(Some(&gauge_view));

        // Numbers card: something to read, never to click. Clicks go to whatever is under it,
        // and it cannot become the key window (see `CornerPanel`).
        let limits_panel = make_panel(mtm, true);
        limits_panel.setIgnoresMouseEvents(true);

        Corner {
            mtm,
            delegate,
            clock: Instant::now(),
            offscreen: false,
            pet_panel,
            pet_view,
            root,
            sprite,
            cap,
            hat: Some(HatFit { size: santa.size, sit: santa.sit, dx: santa.dx }),
            badge,
            awake,
            awake_on: false,
            rest_corner_left: None,
            rest_corner: None,
            badge_w_px: BADGE_W1,
            art: None,
            cell_pt: 96.0,
            content: Rect { x: 0.0, y: 0.0, w: 1.0, h: 1.0 },
            pet_on: false,
            reduce_motion: false,
            player: Player::new(false),
            base: Anim::Idle,
            greet_until: None,
            hovering: false,
            timer: None,
            ground: None,
            suspended: false,
            jump_owed: false,
            stash: ReplyStash::default(),
            tray_panel,
            tray_box,
            scroll,
            stack,
            more,
            tray_on: true,
            rows: Vec::new(),
            last: Vec::new(),
            heights: Vec::new(),
            tray_gen: Rc::new(Cell::new(0)),
            gauge_panel,
            gauge_view,
            gauge_root,
            gauge,
            gauge_key: vec![(0, Level::Ok)],
            gauge_hover: false,
            rest_body: None,
            limits_panel,
            limits_open: false,
            limits_shown: false,
            limits_last: None,
            limits_gen: Rc::new(Cell::new(0)),
            needs_answer: false,
            hover_mode: true,
            pass_through: false,
            awake_until: 0.0,
            alpha: 1.0,
        }
    }

    fn now_s(&self) -> f64 {
        self.clock.elapsed().as_secs_f64()
    }

    fn now_ms(&self) -> u64 {
        self.clock.elapsed().as_millis() as u64
    }

    fn pet_shown(&self) -> bool {
        self.pet_on && self.art.is_some()
    }

    // MARK: Pet

    pub fn set_art(&mut self, art: Option<PetArt>, cell_pt: f64) {
        self.art = art;
        self.cell_pt = cell_pt;
        let rest = self.art.as_ref().and_then(rest_alpha);
        let frac = |x: usize, y: usize, w: usize, h: usize| (x as f64 / w as f64, y as f64 / h as f64);
        self.rest_corner = rest.as_ref().and_then(|(a, w, h)| head_corner(a, *w, *h).map(|(r, t)| frac(r, t, *w, *h)));
        self.rest_corner_left = rest.as_ref().and_then(|(a, w, h)| head_corner_left(a, *w, *h).map(|(l, t)| frac(l, t, *w, *h)));
        self.rest_body = rest.as_ref().and_then(|(a, w, h)| {
            body_box(a, *w, *h).map(|(x0, y0, x1, y1)| {
                let ((x0, y0), (x1, y1)) = (frac(x0, y0, *w, *h), frac(x1, y1, *w, *h));
                (x0, y0, x1, y1)
            })
        });
        if self.art.is_some() {
            self.content = self.compute_content();
            self.layout_pet_layers();
            self.layout_gauge();
        }
        self.update_pet();
    }

    /// Lay out the art already held at a new cell size (panel, layers, cap and badge, place, tray
    /// anchor), keeping the art and the animation clock. Nothing happens with no art or the same size.
    pub fn set_size(&mut self, cell_pt: f64) {
        if self.art.is_none() || cell_pt == self.cell_pt {
            return;
        }
        self.cell_pt = cell_pt;
        self.content = self.compute_content();
        self.layout_pet_layers();
        self.layout_gauge();
        if self.pet_shown() {
            self.place_pet();
            // Redraw the current frame so the cap takes the new scale; the player is not touched
            let now = self.now_ms();
            self.show_at(now);
        }
        self.relayout();
    }

    /// Put a hat on the pet, or take it off (`None`). Works at any time, pet showing or not: the
    /// picture is swapped and the panel, badge and gauge are laid out again at once, so a bigger
    /// hat is never cut off and the panel shrinks back to the bare pet with no hat. The corner
    /// starts with the Santa hat.
    pub fn set_hat(&mut self, hat: Option<petart::HatImage>) {
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        match &hat {
            Some(h) => unsafe { self.cap.setContents(Some(image_obj(&h.image))) },
            None => {
                unsafe { self.cap.setContents(None) };
                self.cap.setHidden(true);
            }
        }
        CATransaction::commit();
        self.hat = hat.map(|h| HatFit { size: h.size, sit: h.sit, dx: h.dx });
        if self.art.is_none() {
            return;
        }
        self.content = self.compute_content();
        self.layout_pet_layers();
        self.layout_gauge();
        if self.pet_shown() {
            self.place_pet();
            // Redraw the current frame so the hat lands in the new panel; the player is not touched
            let now = self.now_ms();
            self.show_at(now);
        }
        self.relayout();
    }

    /// The hat the pet wears, in points at pet size 96: its size and how far it reaches into the
    /// head; `None` with no hat (the smoke report prints it, to show the hat followed the season)
    pub fn hat_worn(&self) -> Option<((f64, f64), f64)> {
        self.hat.map(|h| (h.size, h.sit))
    }

    /// While suspended (display asleep or locked) no frame timer runs; on resume the animation
    /// picks up from the current time
    pub fn set_suspended(&mut self, on: bool) {
        if on == self.suspended {
            return;
        }
        self.suspended = on;
        if on {
            self.cancel_timer();
        } else {
            self.wake();
        }
        self.update_gauge();
    }

    pub fn set_pet_visible(&mut self, on: bool) {
        if on != self.pet_on {
            self.pet_on = on;
            self.update_pet();
        }
    }

    pub fn set_reduce_motion(&mut self, on: bool) {
        self.reduce_motion = on;
        self.player.set_reduce_motion(on);
        if on {
            self.greet_until = None;
        }
        self.apply();
    }

    pub fn set_anim(&mut self, a: Anim) {
        self.base = a;
        self.apply();
    }

    /// Play the wave three times, then return to the set animation. Nothing under Reduce Motion.
    pub fn greet(&mut self) {
        if self.reduce_motion || !self.pet_shown() {
            return;
        }
        self.greet_until = Some(self.now_ms() + GREET_MS);
        self.wake();
    }

    pub fn set_ground(&mut self, y: Option<f64>) {
        if y != self.ground {
            self.ground = y;
            if self.pet_shown() {
                self.place_pet();
            }
            self.place_tray();
        }
    }

    pub fn set_badge(&mut self, n: usize, top: Option<RowKind>) {
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        self.badge.setHidden(n == 0);
        if n > 0 {
            let fill = match top.unwrap_or(RowKind::Working) {
                RowKind::Working => BADGE_WORKING,
                k => rowlook::accent(k),
            };
            let (w, h, px) = badge_pixels(n);
            // Enough image pixels per art pixel for a 4x picture; a few kB
            let block = (self.art_px() * 4.0).ceil() as usize;
            if let Some(img) = badge_image(w, h, &px, fill, block) {
                unsafe { self.badge.setContents(Some(image_obj(&img))) };
            }
            self.badge_w_px = w;
            if let Some(r) = self.badge_at(w) {
                self.badge.setFrame(self.to_layer(r));
            }
        }
        CATransaction::commit();
    }

    /// Show or hide the awake mark (the app is holding the Mac awake for a session)
    pub fn set_awake(&mut self, on: bool) {
        if on == self.awake_on {
            return;
        }
        self.awake_on = on;
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        self.awake.setHidden(!on);
        if on {
            self.draw_awake();
        }
        CATransaction::commit();
    }

    /// Draw the awake mark's bitmap and put it in place
    fn draw_awake(&self) {
        let (w, h, px) = awake_pixels();
        let block = (self.art_px() * 4.0).ceil() as usize;
        let art: Vec<[u8; 4]> = px
            .iter()
            .map(|p| match *p {
                PX_INK => [BADGE_INK[0], BADGE_INK[1], BADGE_INK[2], 255],
                PX_FILL => [to8(AWAKE_FILL[0]), to8(AWAKE_FILL[1]), to8(AWAKE_FILL[2]), 255],
                PX_STEAM => [AWAKE_STEAM[0], AWAKE_STEAM[1], AWAKE_STEAM[2], 255],
                _ => [0, 0, 0, 0],
            })
            .collect();
        if let Some(img) = art_image(w, h, &art, block) {
            unsafe { self.awake.setContents(Some(image_obj(&img))) };
        }
        if let Some(r) = self.awake_at() {
            self.awake.setFrame(self.to_layer(r));
        }
    }

    /// The frame timer fired
    pub fn tick(&mut self) {
        // `show_at` stops the timer it replaces, so no second timer chain can start
        self.apply();
    }

    pub fn hover(&mut self, inside: bool) {
        if !self.pet_shown() {
            return;
        }
        // While clicks pass through, the pointer does not count (a late report may still come)
        self.hovering = inside && !self.pass_through;
        if inside || self.pass_through {
            self.apply();
        } else if self.hover_mode {
            // It lingers after the pointer leaves
            self.wake();
        } else {
            // With hover off the pointer leaving starts nothing new
            self.apply();
        }
    }

    /// The pointer entered or left the limits gauge
    pub fn gauge_hover(&mut self, inside: bool) {
        if !self.gauge_wanted() {
            return;
        }
        self.gauge_hover = inside && !self.pass_through;
        if inside || self.pass_through || !self.hover_mode {
            self.apply();
        } else {
            self.wake();
        }
    }

    /// Whether the pointer on the pet or the gauge turns them solid (`claude_pet_hover`)
    pub fn set_hover_mode(&mut self, on: bool) {
        if on != self.hover_mode {
            self.hover_mode = on;
            if !on {
                // Switched off: at rest at once, wherever the pointer is, so the change shows
                self.awake_until = 0.0;
                self.hovering = false;
                self.gauge_hover = false;
            }
            self.apply();
        }
    }

    /// Bring the pet and gauge panels to `passes_through` for now. While they pass clicks
    /// through (they go to what is behind; the tray keeps its clicks) the pointer neither holds
    /// the corner solid nor wakes it. When that ends, where the pointer is now counts again.
    fn update_pass_through(&mut self) {
        let pass = passes_through(self.hover_mode, self.needs_answer, self.hovering || self.gauge_hover, self.now_s(), self.awake_until);
        if pass == self.pass_through {
            return;
        }
        self.pass_through = pass;
        self.pet_panel.setIgnoresMouseEvents(pass);
        self.gauge_panel.setIgnoresMouseEvents(pass);
        if pass {
            self.hovering = false;
            self.gauge_hover = false;
        } else {
            // A panel that ignored the mouse heard nothing of the pointer: ask where it is
            let m = NSEvent::mouseLocation();
            let on = |shown: bool, f: NSRect| shown && point_in((m.x, m.y), (f.origin.x, f.origin.y, f.size.width, f.size.height));
            self.hovering = on(self.pet_shown(), self.pet_panel.frame());
            self.gauge_hover = on(self.gauge_wanted(), self.gauge_panel.frame());
        }
    }

    /// Whether a session waits for the user's answer (a Permission or Question row exists): the
    /// corner stays solid until it is given, then lingers like after a hover
    pub fn set_needs_answer(&mut self, on: bool) {
        if on == self.needs_answer {
            return;
        }
        self.needs_answer = on;
        if on {
            self.apply();
        } else {
            self.wake();
        }
    }

    /// Something happened that the user may want to see, or they touched the corner: solid now,
    /// and for `AWAKE_FOR` from now
    pub fn wake(&mut self) {
        self.awake_until = self.now_s() + AWAKE_FOR;
        self.apply();
    }

    /// Something holds the corner solid: the pointer on the pet or the gauge, or a waiting answer
    fn held(&self) -> bool {
        self.hovering || self.gauge_hover || self.needs_answer
    }

    /// Bring the pet, gauge and card panels to `target_alpha` for now. Nothing happens unless the
    /// target changed. They fade (quickly to solid, slowly to rest) unless Reduce Motion is on or
    /// the panel is not up.
    fn update_alpha(&mut self) {
        let target = target_alpha(self.held(), self.now_s(), self.awake_until);
        if target == self.alpha {
            return;
        }
        self.alpha = target;
        let secs = if target > REST_ALPHA { WAKE_FADE } else { REST_FADE };
        let animate = !self.reduce_motion && !self.offscreen;
        let mut panels = vec![&self.pet_panel, &self.gauge_panel];
        // A card that is fading out keeps going
        if self.limits_shown {
            panels.push(&self.limits_panel);
        }
        for p in panels {
            if animate && p.isVisible() {
                let w = p.clone();
                fade_over(secs, move || w.animator().setAlphaValue(target), None);
            } else {
                p.setAlphaValue(target);
            }
        }
    }

    /// Screens changed
    pub fn reposition(&mut self) {
        if self.pet_shown() {
            self.place_pet();
        }
        self.relayout();
    }

    /// Global x of the pet's centre; None with no pet
    pub fn pet_x(&self) -> Option<f64> {
        self.pet_shown().then(|| self.pet_panel.frame().origin.x + self.pet_cx())
    }

    /// The top edge (global y) the tray sits on: the top of the pet panel, or with no pet the
    /// bottom of the visible frame. The right edge comes from the visible frame (`tray_place`).
    pub fn tray_anchor(&self) -> f64 {
        let Some(screen) = main_screen(self.mtm) else { return 0.0 };
        if self.pet_shown() {
            let p = self.pet_panel.frame();
            p.origin.y + p.size.height
        } else {
            screen.visibleFrame().origin.y
        }
    }

    /// The pet's centre, in panel points from the panel's left
    fn pet_cx(&self) -> f64 {
        let Some(a) = &self.art else { return 0.0 };
        let b = bbox_rect(a.bbox, self.cell_pt);
        b.x + b.w / 2.0 - self.content.x
    }

    /// A rectangle in cell points as a frame in the pet view's layer (y up)
    fn to_layer(&self, r: Rect) -> CGRect {
        let c = self.content;
        CGRect::new(CGPoint::new(r.x - c.x, c.h - (r.y - c.y) - r.h), CGSize::new(r.w, r.h))
    }

    /// One art pixel in points (the cap's pixel: 3 pt at a 96 pt cell)
    fn art_px(&self) -> f64 {
        winter_festive::art::PIX * self.cell_pt / 96.0
    }

    /// The badge's rect in cell points for a badge `w_px` art pixels wide
    fn badge_at(&self, w_px: usize) -> Option<Rect> {
        let a = self.art.as_ref()?;
        let (fx, fy) = self.rest_corner?;
        let corner = (fx * self.cell_pt, fy * cell_h(self.cell_pt));
        let hat = self.hat;
        let cap = a.head.first().and_then(|r| r.first()).copied().flatten().zip(hat).map(|(h, hat)| cap_rect(h, self.cell_pt, hat));
        Some(badge_rect(corner, cap, self.art_px(), w_px))
    }

    /// The awake mark's rect in cell points
    fn awake_at(&self) -> Option<Rect> {
        let a = self.art.as_ref()?;
        let (fx, fy) = self.rest_corner_left?;
        let corner = (fx * self.cell_pt, fy * cell_h(self.cell_pt));
        let cap = a.head.first().and_then(|r| r.first()).copied().flatten().zip(self.hat).map(|(h, hat)| cap_rect(h, self.cell_pt, hat));
        Some(awake_rect(corner, cap, self.art_px()))
    }

    /// The pet panel's content rect for the art and size held, with room for the widest badge
    fn compute_content(&self) -> Rect {
        let Some(a) = &self.art else { return self.content };
        let widest = badge_pixels(10).0;
        content_rect(a.bbox, &a.head, self.cell_pt, self.hat, self.badge_at(widest), self.awake_at())
    }

    fn layout_pet_layers(&self) {
        if self.art.is_none() {
            return;
        }
        let c = self.content;
        let size = NSSize::new(c.w, c.h);
        self.pet_panel.setContentSize(size);
        self.pet_view.setFrame(ns_rect(0.0, 0.0, c.w, c.h));
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        self.root.setFrame(CGRect::new(CGPoint::new(0.0, 0.0), size));
        self.sprite.setFrame(self.to_layer(Rect { x: 0.0, y: 0.0, w: self.cell_pt, h: cell_h(self.cell_pt) }));
        if let Some(r) = self.badge_at(self.badge_w_px) {
            self.badge.setFrame(self.to_layer(r));
        }
        if self.awake_on {
            // The art may have changed the scale, so the bitmap is redrawn too
            self.draw_awake();
        }
        CATransaction::commit();
    }

    fn place_pet(&self) {
        let Some(screen) = main_screen(self.mtm) else { return };
        let f = screen.frame();
        let feet = feet_y(self.ground, f.origin.y, screen.visibleFrame().origin.y);
        let (x, y) = pet_origin(self.content, self.pet_cx(), f.origin.x + f.size.width, feet);
        self.pet_panel.setFrame_display(ns_rect(x, y, self.content.w, self.content.h), true);
        self.place_gauge();
        if self.limits_panel.isVisible() {
            self.place_limits();
        }
    }

    /// Show or hide the pet panel after a change of art or visibility, and move the tray with it
    fn update_pet(&mut self) {
        if self.pet_shown() {
            self.place_pet();
            if !self.offscreen {
                self.pet_panel.orderFrontRegardless();
            }
            // It shows solid, then goes to rest
            self.wake();
        } else {
            self.cancel_timer();
            self.hovering = false;
            self.pet_panel.orderOut(None);
        }
        self.update_gauge();
        self.relayout();
    }

    fn effective(&self) -> Anim {
        if self.hovering {
            Anim::Hover
        } else if self.greet_until.is_some() {
            Anim::Greeting
        } else {
            self.base
        }
    }

    /// Pick the animation for now and show its frame
    fn apply(&mut self) {
        let now = self.now_ms();
        if self.greet_until.is_some_and(|g| now >= g) {
            self.greet_until = None;
        }
        self.update_pass_through();
        self.player.set(self.effective(), now);
        self.update_alpha();
        self.show_at(now);
    }

    fn cancel_timer(&mut self) {
        if let Some(t) = self.timer.take() {
            t.invalidate();
        }
    }

    /// Show the player's frame at `now_ms` and schedule the timer for the next change, if any
    fn show_at(&mut self, now_ms: u64) {
        self.cancel_timer();
        if !self.pet_shown() {
            return;
        }
        let Some(art) = &self.art else { return };
        let f = self.player.frame(now_ms);
        let (r, c) = (f.row as usize, f.col as usize);
        let picked = art.image(r, c).map(|img| (img, art.head.get(r).and_then(|h| h.get(c)).copied().flatten()));
        // A row without frames should never be asked for; show the first idle frame, capless
        let picked = picked.or_else(|| art.image(0, 0).map(|img| (img, None)));
        let Some((img, head)) = picked else { return };
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        unsafe { self.sprite.setContents(Some(image_obj(&img))) };
        match head.zip(self.hat) {
            Some((h, hat)) => {
                let r = cap_rect(h, self.cell_pt, hat);
                let r = Rect { x: r.x.round(), y: r.y.round(), ..r };
                self.cap.setFrame(self.to_layer(r));
                self.cap.setHidden(false);
            }
            None => self.cap.setHidden(true),
        }
        CATransaction::commit();

        let mut wake = f.wake_ms;
        if let Some(g) = self.greet_until {
            wake = Some(wake.map_or(g, |w| w.min(g)));
        }
        // The moment the corner goes back to rest, when only the timeout keeps it solid
        let rest = (self.awake_until * 1000.0).ceil() as u64;
        if !self.held() && rest > now_ms {
            wake = Some(wake.map_or(rest, |w| w.min(rest)));
        }
        if let Some(w) = wake.filter(|_| !self.suspended) {
            let secs = (w.saturating_sub(now_ms)).max(1) as f64 / 1000.0;
            let target: &AnyObject = &self.pet_view;
            let t = unsafe { NSTimer::timerWithTimeInterval_target_selector_userInfo_repeats(secs, target, sel!(cornerTick:), None, false) };
            unsafe { NSRunLoop::mainRunLoop().addTimer_forMode(&t, NSRunLoopCommonModes) };
            self.timer = Some(t);
        }
    }

    // MARK: Limits gauge and numbers card

    /// What the gauge shows: one bar per limit that is running, top to bottom. Redrawn only when
    /// a bar's lit cells or colour change; laid out and placed again when the number of bars does.
    pub fn set_gauge(&mut self, bars: &[GaugeBar]) {
        let key = gauge_key(bars);
        if key == self.gauge_key {
            return;
        }
        let resized = key.len() != self.gauge_key.len();
        self.gauge_key = key;
        if resized && self.art.is_some() {
            self.layout_gauge();
            self.place_gauge();
            if self.limits_shown {
                self.place_limits();
            }
        } else {
            self.draw_gauge();
        }
    }

    /// Open or close the numbers card (a click on the gauge, kept in the settings)
    pub fn set_limits_open(&mut self, on: bool) {
        if on != self.limits_open {
            self.limits_open = on;
            self.update_limits();
        }
    }

    /// What the numbers card shows. Its content is rebuilt only when `v` differs from the last one.
    pub fn set_limits(&mut self, v: &limits::View) {
        if self.limits_last.as_ref() == Some(v) {
            return;
        }
        let view = rowlook::limits_view(v, self.mtm);
        self.limits_panel.setContentSize(view.frame().size);
        self.limits_panel.setContentView(Some(&view));
        self.limits_panel.invalidateShadow();
        self.limits_last = Some(v.clone());
        // Its height may have changed, and the first content can arrive with the card already open
        self.update_limits();
    }

    /// Draw the gauge's bitmap for `gauge_key` at the art pixel size held
    fn draw_gauge(&self) {
        let (w, h, art) = gauge_rgba(&self.gauge_key);
        // Image pixels per art pixel as for the badge
        let block = (self.art_px() * 4.0).ceil() as usize;
        if let Some(img) = art_image(w, h, &art, block) {
            CATransaction::begin();
            CATransaction::setDisableActions(true);
            unsafe { self.gauge.setContents(Some(image_obj(&img))) };
            CATransaction::commit();
        }
    }

    /// Size the gauge panel and its layers for the cell size held: every art pixel the size of the
    /// badge's and the cap's, in a panel of whole points
    fn layout_gauge(&self) {
        let px = self.art_px();
        let (w, h) = (GAUGE_W as f64 * px, gauge_h(self.gauge_key.len()) as f64 * px);
        let size = NSSize::new(w.ceil(), h.ceil());
        self.gauge_panel.setContentSize(size);
        self.gauge_view.setFrame(ns_rect(0.0, 0.0, size.width, size.height));
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        self.gauge_root.setFrame(CGRect::new(CGPoint::new(0.0, 0.0), size));
        self.gauge.setFrame(CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(w, h)));
        CATransaction::commit();
        self.draw_gauge();
    }

    /// The resting body's box in cell points (the box over all frames when the resting frame
    /// could not be read)
    fn rest_rect(&self) -> Option<Rect> {
        let a = self.art.as_ref()?;
        Some(match self.rest_body {
            Some((x0, y0, x1, y1)) => {
                let (cw, ch) = (self.cell_pt, cell_h(self.cell_pt));
                Rect { x: x0 * cw, y: y0 * ch, w: (x1 - x0) * cw, h: (y1 - y0) * ch }
            }
            None => bbox_rect(a.bbox, self.cell_pt),
        })
    }

    /// Move the gauge beside the resting body, for where the pet panel is now. It stays there
    /// while the sprite animates.
    fn place_gauge(&self) {
        let (Some(screen), Some(body)) = (main_screen(self.mtm), self.rest_rect()) else { return };
        let (p, c, g, v) = (self.pet_panel.frame(), self.content, self.gauge_panel.frame().size, screen.visibleFrame());
        // The body's box in global points, y up
        let body = (p.origin.x + body.x - c.x, p.origin.y + c.h - (body.y - c.y) - body.h, body.w, body.h);
        let gap = GAUGE_GAP_PX * self.art_px();
        let (x, y) = gauge_place(body, (g.width, g.height), gap, (v.origin.x, v.origin.y, v.size.width, v.size.height));
        self.gauge_panel.setFrameOrigin(NSPoint::new(x, y));
    }

    /// Whether the gauge belongs on screen: with the pet, while the display is awake. Never in a
    /// snapshot.
    fn gauge_wanted(&self) -> bool {
        self.pet_shown() && !self.suspended && !self.offscreen
    }

    /// Show or hide the gauge with the pet, and the numbers card with the gauge
    fn update_gauge(&mut self) {
        if self.gauge_wanted() {
            self.place_gauge();
            // In front of the pet panel, whose box can reach under the gauge: a click on the
            // gauge is the gauge's
            self.gauge_panel.orderFrontRegardless();
        } else {
            self.gauge_panel.orderOut(None);
            // No exit is reported for a panel that goes away under the pointer
            self.gauge_hover = false;
        }
        self.update_limits();
    }

    /// Whether the numbers card belongs on screen: open, beside a gauge that shows, with
    /// something to show
    fn limits_wanted(&self) -> bool {
        self.limits_open && self.gauge_wanted() && self.limits_last.is_some()
    }

    /// Move the numbers card beside the gauge where that is now
    fn place_limits(&self) {
        let Some(screen) = main_screen(self.mtm) else { return };
        let (g, b, v) = (self.gauge_panel.frame(), self.limits_panel.frame().size, screen.visibleFrame());
        let (x, y) = limits_place(
            (g.origin.x, g.origin.y, g.size.width, g.size.height),
            (b.width, b.height),
            (v.origin.x, v.origin.y, v.size.width, v.size.height),
        );
        self.limits_panel.setFrameOrigin(NSPoint::new(x, y));
    }

    /// Show or hide the numbers card to match `limits_wanted`. It fades in to the corner's shared
    /// alpha, and fades out when it is closed; it goes at once when the gauge goes, and under
    /// Reduce Motion. While it is up, `update_alpha` owns its alpha.
    fn update_limits(&mut self) {
        let panel = &self.limits_panel;
        if self.limits_wanted() {
            self.place_limits();
            if self.limits_shown {
                return;
            }
            self.limits_shown = true;
            self.limits_gen.set(self.limits_gen.get() + 1);
            let (fades, target) = (!self.reduce_motion, self.alpha);
            if !panel.isVisible() {
                panel.setAlphaValue(if fades { 0.0 } else { target });
                panel.orderFrontRegardless();
            }
            if fades {
                let w = panel.clone();
                fade(move || w.animator().setAlphaValue(target), None);
            } else {
                panel.setAlphaValue(target);
            }
        } else if self.limits_shown {
            self.limits_shown = false;
            let gen = self.limits_gen.get() + 1;
            self.limits_gen.set(gen);
            if !self.reduce_motion && self.gauge_wanted() {
                let (w, p, g) = (panel.clone(), panel.clone(), self.limits_gen.clone());
                fade(
                    move || w.animator().setAlphaValue(0.0),
                    Some(Box::new(move || {
                        if g.get() == gen {
                            p.orderOut(None);
                        }
                    })),
                );
            } else {
                panel.orderOut(None);
            }
        }
    }

    // MARK: Tray

    /// Rebuild the tray. `rows` come with their row number and state, most urgent first.
    pub fn set_rows(&mut self, rows: &[(Row, u64, RowState, &'static str)]) {
        let mtm = self.mtm;
        let fades = !self.reduce_motion && !self.offscreen && self.tray_panel.isVisible();
        let (plans, gone) = {
            let old: Vec<_> = self.last.iter().map(|(r, n, st, ph)| (*n, row_key(r, st, ph))).collect();
            let new: Vec<_> = rows.iter().map(|(r, n, st, ph)| (*n, row_key(r, st, ph))).collect();
            plan_rows(&old, &new)
        };
        let first_changed = self.last.first().map(|r| r.1) != rows.first().map(|r| r.1);
        let old_h = self.tray_box.frame().size.height;
        let mut old_views: Vec<Option<Retained<NSView>>> = self.rows.drain(..).map(|(_, v)| Some(v)).collect();
        let old_nos: Vec<u64> = self.last.iter().map(|r| r.1).collect();

        // The row whose reply field has the keyboard in the key tray panel, if any (read before
        // anything is rebuilt: removing the field takes the keyboard away). Only a reply field
        // counts: the selectable detail box can be first responder too.
        let was_key = self.tray_panel.isKeyWindow();
        let focused = self.tray_panel.firstResponder().and_then(|fr| fr.downcast::<NSView>().ok()).filter(|_| was_key).and_then(|fv| {
            old_views
                .iter()
                .zip(&old_nos)
                .find(|(v, n)| v.as_ref().and_then(|v| find_reply_field(v, **n)).is_some_and(|f| fv.isDescendantOf(&f)))
                .map(|(_, n)| *n)
        });
        // The caret and selection in that field, to put back if the row is rebuilt
        let saved_sel = focused.and_then(|_| self.tray_panel.firstResponder()).and_then(|fr| fr.downcast::<NSText>().ok()).map(|t| {
            let r = t.selectedRange();
            (r.location, r.length)
        });
        // Permission rows that are new or rebuilt in this call (only those may pull the tray up)
        let kinds: Vec<RowKind> = rows.iter().map(|r| r.0.kind).collect();
        let fresh = fresh_permission(&kinds, &plans);

        // Rows that leave fade out where they were, over the new layout
        let mut leaving = Vec::new();
        for i in gone {
            let Some(v) = old_views[i].take() else { continue };
            if fades {
                let r = v.convertRect_toView(v.bounds(), Some(&self.tray_box));
                let from_top = old_h - (r.origin.y + r.size.height);
                if from_top < old_h && r.origin.y + r.size.height > 0.0 {
                    leaving.push((v.clone(), from_top, r));
                }
            }
            v.removeFromSuperview();
        }

        self.heights = rows.iter().map(|(row, _, st, _)| rowlook::row_height(row, st)).collect();
        let tops = row_tops(&self.heights);
        self.stack.setFrameSize(NSSize::new(TRAY_W, stack_height(&self.heights)));
        let mut refocus = None;
        for (((row, n, st, placeholder), top), plan) in rows.iter().zip(tops).zip(plans) {
            let v = match plan {
                Plan::Keep(i) => old_views[i].take(),
                Plan::Build(_) => None,
            };
            let v = match v {
                Some(v) => v,
                None => {
                    let prev = match plan {
                        Plan::Build(Some(i)) => old_views[i].take(),
                        _ => None,
                    };
                    // A row in reply mode that is rebuilt keeps what was typed (in the stash while
                    // its new view has no reply field), and the keyboard if the tray had it (never
                    // taken from another app)
                    let typed = prev.as_ref().and_then(|ov| rowlook::reply_text(ov, *n));
                    if let Some(ov) = &prev {
                        ov.removeFromSuperview();
                    }
                    let v = rowlook::row_view(row, *n, st, placeholder, &self.delegate, mtm);
                    v.setFrameOrigin(NSPoint::new(0.0, top));
                    let has_field = rowlook::reply_text(&v, *n).is_some();
                    if let Some(t) = self.stash.rebuilt(*n, st.replying, typed, has_field) {
                        rowlook::set_reply_text(&v, *n, &t);
                    }
                    if should_refocus(prev.is_some(), st.replying, focused == Some(*n), has_field) {
                        refocus = Some(*n);
                    }
                    if fades && !old_nos.contains(n) {
                        v.setAlphaValue(0.0);
                        let w = v.clone();
                        fade(move || w.animator().setAlphaValue(1.0), None);
                    }
                    self.stack.addSubview(&v);
                    v
                }
            };
            if v.frame().origin.y != top {
                v.setFrameOrigin(NSPoint::new(0.0, top));
            }
            self.rows.push((*n, v));
        }
        for v in old_views.into_iter().flatten() {
            v.removeFromSuperview();
        }
        self.last = rows.to_vec();
        let replying: Vec<u64> = rows.iter().filter(|r| r.2.replying).map(|r| r.1).collect();
        self.stash.keep(&replying);
        // Still typing after the rebuild: a kept field still has the keyboard, or a rebuilt one gets
        // it back below
        let typing = refocus.is_some() || self.typing();
        // The scroll position stays, unless the first row changed or a new Permission row would be
        // out of sight: then the top shows. Never while the user is typing in the tray.
        let jumped = self.layout_tray(first_changed, &fresh, typing);
        if let Some(n) = refocus {
            self.focus_field(n, !jumped, saved_sel);
        }
        self.enforce_key();

        let new_h = self.tray_box.frame().size.height;
        if self.tray_panel.isVisible() {
            for (v, from_top, r) in leaving {
                v.setFrameOrigin(NSPoint::new(r.origin.x, new_h - from_top - r.size.height));
                self.tray_box.addSubview(&v);
                let (w, gone, panel) = (v.clone(), v.clone(), self.tray_panel.clone());
                fade(
                    move || w.animator().setAlphaValue(0.0),
                    Some(Box::new(move || {
                        gone.removeFromSuperview();
                        panel.invalidateShadow();
                    })),
                );
            }
        }
    }

    pub fn set_tray_visible(&mut self, on: bool) {
        if on != self.tray_on {
            self.tray_on = on;
            self.relayout();
        }
    }

    /// Put the keyboard in row `row_no`'s reply box
    pub fn focus_reply(&mut self, row_no: u64) {
        self.focus_field(row_no, true, None);
    }

    /// Give row `row_no`'s reply field the keyboard; `scroll` brings it into view first. The caret
    /// goes to `sel` (location, length), or to the end of the text: `makeFirstResponder` selects
    /// all, and the next key would replace what was typed.
    fn focus_field(&mut self, row_no: u64, scroll: bool, sel: Option<(usize, usize)>) {
        let Some(field) = find_reply_field(&self.stack, row_no) else { return };
        if scroll {
            field.scrollRectToVisible(field.bounds());
        }
        if self.offscreen {
            return;
        }
        self.tray_panel.makeKeyAndOrderFront(None);
        let r: &NSResponder = &field;
        self.tray_panel.makeFirstResponder(Some(r));
        if let Some(editor) = field.currentEditor() {
            let (loc, len) = caret(sel, field.stringValue().length());
            editor.setSelectedRange(NSRange::new(loc, len));
        }
    }

    /// Give the keyboard back to the window that had it (`enforce_key` decides when). A
    /// non-activating panel does not hand key back by itself; ordering it out does, and it comes
    /// straight back.
    fn release_key(&self) {
        let shown = self.tray_panel.isVisible();
        self.tray_panel.orderOut(None);
        if shown {
            self.tray_panel.orderFrontRegardless();
        }
    }

    /// Whether the panel's first responder is a text view or field inside a row view that is
    /// still in the tray (a reply field's editor sits inside its field; a detail box is a text view)
    fn responder_in_live_row(&self) -> bool {
        let Some(fr) = self.tray_panel.firstResponder() else { return false };
        let Ok(view) = fr.downcast::<NSView>() else { return false };
        let text = view.downcast_ref::<NSText>().is_some() || view.downcast_ref::<NSTextField>().is_some();
        text && self.rows.iter().any(|(_, row)| view.isDescendantOf(row))
    }

    /// Apply the keyboard invariant (`must_release`) now
    fn enforce_key(&self) {
        if self.offscreen {
            return;
        }
        let hiding = self.heights.is_empty() || !self.tray_on;
        if must_release(self.tray_panel.isKeyWindow(), self.responder_in_live_row(), !self.heights.is_empty(), hiding) {
            self.release_key();
        }
    }

    /// Whether the user is typing in a reply field of the tray right now: the panel is key and a
    /// reply field (or its field editor, which sits inside it while editing) is first responder
    fn typing(&self) -> bool {
        if !self.tray_panel.isKeyWindow() {
            return false;
        }
        let Some(fr) = self.tray_panel.firstResponder().and_then(|fr| fr.downcast::<NSView>().ok()) else { return false };
        self.rows.iter().any(|(n, v)| find_reply_field(v, *n).is_some_and(|f| fr.isDescendantOf(&f)))
    }

    /// Lay the tray out again where it is, keeping its scroll position
    fn relayout(&mut self) {
        let typing = self.typing();
        self.layout_tray(false, &[], typing);
        self.enforce_key();
    }

    /// Move the tray panel to where it belongs now (the pet moved). Only the origin moves, unless
    /// the tray is now taller than the room above the pet: then it is laid out again.
    fn place_tray(&mut self) {
        if self.heights.is_empty() || !self.tray_on {
            return;
        }
        let Some(screen) = main_screen(self.mtm) else { return };
        let v = screen.visibleFrame();
        let (x, bottom, max_h) = tray_place(self.tray_anchor(), (v.origin.x, v.origin.y, v.size.width, v.size.height));
        if needs_full_layout(self.tray_panel.frame().size.height, max_h) {
            self.relayout();
        } else {
            self.tray_panel.setFrameOrigin(NSPoint::new(x, bottom));
        }
    }

    /// Size and place the tray panel for the rows it holds, and show or hide it. The scroll
    /// position is kept unless `jump_to_top` says otherwise (`first_changed`, a Permission row in
    /// `fresh` out of sight, and `typing`). Returns whether it scrolled to the top.
    fn layout_tray(&mut self, first_changed: bool, fresh: &[bool], typing: bool) -> bool {
        let fades = !self.reduce_motion && !self.offscreen;
        if self.heights.is_empty() || !self.tray_on {
            if self.tray_panel.isVisible() {
                let gen = self.tray_gen.get() + 1;
                self.tray_gen.set(gen);
                if fades {
                    let (w, p, g) = (self.tray_panel.clone(), self.tray_panel.clone(), self.tray_gen.clone());
                    fade(
                        move || w.animator().setAlphaValue(0.0),
                        Some(Box::new(move || {
                            if g.get() == gen {
                                p.orderOut(None);
                                p.setAlphaValue(1.0);
                            }
                        })),
                    );
                } else {
                    self.tray_panel.orderOut(None);
                }
            }
            return false;
        }
        let Some(screen) = main_screen(self.mtm) else { return false };
        let v = screen.visibleFrame();
        let (x, bottom, max_h) = tray_place(self.tray_anchor(), (v.origin.x, v.origin.y, v.size.width, v.size.height));
        let (view_h, strip) = tray_view(&self.heights, max_h);
        let view_h = view_h.max(1.0);
        let doc_h = stack_height(&self.heights);
        self.tray_panel.setFrame_display(ns_rect(x, bottom, TRAY_W, view_h + strip), true);
        self.tray_box.setFrame(ns_rect(0.0, 0.0, TRAY_W, view_h + strip));
        self.scroll.setFrame(ns_rect(0.0, strip, TRAY_W, view_h));
        self.scroll.setVerticalScrollElasticity(if doc_h > view_h { NSScrollElasticity::Automatic } else { NSScrollElasticity::None });
        let clip = self.scroll.contentView();
        let end = (doc_h - view_h).max(0.0);
        let kept = clip.bounds().origin.y.clamp(0.0, end);
        let (jump, owed) = decide_jump(first_changed, permission_lost(&self.heights, fresh, kept, view_h), typing, self.jump_owed);
        self.jump_owed = owed;
        let y = if jump { 0.0 } else { kept };
        clip.scrollToPoint(NSPoint::new(0.0, y));
        self.scroll.reflectScrolledClipView(&clip);
        self.more.setFrameOrigin(NSPoint::new(((TRAY_W - PILL_W) / 2.0).round(), 0.0));
        let permission: Vec<bool> = self.last.iter().map(|r| r.0.kind == RowKind::Permission).collect();
        self.more.set_rows(&self.heights, &permission);

        if self.offscreen {
            return jump;
        }
        let gen = self.tray_gen.get() + 1;
        self.tray_gen.set(gen);
        if !self.tray_panel.isVisible() {
            self.tray_panel.setAlphaValue(if fades { 0.0 } else { 1.0 });
            self.tray_panel.orderFrontRegardless();
        }
        if fades && self.tray_panel.alphaValue() < 1.0 {
            let w = self.tray_panel.clone();
            fade(move || w.animator().setAlphaValue(1.0), None);
        } else {
            self.tray_panel.setAlphaValue(1.0);
        }
        self.tray_panel.invalidateShadow();
        jump
    }
}

impl Corner {
    /// Back onto every desktop, should a shown panel have dropped to one
    pub fn rejoin_spaces(&self) {
        for p in [&self.pet_panel, &self.tray_panel, &self.gauge_panel, &self.limits_panel] {
            super::overlay::rejoin_spaces(p);
        }
    }
}

impl Drop for Corner {
    fn drop(&mut self) {
        self.cancel_timer();
        self.pet_panel.orderOut(None);
        self.tray_panel.orderOut(None);
        self.gauge_panel.orderOut(None);
        self.limits_panel.orderOut(None);
    }
}

// MARK: Snapshot

// kCGImageAlphaPremultipliedLast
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
    ) -> Option<NonNull<CGContext>>;
}

fn write_png(rep: &NSBitmapImageRep, path: &str) -> bool {
    let props = NSDictionary::new();
    let Some(data) = (unsafe { rep.representationUsingType_properties(NSBitmapImageFileType::PNG, &props) }) else { return false };
    let ok = std::fs::write(path, data.to_vec()).is_ok();
    if ok {
        println!("wrote {path}");
    }
    ok
}

/// Render a layer tree (`w` x `h` points, at `scale`x) on a mid-grey backdrop the size of the
/// panel, so anything cut at the panel's edge shows
fn layer_png(layer: &CALayer, w: f64, h: f64, scale: f64, path: &str) -> bool {
    let (pw, ph) = ((w * scale) as usize, (h * scale) as usize);
    let Some(space) = CGColorSpace::new_device_rgb() else { return false };
    let Some(raw) = (unsafe { CGBitmapContextCreate(std::ptr::null_mut(), pw, ph, 8, pw * 4, Some(&space), PREMULTIPLIED_LAST) })
    else {
        return false;
    };
    let ctx: CFRetained<CGContext> = unsafe { CFRetained::from_raw(raw) };
    CGContext::set_rgb_fill_color(Some(&ctx), BACKDROP[0], BACKDROP[1], BACKDROP[2], 1.0);
    CGContext::fill_rect(Some(&ctx), CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(pw as f64, ph as f64)));
    CGContext::scale_ctm(Some(&ctx), scale, scale);
    layer.renderInContext(&ctx);
    let Some(img) = CGBitmapContextCreateImage(Some(&ctx)) else { return false };
    let rep = NSBitmapImageRep::initWithCGImage(NSBitmapImageRep::alloc(), &img);
    write_png(&rep, path)
}

/// The mid-grey behind the layer pictures
const BACKDROP: [f64; 3] = [0.32, 0.36, 0.42];

/// A view drawn on `backdrop` (`pad` points around it), as it looks on a dark desktop. The view
/// is left without a superview.
fn view_bitmap(view: &NSView, pad: f64, backdrop: [f64; 3], mtm: MainThreadMarker) -> Option<Retained<NSBitmapImageRep>> {
    use objc2_app_kit::{NSAppearance, NSAppearanceCustomization, NSAppearanceNameDarkAqua};
    let s = view.frame().size;
    let root = NSView::initWithFrame(NSView::alloc(mtm), ns_rect(0.0, 0.0, s.width + 2.0 * pad, s.height + 2.0 * pad));
    root.setWantsLayer(true);
    if let Some(l) = root.layer() {
        l.setBackgroundColor(Some(&NSColor::colorWithSRGBRed_green_blue_alpha(backdrop[0], backdrop[1], backdrop[2], 1.0).CGColor()));
    }
    unsafe { root.setAppearance(NSAppearance::appearanceNamed(NSAppearanceNameDarkAqua).as_deref()) };
    view.setFrameOrigin(NSPoint::new(pad, pad));
    root.addSubview(view);
    root.layoutSubtreeIfNeeded();
    let rep = root.bitmapImageRepForCachingDisplayInRect(root.bounds());
    if let Some(rep) = &rep {
        root.cacheDisplayInRect_toBitmapImageRep(root.bounds(), rep);
    }
    view.removeFromSuperview();
    rep
}

/// A view on a dark backdrop (16 pt around it), as it looks on a dark desktop
fn view_png(view: &NSView, path: &str, mtm: MainThreadMarker) -> bool {
    view_bitmap(view, 16.0, [0.1, 0.12, 0.17], mtm).is_some_and(|rep| write_png(&rep, path))
}

/// The corner as it is placed, in one picture at `scale`x on the mid-grey backdrop: the pet, the
/// gauge beside it and, with `card`, the numbers card where it goes when open
fn scene_png(c: &Corner, card: bool, alpha: f64, scale: f64, path: &str, mtm: MainThreadMarker) -> bool {
    let (p, g, l) = (c.pet_panel.frame(), c.gauge_panel.frame(), c.limits_panel.frame());
    let frames: &[NSRect] = if card { &[p, g, l] } else { &[p, g] };
    let margin = 6.0;
    let x0 = frames.iter().map(|f| f.origin.x).fold(f64::MAX, f64::min) - margin;
    let y0 = frames.iter().map(|f| f.origin.y).fold(f64::MAX, f64::min) - margin;
    let x1 = frames.iter().map(|f| f.origin.x + f.size.width).fold(f64::MIN, f64::max) + margin;
    let y1 = frames.iter().map(|f| f.origin.y + f.size.height).fold(f64::MIN, f64::max) + margin;
    let (pw, ph) = (((x1 - x0) * scale) as usize, ((y1 - y0) * scale) as usize);
    let Some(space) = CGColorSpace::new_device_rgb() else { return false };
    let Some(raw) = (unsafe { CGBitmapContextCreate(std::ptr::null_mut(), pw, ph, 8, pw * 4, Some(&space), PREMULTIPLIED_LAST) })
    else {
        return false;
    };
    let ctx: CFRetained<CGContext> = unsafe { CFRetained::from_raw(raw) };
    CGContext::set_rgb_fill_color(Some(&ctx), BACKDROP[0], BACKDROP[1], BACKDROP[2], 1.0);
    CGContext::fill_rect(Some(&ctx), CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(pw as f64, ph as f64)));
    CGContext::scale_ctm(Some(&ctx), scale, scale);
    // As solid as `alpha`, like the panels on screen
    CGContext::set_alpha(Some(&ctx), alpha);
    unsafe { CGContext::begin_transparency_layer(Some(&ctx), None) };
    if card {
        let Some(view) = c.limits_panel.contentView() else { return false };
        let rep = view_bitmap(&view, 0.0, BACKDROP, mtm);
        c.limits_panel.setContentView(Some(&view));
        let Some(img) = rep.and_then(|r| r.CGImage()) else { return false };
        let at = CGRect::new(CGPoint::new(l.origin.x - x0, l.origin.y - y0), CGSize::new(l.size.width, l.size.height));
        CGContext::draw_image(Some(&ctx), at, Some(&img));
    }
    for (layer, f) in [(&c.root, p), (&c.gauge_root, g)] {
        CGContext::save_g_state(Some(&ctx));
        CGContext::translate_ctm(Some(&ctx), f.origin.x - x0, f.origin.y - y0);
        layer.renderInContext(&ctx);
        CGContext::restore_g_state(Some(&ctx));
    }
    CGContext::end_transparency_layer(Some(&ctx));
    let Some(img) = CGBitmapContextCreateImage(Some(&ctx)) else { return false };
    let rep = NSBitmapImageRep::initWithCGImage(NSBitmapImageRep::alloc(), &img);
    write_png(&rep, path)
}

fn sample_row(kind: RowKind, title: &str, body: &str) -> Row {
    let permission = kind == RowKind::Permission;
    Row {
        session: title.to_lowercase(),
        kind,
        title: title.into(),
        body: body.into(),
        detail: String::new(),
        requests: Vec::new(),
        can_reply: !permission,
        can_dismiss: !permission,
        updated: 0.0,
    }
}

/// Look check: the pet in each animation, the tray with sample rows, the limits gauge beside the
/// pet and the numbers card, to `<prefix>-pet-<anim>-<n>.png`, `<prefix>-tray.png`,
/// `<prefix>-tray-many.png`, `<prefix>-gauge-*.png` and `<prefix>-limits*.png`. No server, no
/// sessions, no stored settings, no limit files. `hat` picks what the pet wears: None for the
/// Santa cap (as the app starts), `"none"` for no hat, `"tall"` for a made-up test hat of another
/// size and place (see [`test_hat`]), `"swap"` for the Santa cap again after trying the test hat
/// and no hat on the pet while it shows (its pictures must match the ones with no `hat`), or a
/// season's name as the command line writes it (`"autumn"`, `"new-year"`, ...) for that season's
/// hat, made the way the app makes it (`season_hat`). Each hat is put on while the pet shows, the
/// way the app swaps hats.
pub fn snapshot(mtm: MainThreadMarker, prefix: &str, hat: Option<&str>) -> i32 {
    use winter_claude::tray::RowRequest;
    let hats: Vec<Option<petart::HatImage>> = match hat {
        None => vec![],
        Some("none") => vec![None],
        Some("tall") => vec![Some(test_hat())],
        Some("swap") => vec![Some(test_hat()), None, Some(petart::santa_hat())],
        Some(other) => match super::season_named(other) {
            Some(season) => vec![season_hat(season)],
            None => {
                eprintln!("--hat takes none, tall, swap or a season (winter, autumn, spring, summer, rain, confetti, halloween, valentines, new-year), not {other}");
                return 2;
            }
        },
    };
    let delegate = Delegate::new(mtm, Default::default());
    let mut c = Corner::new(mtm, delegate);
    c.offscreen = true;
    c.reduce_motion = true; // no fades in the pictures; the player keeps its own setting
    let mut ok = 0;
    let mut failed = 0;

    let pets = petart::list();
    let info = pets.iter().find(|p| p.id == "clawd").or_else(|| pets.first());
    match info.and_then(petart::load) {
        Some(art) => {
            c.set_art(Some(art), 96.0);
            c.pet_on = true;
            for hat in hats {
                c.set_hat(hat);
            }
            let anims = [
                ("idle", Anim::Idle),
                ("working", Anim::Working),
                ("waiting", Anim::Waiting),
                ("review", Anim::Review),
                ("failed", Anim::Failed),
                ("greeting", Anim::Greeting),
                ("hover", Anim::Hover),
            ];
            for (name, a) in anims {
                c.player = Player::new(false);
                c.player.set(a, 0);
                // Lap time 0, and the time the third frame starts
                let f0 = c.player.frame(0);
                let f1 = c.player.frame(f0.wake_ms.unwrap_or(0));
                let third = f1.wake_ms.unwrap_or(0);
                for (n, t) in [0, third].into_iter().enumerate() {
                    c.show_at(t);
                    c.cancel_timer();
                    let path = format!("{prefix}-pet-{name}-{n}.png");
                    if layer_png(&c.root, c.content.w, c.content.h, 2.0, &path) {
                        ok += 1;
                    } else {
                        failed += 1;
                    }
                }
            }
            // The badge on the resting frame, at 4x so its pixels can be judged against the cap's
            c.player = Player::new(false);
            c.show_at(0);
            c.cancel_timer();
            let kinds = [
                ("permission", RowKind::Permission, 1),
                ("question", RowKind::Question, 1),
                ("failed", RowKind::Failed, 1),
                ("done", RowKind::Done, 1),
                ("working", RowKind::Working, 1),
                ("many", RowKind::Question, 12),
            ];
            for (name, kind, n) in kinds {
                c.set_badge(n, Some(kind));
                let path = format!("{prefix}-badge-{name}.png");
                if layer_png(&c.root, c.content.w, c.content.h, 4.0, &path) {
                    ok += 1;
                } else {
                    failed += 1;
                }
            }
            c.set_badge(0, None);

            // The awake mark with and without a badge
            c.set_awake(true);
            c.set_badge(1, Some(RowKind::Working));
            if layer_png(&c.root, c.content.w, c.content.h, 4.0, &format!("{prefix}-awake.png")) {
                ok += 1;
            } else {
                failed += 1;
            }
            c.set_badge(0, None);
            if layer_png(&c.root, c.content.w, c.content.h, 4.0, &format!("{prefix}-awake-only.png")) {
                ok += 1;
            } else {
                failed += 1;
            }
            c.set_awake(false);

            // The gauge beside the resting pet, at 4x like the badge: one bar per running limit.
            // Placed by hand: a snapshot orders no panel in.
            c.place_pet();
            let bar = |percent: f64| GaugeBar { percent, level: limits::level(percent) };
            let gauges: [(&str, &[f64]); 4] = [("low", &[35.0]), ("mid", &[36.0, 54.0]), ("hot", &[93.0, 100.0, 78.0]), ("none", &[0.0])];
            let mut count = |done: bool| if done { ok += 1 } else { failed += 1 };
            for (name, percents) in gauges {
                c.set_gauge(&percents.iter().map(|p| bar(*p)).collect::<Vec<_>>());
                // The badge too on one of them, to see the two side by side
                c.set_badge(if name == "hot" { 3 } else { 0 }, Some(RowKind::Permission));
                count(scene_png(&c, false, 1.0, 4.0, &format!("{prefix}-gauge-{name}.png"), mtm));
            }
            c.set_badge(0, None);
            // At rest: see-through
            c.set_gauge(&[bar(36.0), bar(54.0)]);
            count(scene_png(&c, false, REST_ALPHA, 4.0, &format!("{prefix}-gauge-rest.png"), mtm));
            // With the numbers card open, where it goes
            let line = |label: &str, percent: f64, note: &str| limits::Line {
                label: label.into(),
                percent,
                level: limits::level(percent),
                note: note.into(),
            };
            c.set_limits(&limits::View {
                lines: vec![line("Week", 36.0, "resets in 1d 9h"), line("Fable", 54.0, "resets in 1d 9h")],
                footnote: Some("Fable as of 2h ago".into()),
            });
            c.place_limits();
            count(scene_png(&c, true, 1.0, 3.0, &format!("{prefix}-gauge-open.png"), mtm));
        }
        None => {
            eprintln!("no pet art found (run Scripts/bundle.sh); the pet pictures are skipped");
            failed += 1;
        }
    }

    let long_cmd = format!(
        "Claude wants to run:\n{}",
        "cargo test --workspace --release -- --nocapture --test-threads=1 && cargo clippy --all-targets -- -D warnings && \
         RUST_LOG=debug ./target/release/winter-is-coming --corner-snapshot /private/tmp/corner/c && \
         ls -la /private/tmp/corner && open /private/tmp/corner/c-tray.png /private/tmp/corner/c-tray-many.png && \
         echo all pictures written"
    );
    let mut perm = sample_row(RowKind::Permission, "winter-is-coming-rs", "");
    perm.requests = vec![
        RowRequest { id: 7, text: long_cmd.chars().take(321).collect(), always: true, in_terminal: true },
        RowRequest { id: 8, text: "Claude wants to edit:\ncrates/winter-app/src/mac/corner.rs".into(), always: false, in_terminal: true },
    ];
    let question = sample_row(RowKind::Question, "Fix Safari export button", "Want me to also add a test for the Safari path, or leave it for the PR review?");
    let failed_row = sample_row(RowKind::Failed, "BFR OTA past chats", "API Error: overloaded, please try again.");
    let mut done_long = sample_row(RowKind::Done, "Gym routine rebuild plan", "Rebuilt the plan as four days a week, each with a warm-up and three main lifts.");
    done_long.detail = "I rebuilt the plan as four days a week.\n\nWhat changed:\n• Monday and Thursday are upper body, Tuesday and Friday lower body\n• Each day starts with a ten-minute warm-up\n• Three main lifts a day, then two accessories\n\nThe old six-day split is kept in plan-old.md in case you want to go back. Soccer days are left light so your legs recover.\n\nWant me to add the weights from your last block?".into();
    let done_reply = sample_row(RowKind::Done, "Personal website", "Moved the resume link to the header and rebuilt the site.");
    let working = sample_row(RowKind::Working, "winter-is-coming-rs", "Running `cargo test --workspace`");
    let ph = "Reply to Claude…";
    let st = RowState::default();
    let tray_rows = vec![
        (perm.clone(), 101, st, ph),
        (question.clone(), 102, st, ph),
        (failed_row.clone(), 103, st, ph),
        (done_long, 104, RowState { expanded: true, ..st }, ph),
        (done_reply, 105, RowState { replying: true, ..st }, ph),
        (working.clone(), 106, st, ph),
    ];
    let shoot = |c: &mut Corner, rows: &[(Row, u64, RowState, &'static str)], name: &str| -> bool {
        c.set_rows(rows);
        let path = format!("{prefix}-{name}.png");
        let tray_box = c.tray_box.clone();
        let done = view_png(&tray_box, &path, mtm);
        c.tray_panel.setContentView(Some(&tray_box));
        done
    };
    let mut count = |done: bool| if done { ok += 1 } else { failed += 1 };
    count(shoot(&mut c, &tray_rows, "tray"));
    // The same tray scrolled to the end, so the rows below the fold are seen too
    {
        let clip = c.scroll.contentView();
        let end = (stack_height(&c.heights) - clip.bounds().size.height).max(0.0);
        clip.scrollToPoint(NSPoint::new(0.0, end));
        c.scroll.reflectScrolledClipView(&clip);
        c.more.refresh();
        let tray_box = c.tray_box.clone();
        let path = format!("{prefix}-tray-rest.png");
        count(view_png(&tray_box, &path, mtm));
        c.tray_panel.setContentView(Some(&tray_box));
    }

    let mut short_perm = perm.clone();
    short_perm.requests.truncate(1);
    short_perm.requests[0].text = "Claude wants to run:\ncargo test --workspace".into();
    let many: Vec<(Row, u64, RowState, &'static str)> = vec![
        (short_perm, 201, st, ph),
        (question, 202, st, ph),
        (sample_row(RowKind::Question, "Docket", "Should the ledger keep cents as integers?"), 203, st, ph),
        (failed_row, 204, st, ph),
        (sample_row(RowKind::Done, "IDEA Hacks application", "Drafted answers for all five questions."), 205, st, ph),
        (sample_row(RowKind::Done, "Course plan", "Updated the winter quarter with MATH 33A."), 206, st, ph),
        (working, 207, st, ph),
        (sample_row(RowKind::Working, "kb vault", "Reading `now.md`"), 208, st, ph),
    ];
    count(shoot(&mut c, &many, "tray-many"));

    // The numbers card: both windows, near the limits, old numbers, one window, nothing known
    let line = |label: &str, percent: f64, note: &str| limits::Line {
        label: label.into(),
        percent,
        level: limits::level(percent),
        note: note.into(),
    };
    let cards = [
        ("limits", vec![line("5h", 42.0, "resets in 2h 10m"), line("Week", 24.0, "resets in 1d 9h")], None),
        ("limits-hot", vec![line("5h", 93.0, "resets in 48m"), line("Week", 78.0, "resets in 23h 59m")], None),
        ("limits-old", vec![line("5h", 2.0, "resets in 1h 5m"), line("Week", 100.0, "resets in 4d")], Some("as of 3h ago")),
        ("limits-one", vec![line("Week", 35.0, "resets in 1d 0h")], None),
        ("limits-none", vec![], Some(limits::NO_DATA)),
    ];
    for (name, lines, footnote) in cards {
        c.set_limits(&limits::View { lines, footnote: footnote.map(str::to_string) });
        let Some(view) = c.limits_panel.contentView() else {
            count(false);
            continue;
        };
        count(view_png(&view, &format!("{prefix}-{name}.png"), mtm));
        c.limits_panel.setContentView(Some(&view));
    }

    if failed == 0 && ok > 0 {
        0
    } else {
        1
    }
}

/// The hat the pet wears in a season, as a picture with its place on the head; `None` with no
/// season. A hat's `sit` and `dx` are counted in art pixels; the corner takes points.
pub fn season_hat(season: winter_core::Season) -> Option<petart::HatImage> {
    let hat = winter_seasons::hat(season)?;
    let pix = winter_festive::art::PIX;
    Some(petart::hat_image(&hat.canvas(), hat.size_pt(), hat.sit as f64 * pix, hat.dx as f64 * pix))
}

/// A made-up hat for checking the layout with a hat that is not the Santa cap: a tall top hat,
/// 9 x 12 art pixels, plum with a gold band, 2 pixels over the head and moved 1 pixel right
fn test_hat() -> petart::HatImage {
    use winter_festive::raster::{Canvas, RoundRect, Rgba};
    let p = winter_festive::art::PIX;
    let (plum, gold) = (Rgba::rgb(0.42, 0.2, 0.5), Rgba::rgb(0.95, 0.75, 0.2));
    let mut c = Canvas::new(9.0 * p, 12.0 * p, winter_festive::art::SCALE);
    // In pixels, the bottom row is 0: the brim (rows 0 and 1, full width), the crown above it
    // (columns 1 to 7), the band (rows 3 and 4)
    let px = |x: f64, y: f64, w: f64, h: f64| RoundRect { x: x * p, y: y * p, w: w * p, h: h * p, r: 0.0 };
    c.fill(&px(0.0, 0.0, 9.0, 2.0), plum);
    c.fill(&px(1.0, 2.0, 7.0, 10.0), plum);
    c.fill(&px(1.0, 3.0, 7.0, 2.0), gold);
    petart::hat_image(&c, (9.0 * p, 12.0 * p), 2.0 * p, 1.0 * p)
}

#[cfg(test)]
mod tests {
    use super::*;

    const GAP: f64 = 6.0;

    /// The Santa cap's place: 13 x 7 art pixels, its bottom one art pixel below the head top, centred
    const SANTA_FIT: HatFit = HatFit { size: (39.0, 21.0), sit: 3.0, dx: 0.0 };
    /// A made-up hat: 9 x 12 art pixels, 2 of them over the head, moved 1 pixel right
    const TALL_FIT: HatFit = HatFit { size: (27.0, 36.0), sit: 6.0, dx: 3.0 };

    /// The rectangle the Santa cap got before hats could change: bottom 3 pt below the head top
    fn old_cap_rect(head: (f32, f32), cell_pt: f64, cap: (f64, f64)) -> Rect {
        let s = cell_pt / 96.0;
        let (w, h) = (cap.0 * s, cap.1 * s);
        let (hx, hy) = (head.0 as f64 * cell_pt, head.1 as f64 * cell_h(cell_pt));
        Rect { x: hx - w / 2.0, y: hy + 3.0 * s - h, w, h }
    }

    #[test]
    fn santa_numbers_give_the_old_cap_rect_to_the_bit() {
        assert_eq!(SANTA_FIT.size, winter_festive::art::SANTA_CAP);
        let hat = petart::santa_hat();
        assert_eq!(HatFit { size: hat.size, sit: hat.sit, dx: hat.dx }, SANTA_FIT);
        for cell_pt in [64.0, 72.0, 96.0, 128.0, 144.0, 192.0, 77.7] {
            for head in [(0.5, 0.25), (0.31, 0.47), (0.123, 0.987), (0.0, 0.0), (1.0, 1.0)] {
                let (a, b) = (cap_rect(head, cell_pt, SANTA_FIT), old_cap_rect(head, cell_pt, SANTA_FIT.size));
                let bits = |r: Rect| [r.x.to_bits(), r.y.to_bits(), r.w.to_bits(), r.h.to_bits()];
                assert_eq!(bits(a), bits(b), "{cell_pt} {head:?}");
            }
        }
    }

    /// The pixels of a hat's picture, read back by drawing it into a fresh bitmap
    fn hat_pixels(hat: &petart::HatImage) -> (usize, usize, Vec<u8>) {
        let img = &hat.image;
        let (w, h) = (CGImage::width(Some(img)), CGImage::height(Some(img)));
        let mut buf = vec![0u8; w * h * 4];
        let space = CGColorSpace::new_device_rgb().unwrap();
        let ctx = unsafe { CGBitmapContextCreate(buf.as_mut_ptr() as *mut c_void, w, h, 8, w * 4, Some(&space), PREMULTIPLIED_LAST) }.unwrap();
        let ctx = unsafe { CFRetained::from_raw(ctx) };
        CGContext::draw_image(Some(&ctx), CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(w as f64, h as f64)), Some(img));
        drop(ctx);
        (w, h, buf)
    }

    #[test]
    fn the_winter_hat_is_the_santa_cap_the_corner_starts_with() {
        // Coming back to winter from another season must give the picture the app starts with
        let (old, new) = (petart::santa_hat(), season_hat(winter_core::Season::Winter).unwrap());
        assert_eq!(HatFit { size: new.size, sit: new.sit, dx: new.dx }, SANTA_FIT);
        assert_eq!((new.size, new.sit, new.dx), (old.size, old.sit, old.dx));
        let (a, b) = (hat_pixels(&old), hat_pixels(&new));
        assert!(a.2.chunks(4).any(|p| p[3] > 0), "the cap has opaque pixels");
        assert!(a == b, "the winter hat's picture differs from the Santa cap's");
    }

    #[test]
    fn every_season_has_a_hat_picture_and_no_season_has_none() {
        use winter_core::Season;
        assert!(season_hat(Season::None).is_none());
        for s in Season::ALL.into_iter().filter(|s| *s != Season::None) {
            let hat = winter_seasons::hat(s).unwrap();
            let img = season_hat(s).unwrap();
            // Points at pet size 96: three to an art pixel
            let (w, h) = hat.size();
            assert_eq!(img.size, (w as f64 * 3.0, h as f64 * 3.0), "{s:?}");
            assert_eq!((img.sit, img.dx), (hat.sit as f64 * 3.0, hat.dx as f64 * 3.0), "{s:?}");
            assert!(hat_pixels(&img).2.chunks(4).any(|p| p[3] > 0), "{s:?} has opaque pixels");
        }
    }

    #[test]
    fn another_hat_sits_by_its_own_numbers() {
        // The test hat of `--hat tall` carries these numbers
        let hat = test_hat();
        assert_eq!(HatFit { size: hat.size, sit: hat.sit, dx: hat.dx }, TALL_FIT);
        // 27 x 36 pt, 6 pt over the head, 3 pt right of the head's centre
        let r = cap_rect((0.5, 0.25), 96.0, TALL_FIT);
        assert_eq!(r, Rect { x: 48.0 - 13.5 + 3.0, y: 26.0 + 6.0 - 36.0, w: 27.0, h: 36.0 });
        // A shift to the left
        let r = cap_rect((0.5, 0.25), 96.0, HatFit { dx: -3.0, ..TALL_FIT });
        assert_eq!(r.x, 48.0 - 13.5 - 3.0);
        // Twice the size: everything doubles
        let r = cap_rect((0.5, 0.25), 192.0, TALL_FIT);
        assert_eq!(r, Rect { x: 96.0 - 27.0 + 6.0, y: 52.0 + 12.0 - 72.0, w: 54.0, h: 72.0 });
        // A taller hat raises the content more than the Santa cap does
        let (bbox, heads) = ((0.25, 0.5, 0.5, 0.5), vec![vec![Some((0.5, 0.5))]]);
        let santa = content_rect(bbox, &heads, 96.0, Some(SANTA_FIT), None, None);
        let tall = content_rect(bbox, &heads, 96.0, Some(TALL_FIT), None, None);
        assert_eq!(tall.y, (52.0f64 + 6.0 - 36.0).floor());
        assert!(tall.y < santa.y && tall.y + tall.h == 104.0, "{tall:?} {santa:?}");
    }

    #[test]
    fn with_no_hat_the_content_is_the_bare_pet() {
        let bbox = (0.25, 0.5, 0.5, 0.5); // x 24..72, y 52..104 at 96 pt
        // A head right at the top of the body: a hat would reach above it, no hat does not
        let heads = vec![vec![Some((0.5, 0.5)), None], vec![], vec![Some((0.45, 0.55))]];
        let r = content_rect(bbox, &heads, 96.0, None, None, None);
        assert_eq!(r, Rect { x: 24.0, y: 52.0, w: 48.0, h: 52.0 });
        let hatted = content_rect(bbox, &heads, 96.0, Some(SANTA_FIT), None, None);
        assert!(hatted.y < r.y);
        // The badge with no hat is placed only by the head's corner
        let b = badge_rect((70.0, 52.0), None, 3.0, BADGE_W1);
        assert_eq!(b.x, (70.0f64 - 10.5).round());
        let r = content_rect(bbox, &heads, 96.0, None, Some(b), None);
        assert_eq!(r.y, b.y.floor());
        assert_eq!(r.y + r.h, 104.0);
    }

    #[test]
    fn cap_sits_on_the_head_scaled() {
        // At 96 pt a cell is 96 x 104; the cap is 39 x 21 pt and its bottom is 3 pt below the head top
        let r = cap_rect((0.5, 0.25), 96.0, SANTA_FIT);
        assert_eq!(r, Rect { x: 48.0 - 19.5, y: 26.0 + 3.0 - 21.0, w: 39.0, h: 21.0 });
        // Twice the size: everything doubles
        let r = cap_rect((0.5, 0.25), 192.0, SANTA_FIT);
        assert_eq!(r, Rect { x: 96.0 - 39.0, y: 52.0 + 6.0 - 42.0, w: 78.0, h: 42.0 });
    }

    #[test]
    fn content_covers_body_cap_and_badge_and_skips_empty_rows() {
        let bbox = (0.25, 0.5, 0.5, 0.5); // x 24..72, y 52..104 at 96 pt
        // No heads: the body plus the badge at its top-right
        let badge = badge_rect((72.0, 52.0), None, 3.0, 11);
        let r = content_rect(bbox, &[vec![], vec![None]], 96.0, Some(SANTA_FIT), Some(badge), None);
        assert_eq!(r.y + r.h, 104.0, "bottom edge is the feet");
        assert!(r.x <= 24.0 && r.x + r.w >= 72.0 && r.y <= 52.0);
        assert!(r.x + r.w >= badge.x + badge.w && r.y <= badge.y, "the widest badge fits: {r:?} {badge:?}");
        // A head at the left edge, high up: the cap widens and raises the content
        let heads = vec![vec![Some((0.25, 0.5))], vec![]];
        let r = content_rect(bbox, &heads, 96.0, Some(SANTA_FIT), None, None);
        let cap = cap_rect((0.25, 0.5), 96.0, SANTA_FIT);
        assert!(r.x <= cap.x && r.y <= cap.y, "{r:?} {cap:?}");
        assert_eq!(r.y + r.h, 104.0);
        // Whole points
        assert_eq!((r.x.fract(), r.y.fract(), r.w.fract(), r.h.fract()), (0.0, 0.0, 0.0, 0.0));
        // The awake mark at the top-left, outside the body, is held too
        let awake = awake_rect((24.0, 52.0), None, 3.0);
        let r = content_rect(bbox, &[vec![], vec![None]], 96.0, Some(SANTA_FIT), None, Some(awake));
        assert!(r.x <= awake.x && r.y <= awake.y, "the awake mark fits: {r:?} {awake:?}");
    }

    #[test]
    fn the_awake_cup_is_a_closed_outline_with_fill_and_steam() {
        let (w, h, px) = awake_pixels();
        assert_eq!((w, h, px.len()), (7, 7, 49));
        let at = |x: isize, y: isize| {
            if x < 0 || y < 0 || x >= w as isize || y >= h as isize { PX_CLEAR } else { px[y as usize * w + x as usize] }
        };
        let count = |v: u8| px.iter().filter(|p| **p == v).count();
        assert!(count(PX_FILL) >= 6 && count(PX_STEAM) >= 2 && count(PX_INK) >= 15);
        // No fill pixel touches clear air: the outline is closed
        for y in 0..h as isize {
            for x in 0..w as isize {
                if at(x, y) == PX_FILL {
                    for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                        assert!(at(x + dx, y + dy) != PX_CLEAR, "fill at {x},{y} is open");
                    }
                }
            }
        }
        // Steam is above the cup, never beside the fill
        let first_ink = px.iter().position(|p| *p == PX_INK).unwrap() / w;
        let last_steam = px.iter().rposition(|p| *p == PX_STEAM).unwrap() / w;
        assert!(last_steam < first_ink);
    }

    #[test]
    fn the_awake_mark_sits_on_the_top_left_corner_and_clear_of_the_cap() {
        let r = awake_rect((40.0, 40.0), None, 3.0);
        assert_eq!(r, Rect { x: 30.0, y: 30.0, w: 21.0, h: 21.0 });
        // A cap starting at x 45: the mark ends before it
        let cap = Rect { x: 45.0, y: 25.0, w: 35.0, h: 21.0 };
        assert_eq!(awake_rect((40.0, 40.0), Some(cap), 3.0).x, 24.0);
    }

    #[test]
    fn the_head_left_corner_ignores_stray_pixels_and_arms() {
        let (w, h) = (20usize, 20usize);
        let mut a = vec![0u8; w * h];
        a[2 * w + 17] = 255;
        for y in 5..18 {
            for x in 4..14 {
                a[y * w + x] = 255;
            }
        }
        for x in 0..19 {
            a[10 * w + x] = 255;
        }
        assert_eq!(head_corner_left(&a, w, h), Some((4, 5)));
    }

    /// The badge's pixels as text rows: '.' clear, '#' ink, 'o' fill
    fn badge_rows(count: usize) -> Vec<String> {
        let (w, _, px) = badge_pixels(count);
        px.chunks(w).map(|r| r.iter().map(|p| match *p { PX_INK => '#', PX_FILL => 'o', _ => '.' }).collect()).collect()
    }

    #[test]
    fn badge_sizes_corners_and_digits() {
        assert_eq!(badge_pixels(1).0, 7);
        assert_eq!(badge_pixels(9).0, 7);
        assert_eq!(badge_pixels(10).0, 11);
        assert_eq!(badge_pixels(99).0, 11);
        assert_eq!(badge_pixels(1).1, 9);
        assert_eq!(
            badge_rows(1),
            vec![".#####.", "#ooooo#", "#oo#oo#", "#o##oo#", "#oo#oo#", "#oo#oo#", "#o###o#", "#ooooo#", ".#####."]
        );
        assert_eq!(
            badge_rows(8),
            vec![".#####.", "#ooooo#", "#o###o#", "#o#o#o#", "#o###o#", "#o#o#o#", "#o###o#", "#ooooo#", ".#####."]
        );
        // More than nine: "9+"
        assert_eq!(
            badge_rows(12),
            vec![
                ".#########.",
                "#ooooooooo#",
                "#o###ooooo#",
                "#o#o#oo#oo#",
                "#o###o###o#",
                "#ooo#oo#oo#",
                "#o###ooooo#",
                "#ooooooooo#",
                ".#########.",
            ]
        );
        assert_eq!(badge_rows(12), badge_rows(250));
    }

    #[test]
    fn the_head_corner_ignores_stray_pixels_and_arms() {
        // 20 x 20: a stray pixel at the top, a head from x 4..14 at y 5.., arms out to x 18 at y 10
        let (w, h) = (20usize, 20usize);
        let mut a = vec![0u8; w * h];
        a[2 * w + 17] = 255;
        for y in 5..18 {
            for x in 4..14 {
                a[y * w + x] = 255;
            }
        }
        for x in 0..19 {
            a[10 * w + x] = 255;
        }
        assert_eq!(head_corner(&a, w, h), Some((14, 5)));
        assert_eq!(head_corner(&vec![0u8; w * h], w, h), None);
    }

    #[test]
    fn the_badge_sits_half_over_the_corner_and_clear_of_the_cap() {
        // A 3 pt art pixel: 21 x 27 pt, centred on the corner
        let r = badge_rect((80.0, 40.0), None, 3.0, 7);
        assert_eq!(r, Rect { x: 70.0, y: 27.0, w: 21.0, h: 27.0 });
        // "9+" grows to the right from the same left edge
        assert_eq!(badge_rect((80.0, 40.0), None, 3.0, 11), Rect { w: 33.0, ..r });
        // A cap reaching to x 75: the badge starts after it
        let cap = Rect { x: 40.0, y: 25.0, w: 35.0, h: 21.0 };
        assert_eq!(badge_rect((80.0, 40.0), Some(cap), 3.0, 7).x, 75.0);
    }

    #[test]
    fn pet_centre_is_inset_from_the_edge_and_never_crosses_it() {
        let c = Rect { x: 20.0, y: 40.0, w: 60.0, h: 64.0 };
        // Pet centre 30 pt into the panel: panel x = 1440 - 56 - 30
        assert_eq!(pet_origin(c, 30.0, 1440.0, 10.0), (1354.0, 10.0));
        // A wide panel would cross the right edge: pushed left
        let wide = Rect { w: 120.0, ..c };
        assert_eq!(pet_origin(wide, 30.0, 1440.0, 0.0), (1320.0, 0.0));
    }

    #[test]
    fn tray_height_caps_at_four_rows_and_the_screen() {
        assert_eq!(tray_height(&[], 1000.0), 0.0);
        assert_eq!(tray_height(&[50.0, 60.0], 1000.0), 110.0 + GAP);
        let eight = [50.0; 8];
        assert_eq!(tray_height(&eight, 1000.0), 200.0 + 3.0 * GAP);
        assert_eq!(tray_height(&eight, 120.0), 120.0);
    }

    #[test]
    fn the_pill_gets_its_own_strip_only_on_overflow() {
        assert_eq!(tray_view(&[50.0; 3], 1000.0), (150.0 + 2.0 * GAP, 0.0));
        assert_eq!(tray_view(&[50.0; 8], 1000.0), (200.0 + 3.0 * GAP, PILL_H + GAP));
        // Squeezed by the screen: the strip comes out of the rows' share
        assert_eq!(tray_view(&[50.0; 8], 120.0), (120.0 - PILL_H - GAP, PILL_H + GAP));
    }

    #[test]
    fn plan_keeps_unchanged_rebuilds_changed_and_drops_gone() {
        let old = [(1, "a"), (2, "b"), (3, "c")];
        let new = [(3, "c"), (1, "a2"), (4, "d")];
        let (plans, gone) = plan_rows(&old, &new);
        assert_eq!(plans, vec![Plan::Keep(2), Plan::Build(Some(0)), Plan::Build(None)]);
        assert_eq!(gone, vec![1]);
        let (plans, gone) = plan_rows::<&str>(&[], &[(9, "x")]);
        assert_eq!((plans, gone), (vec![Plan::Build(None)], vec![]));
        let (plans, gone) = plan_rows(&old, &[]);
        assert_eq!((plans, gone), (vec![], vec![0, 1, 2]));
        let (plans, _) = plan_rows(&old, &old);
        assert_eq!(plans, vec![Plan::Keep(0), Plan::Keep(1), Plan::Keep(2)]);

        // Real rows: a new `updated` time or hover keeps the view; a changed request rebuilds it
        use winter_claude::tray::RowRequest;
        let row = Row {
            session: "s".into(),
            kind: RowKind::Permission,
            title: "t".into(),
            body: String::new(),
            detail: String::new(),
            requests: vec![RowRequest { id: 1, text: "Claude wants to run:\nls".into(), always: false, in_terminal: true }],
            can_reply: false,
            can_dismiss: false,
            updated: 1.0,
        };
        let st = RowState::default();
        let later = Row { updated: 9.0, ..row.clone() };
        let hovered = RowState { hovered: true, ..st };
        let mut asks_more = row.clone();
        asks_more.requests[0].id = 2;
        let old = [(5, row_key(&row, &st, "r"))];
        let (plans, _) = plan_rows(&old, &[(5, row_key(&later, &hovered, "r"))]);
        assert_eq!(plans, vec![Plan::Keep(0)]);
        let (plans, _) = plan_rows(&old, &[(5, row_key(&asks_more, &st, "r"))]);
        assert_eq!(plans, vec![Plan::Build(Some(0))]);
    }

    #[test]
    fn a_first_row_taller_than_the_screen_scrolls() {
        // A Permission row with four requests on a short screen: the view is what fits, and
        // scrolling reaches the row's bottom (its buttons)
        let hs = [500.0, 50.0];
        let (view, strip) = tray_view(&hs, 400.0);
        assert_eq!((view, strip), (400.0 - PILL_H - GAP, PILL_H + GAP));
        let end = stack_height(&hs) - view;
        assert_eq!(next_scroll(&hs, 0.0, view), end);
        assert!(end + view >= 500.0);
        // Never squeezed below a usable height, even with no room above the pet
        assert!(tray_view(&hs, -50.0).0 >= MIN_TRAY_H);
    }

    #[test]
    fn tray_stays_inside_the_visible_frame() {
        // Dock at the bottom (visible frame starts at y 80), pet top at 70: the tray starts above the Dock
        let vis = (0.0, 80.0, 1440.0, 795.0);
        let (x, bottom, max_h) = tray_place(70.0, vis);
        assert_eq!((x, bottom), (1440.0 - TRAY_MARGIN - TRAY_W, 80.0 + TRAY_LIFT));
        assert_eq!(max_h, 875.0 - TRAY_MARGIN - bottom);
        // Pet top above the Dock: the tray sits on the pet
        assert_eq!(tray_place(150.0, vis).1, 150.0 + TRAY_LIFT);
        // Dock on the right (visible frame 1380 wide): the right edge comes in with it
        assert_eq!(tray_place(70.0, (0.0, 0.0, 1380.0, 875.0)).0, 1380.0 - TRAY_MARGIN - TRAY_W);
    }

    /// The gauge's pixels as text rows: '.' clear, '#' ink, 'o' lit, '-' unlit
    fn gauge_rows(lit: &[usize]) -> Vec<String> {
        let (w, _, px) = gauge_pixels(lit);
        px.chunks(w).map(|r| r.iter().map(|p| match *p { PX_INK => '#', PX_FILL => 'o', PX_UNLIT => '-', _ => '.' }).collect()).collect()
    }

    /// One bar's five rows with `lit` of its ten two-pixel cells lit
    fn bar_rows(lit: usize) -> Vec<String> {
        let edge = format!(".{}.", "#".repeat(20));
        let cells = format!("#{}{}#", "o".repeat(2 * lit), "-".repeat(20 - 2 * lit));
        vec![edge.clone(), cells.clone(), cells.clone(), cells, edge]
    }

    #[test]
    fn the_gauge_is_outlined_bars_of_ten_cells() {
        let clear = vec![".".repeat(22)];
        // One bar, empty (0%): 22 x 5, cut corners, the outline, every cell unlit
        let (w, h, px) = gauge_pixels(&[0]);
        assert_eq!((w, h, px.len()), (22, 5, 110));
        assert_eq!(gauge_rows(&[0])[0], ".####################.");
        assert_eq!(gauge_rows(&[0])[1], "#--------------------#");
        assert_eq!(gauge_rows(&[0]), bar_rows(0));
        // 35%: four of the ten cells, each two pixels wide and three high
        assert_eq!(limits::cells(35.0, GAUGE_CELLS), 4);
        assert_eq!(gauge_rows(&[4])[2], "#oooooooo------------#");
        // 100%: all ten, and never over the outline
        assert_eq!(gauge_rows(&[limits::cells(100.0, GAUGE_CELLS)])[3], "#oooooooooooooooooooo#");
        // Two bars: 22 x 11 with a clear row between them; three: 22 x 17
        assert_eq!(gauge_pixels(&[4, 5]).1, 11);
        assert_eq!(gauge_rows(&[4, 5]), [bar_rows(4), clear.clone(), bar_rows(5)].concat());
        assert_eq!(gauge_pixels(&[9, 10, 8]).1, 17);
        assert_eq!(gauge_rows(&[9, 10, 8]), [bar_rows(9), clear.clone(), bar_rows(10), clear, bar_rows(8)].concat());
    }

    #[test]
    fn the_gauge_takes_each_bars_level_colour() {
        use winter_claude::tray::RowKind::{Done, Failed, Permission};
        let rgb = |k| rowlook::accent(k).map(to8);
        let (w, _, art) = gauge_rgba(&[(3, Level::Warm), (10, Level::Hot), (1, Level::Ok)]);
        let at = |x: usize, y: usize| art[y * w + x];
        assert_eq!(at(0, 0)[3], 0, "the cut corner is clear");
        assert_eq!(at(0, 5)[3], 0, "so is the row between the bars");
        assert_eq!(at(1, 0), [BADGE_INK[0], BADGE_INK[1], BADGE_INK[2], 255], "the badge's ink");
        assert_eq!(at(1, 1)[..3], rgb(Permission), "top bar, lit: amber");
        assert_eq!(at(7, 2)[..3], GAUGE_UNLIT, "top bar, unlit");
        assert_eq!(at(20, 8)[..3], rgb(Failed), "second bar, lit: red");
        assert_eq!(at(2, 13)[..3], rgb(Done), "third bar, lit: green");
    }

    #[test]
    fn the_gauge_redraws_for_cells_and_levels_only() {
        let bar = |percent: f64| GaugeBar { percent, level: limits::level(percent) };
        assert_eq!(gauge_key(&[bar(41.0), bar(0.0)]), gauge_key(&[bar(44.0), bar(0.0)]), "same four cells");
        assert_ne!(gauge_key(&[bar(44.0), bar(0.0)]), gauge_key(&[bar(46.0), bar(0.0)]), "a fifth cell");
        assert_eq!(gauge_key(&[bar(0.0), bar(100.0)]), vec![(0, Level::Ok), (10, Level::Hot)]);
        assert_ne!(gauge_key(&[bar(36.0)]), gauge_key(&[bar(36.0), bar(36.0)]));
    }

    #[test]
    fn a_point_is_in_a_rectangle_up_to_its_far_edges() {
        let pet = (1612.0, 0.0, 94.0, 89.0);
        assert!(point_in((1612.0, 0.0), pet));
        assert!(point_in((1700.0, 88.5), pet));
        assert!(!point_in((1706.0, 40.0), pet), "the right edge is outside");
        assert!(!point_in((1611.9, 40.0), pet));
        assert!(!point_in((1650.0, 89.0), pet));
    }

    #[test]
    fn the_corner_is_solid_while_held_and_for_a_while_after_a_wake() {
        // Held (the pointer on it, or an answer waited for): solid, whatever the clock says
        assert_eq!(target_alpha(true, 100.0, 0.0), 1.0);
        // Not held: solid until the wake runs out, then at rest
        assert_eq!(target_alpha(false, 100.0, 100.0 + AWAKE_FOR), 1.0);
        assert_eq!(target_alpha(false, 107.9, 108.0), 1.0);
        assert_eq!(target_alpha(false, 108.0, 108.0), REST_ALPHA);
        assert_eq!(target_alpha(false, 0.0, 0.0), REST_ALPHA, "never woken");
    }

    #[test]
    fn the_resting_body_box_ignores_stray_pixels() {
        // 20 x 20: a stray pixel at the top, a body from x 4..14 at y 5..18, arms out to x 0..19 at y 10
        let (w, h) = (20usize, 20usize);
        let mut a = vec![0u8; w * h];
        a[2 * w + 17] = 255;
        for y in 5..18 {
            for x in 4..14 {
                a[y * w + x] = 255;
            }
        }
        for x in 0..19 {
            a[10 * w + x] = 255;
        }
        assert_eq!(body_box(&a, w, h), Some((0, 5, 19, 18)));
        assert_eq!(body_box(&vec![0u8; w * h], w, h), None);
    }

    #[test]
    fn the_gauge_stands_left_of_the_resting_body_inside_the_visible_frame() {
        let vis = (0.0, 0.0, 1440.0, 875.0);
        // Body at x 1340, 60 high from y 20: the gauge is 6 pt left of it, centred on its height
        assert_eq!(gauge_place((1340.0, 20.0, 50.0, 60.0), (36.0, 27.0), 6.0, vis), (1298.0, 37.0));
        // Whole points
        assert_eq!(gauge_place((1340.3, 20.0, 50.0, 60.0), (38.0, 29.0), 6.25, vis), (1296.0, 36.0));
        // No room on the left (a Dock there): it stops at the visible frame's left edge
        assert_eq!(gauge_place((90.0, 20.0, 50.0, 60.0), (36.0, 27.0), 6.0, (70.0, 0.0, 1370.0, 875.0)), (70.0, 37.0));
        // The pet stands behind a Dock at the bottom: the gauge stays above the Dock
        assert_eq!(gauge_place((1340.0, 0.0, 50.0, 60.0), (36.0, 27.0), 6.0, (0.0, 80.0, 1440.0, 795.0)), (1298.0, 80.0));
    }

    #[test]
    fn the_numbers_card_sits_left_of_the_gauge_inside_the_visible_frame() {
        let vis = (0.0, 0.0, 1440.0, 875.0);
        // Left of the gauge by the gap, bottoms level
        assert_eq!(limits_place((1298.0, 37.0, 36.0, 27.0), (250.0, 56.0), vis), (1298.0 - LIMITS_GAP - 250.0, 37.0));
        // No room on the left (a Dock there takes 70 pt): it stops at the visible frame's left edge
        assert_eq!(limits_place((200.0, 40.0, 36.0, 27.0), (250.0, 56.0), (70.0, 0.0, 1370.0, 875.0)), (70.0, 40.0));
        // The gauge is below the visible frame: the card stays inside it
        assert_eq!(limits_place((1300.0, 0.0, 36.0, 27.0), (250.0, 56.0), (0.0, 80.0, 1440.0, 795.0)), (1044.0, 80.0));
        // Never past the right or the top either
        assert_eq!(limits_place((1700.0, 900.0, 36.0, 27.0), (250.0, 56.0), vis), (1190.0, 819.0));
    }

    #[test]
    fn a_permission_row_scrolled_out_of_sight_sends_the_tray_to_the_top() {
        let hs = [120.0, 50.0, 50.0, 50.0, 50.0, 50.0];
        let view = 200.0;
        let perm = [true, false, false, false, false, false];
        assert!(!permission_lost(&hs, &perm, 0.0, view));
        assert!(permission_lost(&hs, &perm, 10.0, view), "its top is cut");
        assert!(!permission_lost(&hs, &[false; 6], 100.0, view));
        // A second permission row below the fold is not "above" it
        assert!(!permission_lost(&hs, &[true, false, false, false, false, true], 0.0, view));
        // Taller than the view: scrolling down to its buttons is fine, past them is not
        let tall = [500.0, 50.0];
        assert!(!permission_lost(&tall, &[true, false], 300.0, view));
        assert!(permission_lost(&tall, &[true, false], 350.0, view));
    }

    #[test]
    fn the_tray_jumps_to_the_top_only_for_news_and_never_under_the_typist() {
        assert_eq!(decide_jump(false, false, false, false), (false, false), "nothing new: the scroll position stays");
        assert_eq!(decide_jump(true, false, false, false), (true, false), "a new first row");
        assert_eq!(decide_jump(false, true, false, false), (true, false), "a new or rebuilt Permission row out of sight");
        // Typing: no jump, but it is owed, through later layouts with nothing new...
        assert_eq!(decide_jump(false, true, true, false), (false, true));
        assert_eq!(decide_jump(false, false, true, true), (false, true));
        // ...and paid on the first layout after the typing stops
        assert_eq!(decide_jump(false, false, false, true), (true, false));
        // Only fresh Permission rows count: an old one scrolled past does not pull the tray up
        let hs = [120.0, 50.0, 50.0, 50.0, 50.0];
        assert!(!permission_lost(&hs, &[false; 5], 100.0, 200.0));
        assert!(permission_lost(&hs, &[true, false, false, false, false], 100.0, 200.0));
        assert!(!permission_lost(&hs, &[], 100.0, 200.0), "layouts with no news pass no rows");
    }

    #[test]
    fn refocus_only_into_a_real_reply_field() {
        assert!(should_refocus(true, true, true, true));
        assert!(!should_refocus(true, true, true, false), "turned into a Permission row: no field");
        assert!(!should_refocus(false, true, true, true), "kept views keep their focus themselves");
        assert!(!should_refocus(true, true, false, true), "the tray did not have the keyboard");
        assert!(!should_refocus(true, false, true, true), "no longer replying");
    }

    #[test]
    fn the_tray_keeps_the_keyboard_only_for_a_live_text_view() {
        // Typing in a live reply field, or a selection in a live detail box: kept
        assert!(!must_release(true, true, true, false));
        // The reply box closed, or the row turned into a Permission row: given back
        assert!(must_release(true, false, true, false));
        // (b) a detail-box selection whose row was rebuilt or removed: the first responder fell
        // back to the panel itself, so nothing live holds it: given back
        assert!(must_release(true, false, true, false));
        // (a) the last row left while typing: no release, the fade-out drops the keyboard...
        assert!(!must_release(true, false, false, true));
        // ...and when a new row arrives before the fade ends, the show's layout gives it back
        assert!(must_release(true, false, true, false));
        // The panel is not key: never (no order-out/in flicker)
        assert!(!must_release(false, false, true, false));
        // The tray turned off with rows left: the hide drops the keyboard
        assert!(!must_release(true, false, true, true));
    }

    #[test]
    fn typed_text_waits_while_the_row_has_no_reply_field() {
        let mut st = ReplyStash::default();
        // Typing, then the row becomes a Permission row (no field): the text is kept
        assert_eq!(st.rebuilt(7, true, Some("half a repl".into()), false), None);
        assert_eq!(st.0.get(&7).map(|s| s.as_str()), Some("half a repl"));
        // Rebuilt again without a field: still kept
        assert_eq!(st.rebuilt(7, true, None, false), None);
        // A reply field again: the text comes back and leaves the stash
        assert_eq!(st.rebuilt(7, true, None, true).as_deref(), Some("half a repl"));
        assert!(st.0.is_empty());
        // Replying ends: dropped
        st.rebuilt(8, true, Some("x".into()), false);
        assert_eq!(st.rebuilt(8, false, None, true), None);
        assert!(st.0.is_empty());
        // The row goes away: dropped
        st.rebuilt(9, true, Some("y".into()), false);
        st.keep(&[3]);
        assert!(st.0.is_empty());
    }

    #[test]
    fn fresh_rows_are_permission_rows_built_this_time() {
        use RowKind::*;
        let kinds = [Permission, Permission, Permission, Question];
        let plans = [Plan::Build(None), Plan::Build(Some(3)), Plan::Keep(0), Plan::Build(None)];
        assert_eq!(fresh_permission(&kinds, &plans), vec![true, true, false, false]);
    }

    #[test]
    fn the_pill_takes_the_permission_colour_when_a_request_is_below_the_fold() {
        let hs = [50.0; 6];
        let view = 200.0 + 3.0 * GAP;
        assert!(!permission_below(&hs, &[true, false, false, false, false, false], 0.0, view), "the request shows");
        assert!(permission_below(&hs, &[true, true, true, true, true, false], 0.0, view), "the fifth request is hidden");
        assert!(!permission_below(&hs, &[true, true, true, true, true, false], 50.0 + GAP, view), "scrolled to it");
    }

    #[test]
    fn the_caret_comes_back_where_it_was_or_at_the_end() {
        assert_eq!(caret(Some((3, 2)), 10), (3, 2));
        assert_eq!(caret(Some((8, 5)), 10), (8, 2), "cut to the text");
        assert_eq!(caret(Some((12, 0)), 10), (10, 0));
        assert_eq!(caret(None, 10), (10, 0), "nothing saved: at the end, nothing selected");
    }

    #[test]
    fn the_paused_pet_stands_above_a_dock_at_the_bottom() {
        assert_eq!(feet_y(Some(40.0), 0.0, 70.0), 39.0, "on the snow, unchanged");
        assert_eq!(feet_y(None, 0.0, 70.0), 70.0, "Dock at the bottom");
        assert_eq!(feet_y(None, 0.0, 0.0), 0.0, "Dock on a side or hidden");
    }

    #[test]
    fn moving_the_tray_lays_it_out_again_only_when_it_no_longer_fits() {
        assert!(!needs_full_layout(300.0, 500.0));
        assert!(!needs_full_layout(300.0, 300.0));
        assert!(needs_full_layout(300.0, 280.0), "the ground rose: the capped tray must shrink");
    }

    #[test]
    fn more_counts_rows_below_the_fold() {
        let eight = [50.0; 8];
        let view = 200.0 + 3.0 * GAP;
        assert_eq!(more_count(&eight, 0.0, view), 4);
        assert_eq!(more_count(&[50.0; 3], 0.0, 150.0 + 2.0 * GAP), 0);
        // Scrolled one row down
        assert_eq!(more_count(&eight, 50.0 + GAP, view), 3);
        // At the end
        let doc = 8.0 * 50.0 + 7.0 * GAP;
        assert_eq!(more_count(&eight, doc - view, view), 0);
    }

    #[test]
    fn next_scroll_moves_one_row_and_stops_at_the_end() {
        let eight = [50.0; 8];
        let view = 200.0 + 3.0 * GAP;
        let doc = 8.0 * 50.0 + 7.0 * GAP;
        assert_eq!(next_scroll(&eight, 0.0, view), 50.0 + GAP);
        assert_eq!(next_scroll(&eight, 50.0 + GAP, view), 100.0 + 2.0 * GAP);
        assert_eq!(next_scroll(&eight, doc - view, view), doc - view);
        assert_eq!(next_scroll(&[50.0; 2], 0.0, 200.0), 0.0);
    }
}
