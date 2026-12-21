//! The corner: the animated pet in its own small panel at the bottom right of the main display,
//! and above it the tray's panel with one row per Claude Code session. Each panel is exactly as
//! big as what it draws, so empty space never swallows clicks.
//!
//! The pet view is also the frame timer's target and reports timer, hover and clicks to the app
//! (`claude_corner_tick`, `claude_corner_hover`, `claude_pet_clicked`); the app calls back into
//! [`Corner::tick`] and [`Corner::hover`].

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
    NSViewBoundsDidChangeNotification, NSWindowCollectionBehavior, NSWindowStyleMask,
};
use objc2_core_foundation::{CFRetained, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{CGBitmapContextCreateImage, CGBitmapContextGetData, CGColorSpace, CGContext, CGImage};
use objc2_foundation::{
    NSAttributedString, NSDictionary, NSNotification, NSNotificationCenter, NSPoint, NSRect, NSRunLoop, NSRunLoopCommonModes,
    NSRange, NSSize, NSString, NSTimer,
};
use objc2_quartz_core::{kCAFilterNearest, kCAGravityResize, CALayer, CATransaction};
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
/// Badge diameter
/// Seconds rows and the tray take to fade in or out
const FADE: f64 = 0.18;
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

/// The cap for a head top (fractions of the cell): bottom-centre one cap pixel (3 pt at 96 pt)
/// below the head top, everything scaled by `cell_pt / 96`
fn cap_rect(head: (f32, f32), cell_pt: f64, cap: (f64, f64)) -> Rect {
    let s = cell_pt / 96.0;
    let (w, h) = (cap.0 * s, cap.1 * s);
    let (hx, hy) = (head.0 as f64 * cell_pt, head.1 as f64 * cell_h(cell_pt));
    Rect { x: hx - w / 2.0, y: hy + 3.0 * s - h, w, h }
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

/// What the pet panel must hold, in cell points: the body over all frames, the cap on every head
/// and the badge at its widest (`badge`), grown out to whole points. Its bottom edge is the feet
/// (the bottom of `bbox`). Rows without frames (the sideways runs are not loaded) are skipped.
fn content_rect(
    bbox: (f32, f32, f32, f32),
    heads: &[Vec<Option<(f32, f32)>>],
    cell_pt: f64,
    cap: (f64, f64),
    badge: Option<Rect>,
) -> Rect {
    let body = bbox_rect(bbox, cell_pt);
    let mut r = body;
    if let Some(b) = badge {
        r = r.union(b);
    }
    for head in heads.iter().flatten().flatten() {
        r = r.union(cap_rect(*head, cell_pt, cap));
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
    /// by default), without making this app the active app.
    #[unsafe(super(NSPanel))]
    #[thread_kind = MainThreadOnly]
    #[name = "WinterCornerPanel"]
    pub struct CornerPanel;

    impl CornerPanel {
        #[unsafe(method(canBecomeKeyWindow))]
        fn can_become_key(&self) -> bool {
            true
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
/// One queued retry at most per kind of callback: [tick, hover, click]
static PENDING: [AtomicBool; 3] = [AtomicBool::new(false), AtomicBool::new(false), AtomicBool::new(false)];

/// What the pet view reports to the app
#[derive(Clone, Copy)]
enum Report {
    Tick = 0,
    Hover = 1,
    Click = 2,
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
    if matches!(r, Report::Click) {
        CLICKS.store(0, Ordering::Relaxed);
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
    panel.setCollectionBehavior(
        NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::Stationary
            | NSWindowCollectionBehavior::FullScreenAuxiliary
            | NSWindowCollectionBehavior::IgnoresCycle,
    );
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

/// An image of `w` x `h` art pixels from `badge_pixels`, in the badge's colours, each art pixel a
/// `block` x `block` square of image pixels. Drawing the blocks into the image keeps the edges
/// crisp wherever it is scaled with smoothing (renderInContext ignores the nearest filter).
fn badge_image(w: usize, h: usize, px: &[u8], fill: [f64; 3], block: usize) -> Option<CFRetained<CGImage>> {
    let to8 = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    let fill = [to8(fill[0]), to8(fill[1]), to8(fill[2])];
    let colour = |p: u8| match p {
        PX_INK => [BADGE_INK[0], BADGE_INK[1], BADGE_INK[2], 255],
        PX_FILL => [fill[0], fill[1], fill[2], 255],
        _ => [0, 0, 0, 0],
    };
    let block = block.max(1);
    let (iw, ih) = (w * block, h * block);
    let mut rgba = vec![0u8; iw * ih * 4];
    for y in 0..ih {
        for x in 0..iw {
            let c = colour(px[(y / block) * w + x / block]);
            rgba[(y * iw + x) * 4..(y * iw + x) * 4 + 4].copy_from_slice(&c);
        }
    }
    let space = CGColorSpace::new_device_rgb()?;
    let raw = unsafe { CGBitmapContextCreate(rgba.as_mut_ptr().cast(), iw, ih, 8, iw * 4, Some(&space), PREMULTIPLIED_LAST) }?;
    let ctx: CFRetained<CGContext> = unsafe { CFRetained::from_raw(raw) };
    // CreateImage copies the pixels, so `rgba` may go afterwards
    CGBitmapContextCreateImage(Some(&ctx))
}

/// The resting frame's (idle, first) head corner as fractions of the cell
fn rest_corner(art: &PetArt) -> Option<(f64, f64)> {
    let img = art.frames.first()?.first()?;
    let (w, h) = (CGImage::width(Some(img)), CGImage::height(Some(img)));
    let space = CGColorSpace::new_device_rgb()?;
    let raw = unsafe { CGBitmapContextCreate(std::ptr::null_mut(), w, h, 8, w * 4, Some(&space), PREMULTIPLIED_LAST) }?;
    let ctx: CFRetained<CGContext> = unsafe { CFRetained::from_raw(raw) };
    CGContext::draw_image(Some(&ctx), CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(w as f64, h as f64)), Some(img));
    let data = CGBitmapContextGetData(Some(&ctx)) as *const u8;
    if data.is_null() {
        return None;
    }
    let rgba = unsafe { std::slice::from_raw_parts(data, w * h * 4) };
    let alpha: Vec<u8> = rgba.chunks_exact(4).map(|p| p[3]).collect();
    let (right, top) = head_corner(&alpha, w, h)?;
    Some((right as f64 / w as f64, top as f64 / h as f64))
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
    let changes = RcBlock::new(move |ctx: NonNull<NSAnimationContext>| {
        unsafe { ctx.as_ref() }.setDuration(FADE);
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
    cap: Retained<CALayer>,
    cap_size: (f64, f64),
    badge: Retained<CALayer>,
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
        let (cap_img, cap_size) = petart::cap_image();
        unsafe { cap.setContents(Some(image_obj(&cap_img))) };
        cap.setHidden(true);
        // A bitmap at art-pixel size, scaled up with the nearest filter like the sprite and the cap
        let badge = new_layer();
        badge.setHidden(true);
        root.addSublayer(&sprite);
        root.addSublayer(&cap);
        root.addSublayer(&badge);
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
            cap_size,
            badge,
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
        }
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
        self.rest_corner = self.art.as_ref().and_then(rest_corner);
        if self.art.is_some() {
            self.content = self.compute_content();
            self.layout_pet_layers();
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
        if self.pet_shown() {
            self.place_pet();
            // Redraw the current frame so the cap takes the new scale; the player is not touched
            let now = self.now_ms();
            self.show_at(now);
        }
        self.relayout();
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
            self.apply();
        }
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
        self.apply();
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

    /// The frame timer fired
    pub fn tick(&mut self) {
        // `show_at` stops the timer it replaces, so no second timer chain can start
        self.apply();
    }

    pub fn hover(&mut self, inside: bool) {
        if !self.pet_shown() {
            return;
        }
        self.hovering = inside;
        self.apply();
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
        let cap = a.head.first().and_then(|r| r.first()).copied().flatten().map(|h| cap_rect(h, self.cell_pt, self.cap_size));
        Some(badge_rect(corner, cap, self.art_px(), w_px))
    }

    /// The pet panel's content rect for the art and size held, with room for the widest badge
    fn compute_content(&self) -> Rect {
        let Some(a) = &self.art else { return self.content };
        let widest = badge_pixels(10).0;
        content_rect(a.bbox, &a.head, self.cell_pt, self.cap_size, self.badge_at(widest))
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
        CATransaction::commit();
    }

    fn place_pet(&self) {
        let Some(screen) = main_screen(self.mtm) else { return };
        let f = screen.frame();
        let feet = feet_y(self.ground, f.origin.y, screen.visibleFrame().origin.y);
        let (x, y) = pet_origin(self.content, self.pet_cx(), f.origin.x + f.size.width, feet);
        self.pet_panel.setFrame_display(ns_rect(x, y, self.content.w, self.content.h), true);
    }

    /// Show or hide the pet panel after a change of art or visibility, and move the tray with it
    fn update_pet(&mut self) {
        if self.pet_shown() {
            self.place_pet();
            if !self.offscreen {
                self.pet_panel.orderFrontRegardless();
            }
            self.apply();
        } else {
            self.cancel_timer();
            self.hovering = false;
            self.pet_panel.orderOut(None);
        }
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
        self.player.set(self.effective(), now);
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
        let picked = art.frames.get(r).and_then(|row| row.get(c)).map(|img| (img, art.head.get(r).and_then(|h| h.get(c)).copied().flatten()));
        // A row without frames should never be asked for; show the first idle frame, capless
        let picked = picked.or_else(|| art.frames.first().and_then(|row| row.first()).map(|img| (img, None)));
        let Some((img, head)) = picked else { return };
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        unsafe { self.sprite.setContents(Some(image_obj(img))) };
        match head {
            Some(h) => {
                let r = cap_rect(h, self.cell_pt, self.cap_size);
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
        if let Some(w) = wake.filter(|_| !self.suspended) {
            let secs = (w.saturating_sub(now_ms)).max(1) as f64 / 1000.0;
            let target: &AnyObject = &self.pet_view;
            let t = unsafe { NSTimer::timerWithTimeInterval_target_selector_userInfo_repeats(secs, target, sel!(cornerTick:), None, false) };
            unsafe { NSRunLoop::mainRunLoop().addTimer_forMode(&t, NSRunLoopCommonModes) };
            self.timer = Some(t);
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

impl Drop for Corner {
    fn drop(&mut self) {
        self.cancel_timer();
        self.pet_panel.orderOut(None);
        self.tray_panel.orderOut(None);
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
    CGContext::set_rgb_fill_color(Some(&ctx), 0.32, 0.36, 0.42, 1.0);
    CGContext::fill_rect(Some(&ctx), CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(pw as f64, ph as f64)));
    CGContext::scale_ctm(Some(&ctx), scale, scale);
    layer.renderInContext(&ctx);
    let Some(img) = CGBitmapContextCreateImage(Some(&ctx)) else { return false };
    let rep = NSBitmapImageRep::initWithCGImage(NSBitmapImageRep::alloc(), &img);
    write_png(&rep, path)
}

/// A view on a dark backdrop (16 pt around it), as it looks on a dark desktop
fn view_png(view: &NSView, path: &str, mtm: MainThreadMarker) -> bool {
    use objc2_app_kit::{NSAppearance, NSAppearanceCustomization, NSAppearanceNameDarkAqua};
    let pad = 16.0;
    let s = view.frame().size;
    let root = NSView::initWithFrame(NSView::alloc(mtm), ns_rect(0.0, 0.0, s.width + 2.0 * pad, s.height + 2.0 * pad));
    root.setWantsLayer(true);
    if let Some(l) = root.layer() {
        l.setBackgroundColor(Some(&NSColor::colorWithSRGBRed_green_blue_alpha(0.1, 0.12, 0.17, 1.0).CGColor()));
    }
    unsafe { root.setAppearance(NSAppearance::appearanceNamed(NSAppearanceNameDarkAqua).as_deref()) };
    view.setFrameOrigin(NSPoint::new(pad, pad));
    root.addSubview(view);
    root.layoutSubtreeIfNeeded();
    let Some(rep) = root.bitmapImageRepForCachingDisplayInRect(root.bounds()) else { return false };
    root.cacheDisplayInRect_toBitmapImageRep(root.bounds(), &rep);
    let ok = write_png(&rep, path);
    view.removeFromSuperview();
    ok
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

/// Look check: the pet in each animation and the tray with sample rows, to
/// `<prefix>-pet-<anim>-<n>.png`, `<prefix>-tray.png` and `<prefix>-tray-many.png`. No server, no
/// sessions, no stored settings.
pub fn snapshot(mtm: MainThreadMarker, prefix: &str) -> i32 {
    use winter_claude::tray::RowRequest;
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

    if failed == 0 && ok > 0 {
        0
    } else {
        1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GAP: f64 = 6.0;

    #[test]
    fn cap_sits_on_the_head_scaled() {
        // At 96 pt a cell is 96 x 104; the cap is 39 x 21 pt and its bottom is 3 pt below the head top
        let r = cap_rect((0.5, 0.25), 96.0, (39.0, 21.0));
        assert_eq!(r, Rect { x: 48.0 - 19.5, y: 26.0 + 3.0 - 21.0, w: 39.0, h: 21.0 });
        // Twice the size: everything doubles
        let r = cap_rect((0.5, 0.25), 192.0, (39.0, 21.0));
        assert_eq!(r, Rect { x: 96.0 - 39.0, y: 52.0 + 6.0 - 42.0, w: 78.0, h: 42.0 });
    }

    #[test]
    fn content_covers_body_cap_and_badge_and_skips_empty_rows() {
        let bbox = (0.25, 0.5, 0.5, 0.5); // x 24..72, y 52..104 at 96 pt
        // No heads: the body plus the badge at its top-right
        let badge = badge_rect((72.0, 52.0), None, 3.0, 11);
        let r = content_rect(bbox, &[vec![], vec![None]], 96.0, (39.0, 21.0), Some(badge));
        assert_eq!(r.y + r.h, 104.0, "bottom edge is the feet");
        assert!(r.x <= 24.0 && r.x + r.w >= 72.0 && r.y <= 52.0);
        assert!(r.x + r.w >= badge.x + badge.w && r.y <= badge.y, "the widest badge fits: {r:?} {badge:?}");
        // A head at the left edge, high up: the cap widens and raises the content
        let heads = vec![vec![Some((0.25, 0.5))], vec![]];
        let r = content_rect(bbox, &heads, 96.0, (39.0, 21.0), None);
        let cap = cap_rect((0.25, 0.5), 96.0, (39.0, 21.0));
        assert!(r.x <= cap.x && r.y <= cap.y, "{r:?} {cap:?}");
        assert_eq!(r.y + r.h, 104.0);
        // Whole points
        assert_eq!((r.x.fract(), r.y.fract(), r.w.fract(), r.h.fract()), (0.0, 0.0, 0.0, 0.0));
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
