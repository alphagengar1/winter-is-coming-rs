//! The look of one tray row: a session's status, text and controls.
//!
//! A dark frosted card per session: a status mark in the kind's colour, the title, then either two
//! lines of what happened, everything Claude said in a small scrolling box (expanded), or for a
//! permission row each request with its buttons. On hover a ✕, a chevron and "Reply" appear on
//! line 1 (the title gives way), so hovering never changes the row's height. Nothing moves on its
//! own: the Working mark is a still glyph.

use std::cell::{Cell, RefCell};

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool, NSObjectProtocol, ProtocolObject, Sel};
use objc2::{define_class, msg_send, sel, AllocAnyThread, ClassType, DefinedClass, MainThreadMarker, MainThreadOnly, Message};
use objc2_app_kit::{
    NSButton, NSColor, NSControl, NSControlTextEditingDelegate, NSEvent, NSFocusRingType, NSFont, NSFontAttributeName,
    NSFontWeightMedium, NSFontWeightRegular, NSFontWeightSemibold, NSForegroundColorAttributeName, NSLineBreakMode,
    NSScrollView, NSStringDrawing, NSStringDrawingOptions, NSStringNSExtendedStringDrawing, NSTextAlignment, NSTextField,
    NSTextFieldDelegate, NSTextView, NSTrackingArea, NSTrackingAreaOptions, NSView, NSVisualEffectBlendingMode,
    NSVisualEffectMaterial, NSVisualEffectState, NSVisualEffectView, NSWindow,
};
use objc2_foundation::{NSAttributedString, NSDictionary, NSPoint, NSRect, NSSize, NSString};
use winter_claude::limits::{self, Level};
use winter_claude::tray::{Row, RowKind, RowRequest};

use super::claude::CardAction;
use super::delegate::Delegate;

pub const TRAY_W: f64 = 320.0;
pub const ROW_GAP: f64 = 6.0;
/// Width of the limits numbers card
pub const LIMITS_W: f64 = 250.0;

/// How one row is shown right now. `Claude` keeps `expanded` and `replying` per session.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RowState {
    pub expanded: bool,
    pub replying: bool,
    /// The Mac is kept awake while this row's session works: its "Awake" switch is on
    pub awake: bool,
    pub hovered: bool,
}

/// The fill of the "Awake" switch while it is on: the warm yellow of the cup on the pet
const AWAKE_FILL: [f64; 3] = [0.98, 0.82, 0.4];
const AWAKE_TITLE: &str = "Awake";

/// The kind's colour, close to the status lights. Working is the quiet grey of its mark.
pub fn accent(kind: RowKind) -> [f64; 3] {
    match kind {
        RowKind::Permission => [0.95, 0.66, 0.3],
        RowKind::Question => [0.45, 0.68, 0.95],
        RowKind::Done => [0.5, 0.8, 0.5],
        RowKind::Failed => [0.9, 0.4, 0.35],
        RowKind::Working => [0.72, 0.74, 0.78],
    }
}

/// The still status mark: spinner, clock, question mark, check, warning
fn mark(kind: RowKind) -> &'static str {
    match kind {
        RowKind::Working => "◐",
        RowKind::Permission => "◷",
        RowKind::Question => "?",
        RowKind::Done => "✓",
        RowKind::Failed => "⚠\u{FE0E}",
    }
}

/// The body of a permission row whose request the controller does not know yet
const WAITING: &str = "Waiting for the request…";

const CORNER: f64 = 12.0;
const PAD_X: f64 = 12.0;
const PAD_Y: f64 = 8.0;
/// Width of the text inside the padding
const TEXT_W: f64 = TRAY_W - 2.0 * PAD_X;
/// Line 1: status mark and title
const HEAD_H: f64 = 18.0;
/// The square the status mark, ✕ and chevron each sit in
const SLOT: f64 = 18.0;
/// Space between the parts of a row
const GAP: f64 = 6.0;
const BUTTON_H: f64 = 22.0;
const BUTTON_GAP: f64 = 6.0;
/// Extra width of a button around its title
const BUTTON_PAD: f64 = 18.0;
const HAIRLINE: f64 = 1.0;
const BODY_SIZE: f64 = 12.0;
const BODY_LINES: usize = 2;
const REQUEST_LINES: usize = 4;
/// Height of the scrolling box with everything Claude said
const DETAIL_H: f64 = 150.0;
/// A text field draws its text this far in from each side
const TEXT_INSET: f64 = 2.0;
/// Titles: near white
const TITLE_INK: ([f64; 3], f64) = ([1.0, 1.0, 1.0], 0.95);
/// What happened, under the title: dimmer
const BODY_INK: ([f64; 3], f64) = ([0.85, 0.87, 0.9], 0.8);

// MARK: Sizing (pure maths, plus text measuring)

/// Height of a session row (every kind but Permission): line 1, the body (or the detail box) and,
/// while replying, the reply field under it
fn session_height(body_h: f64, reply_row: bool) -> f64 {
    let mut h = PAD_Y + HEAD_H + PAD_Y;
    if body_h > 0.0 {
        h += GAP + body_h;
    }
    if reply_row {
        h += GAP + BUTTON_H;
    }
    h
}

/// Height of a permission row: line 1, then per request its text (`.0` tall) and its button rows
/// (`.1`), requests apart by a hairline
fn permission_height(reqs: &[(f64, usize)]) -> f64 {
    let mut h = PAD_Y + HEAD_H + PAD_Y;
    for (i, &(text_h, rows)) in reqs.iter().enumerate() {
        if i > 0 {
            h += GAP + HAIRLINE;
        }
        h += GAP + text_h + GAP + buttons_h(rows);
    }
    h
}

fn buttons_h(rows: usize) -> f64 {
    rows as f64 * BUTTON_H + rows.saturating_sub(1) as f64 * BUTTON_GAP
}

/// Lay buttons of these widths left to right, starting a new row when one would pass `max_w`.
/// Gives each button's x and row number.
fn flow(widths: &[f64], max_w: f64) -> Vec<(f64, usize)> {
    let mut out = Vec::with_capacity(widths.len());
    let (mut x, mut row) = (0.0, 0);
    for &w in widths {
        if x > 0.0 && x + w > max_w {
            row += 1;
            x = 0.0;
        }
        out.push((x, row));
        x += w + BUTTON_GAP;
    }
    out
}

fn font_attrs(font: &NSFont) -> Retained<NSDictionary<NSString, AnyObject>> {
    let keys = unsafe { [NSFontAttributeName] };
    let font_obj: &AnyObject = font;
    NSDictionary::from_slices(&keys, &[font_obj])
}

/// Height `text` takes wrapped to `width`, in the regular system font of `size`
fn text_height(text: &str, size: f64, width: f64) -> f64 {
    let attrs = font_attrs(&NSFont::systemFontOfSize_weight(size, unsafe { NSFontWeightRegular }));
    let r = unsafe {
        NSString::from_str(text).boundingRectWithSize_options_attributes_context(
            NSSize::new(width, 1.0e6),
            NSStringDrawingOptions::UsesLineFragmentOrigin,
            Some(&attrs),
            None,
        )
    };
    r.size.height
}

fn line_height(size: f64) -> f64 {
    text_height("Xg", size, 1.0e6)
}

/// Lines `text` wraps onto in a row, at most `max`; none for empty text
fn lines_of(text: &str, max: usize) -> usize {
    if text.trim().is_empty() {
        return 0;
    }
    let n = (text_height(text, BODY_SIZE, TEXT_W - 2.0 * TEXT_INSET) / line_height(BODY_SIZE)).round() as usize;
    n.clamp(1, max)
}

fn body_lines(text: &str) -> usize {
    lines_of(text, BODY_LINES)
}

fn request_lines(text: &str) -> usize {
    lines_of(text, REQUEST_LINES)
}

/// Height of a block of `lines` lines of body text
fn block_h(lines: usize) -> f64 {
    (lines as f64 * line_height(BODY_SIZE)).ceil()
}

/// The text under the title: the body, or the waiting line of a permission row with no request yet
fn body_text(row: &Row) -> &str {
    if row.kind == RowKind::Permission && row.requests.is_empty() && row.body.trim().is_empty() {
        WAITING
    } else {
        &row.body
    }
}

fn button_w(title: &str) -> f64 {
    let attrs = font_attrs(&NSFont::systemFontOfSize_weight(11.0, unsafe { NSFontWeightMedium }));
    let size = unsafe { NSString::from_str(title).sizeWithAttributes(Some(&attrs)) };
    size.width.ceil() + BUTTON_PAD
}

/// A request's buttons, in order: Allow, Always Allow, Deny, Answer in Terminal
fn request_buttons(r: &RowRequest) -> Vec<(&'static str, CardAction)> {
    let mut b = vec![("Allow", CardAction::Allow)];
    if r.always {
        b.push(("Always Allow", CardAction::AlwaysAllow));
    }
    b.push(("Deny", CardAction::Deny));
    if r.in_terminal {
        b.push(("Answer in Terminal", CardAction::InTerminal));
    }
    b
}

struct PlacedButton {
    title: &'static str,
    action: CardAction,
    x: f64,
    y: f64,
    w: f64,
}

struct RequestPlan {
    text_y: f64,
    text_h: f64,
    lines: usize,
    buttons: Vec<PlacedButton>,
    /// The hairline above this request (all but the first)
    rule_y: Option<f64>,
}

/// Where everything in a row goes, in the row's coordinates (origin bottom left). Both
/// [`row_height`] and [`row_view`] read it, so they cannot disagree.
struct Plan {
    h: f64,
    head_y: f64,
    /// The body text: y, height, lines
    body: Option<(f64, f64, usize)>,
    /// The detail box's y, when expanded
    detail_y: Option<f64>,
    /// The reply field under the body, while replying (always at `PAD_Y`)
    reply_row: bool,
    requests: Vec<RequestPlan>,
}

fn plan(row: &Row, st: &RowState) -> Plan {
    let permission = row.kind == RowKind::Permission;
    if permission && !row.requests.is_empty() {
        return plan_permission(row);
    }
    // A session row, or a permission row still waiting for its request (one line, no controls)
    let expanded = !permission && st.expanded && !row.detail.is_empty();
    let lines = if expanded { 0 } else { body_lines(body_text(row)) };
    let body_h = if expanded { DETAIL_H } else { block_h(lines) };
    let reply_row = !permission && row.can_reply && st.replying;
    let h = session_height(body_h, reply_row);
    let head_y = h - PAD_Y - HEAD_H;
    let body_y = head_y - GAP - body_h;
    // The parts add up: what is left under the body (or line 1) is the reply field and the padding
    let bottom = if body_h > 0.0 { body_y } else { head_y };
    let under = if reply_row { GAP + BUTTON_H } else { 0.0 };
    debug_assert!((bottom - under - PAD_Y).abs() < 1e-6);
    Plan {
        h,
        head_y,
        body: (!expanded && lines > 0).then_some((body_y, body_h, lines)),
        detail_y: expanded.then_some(body_y),
        reply_row,
        requests: Vec::new(),
    }
}

fn plan_permission(row: &Row) -> Plan {
    struct Measured {
        lines: usize,
        text_h: f64,
        titles: Vec<(&'static str, CardAction, f64)>,
        flow: Vec<(f64, usize)>,
        rows: usize,
    }
    let measured: Vec<Measured> = row
        .requests
        .iter()
        .map(|r| {
            let lines = request_lines(&r.text).max(1);
            let titles: Vec<_> = request_buttons(r).into_iter().map(|(t, a)| (t, a, button_w(t))).collect();
            let widths: Vec<f64> = titles.iter().map(|t| t.2).collect();
            let flow = flow(&widths, TEXT_W);
            let rows = flow.last().map_or(0, |f| f.1 + 1);
            Measured { lines, text_h: block_h(lines), titles, flow, rows }
        })
        .collect();
    let sizes: Vec<(f64, usize)> = measured.iter().map(|m| (m.text_h, m.rows)).collect();
    let h = permission_height(&sizes);
    let head_y = h - PAD_Y - HEAD_H;
    let mut cursor = head_y;
    let mut requests = Vec::with_capacity(measured.len());
    for (i, m) in measured.into_iter().enumerate() {
        let mut rule_y = None;
        if i > 0 {
            cursor -= GAP + HAIRLINE;
            rule_y = Some(cursor);
        }
        cursor -= GAP;
        let text_y = cursor - m.text_h;
        cursor = text_y - GAP;
        let top = cursor;
        let buttons = m
            .titles
            .iter()
            .zip(&m.flow)
            .map(|(&(title, action, w), &(x, r))| PlacedButton {
                title,
                action,
                x: PAD_X + x,
                y: top - BUTTON_H - r as f64 * (BUTTON_H + BUTTON_GAP),
                w,
            })
            .collect();
        cursor -= buttons_h(m.rows);
        requests.push(RequestPlan { text_y, text_h: m.text_h, lines: m.lines, buttons, rule_y });
    }
    debug_assert!((cursor - PAD_Y).abs() < 1e-6);
    Plan { h, head_y, body: None, detail_y: None, reply_row: false, requests }
}

/// Height of the row's view for this content. Hovering never changes it.
pub fn row_height(row: &Row, st: &RowState) -> f64 {
    plan(row, st).h
}

// MARK: The view

/// Run `f` on the app after this AppKit callback returns: the app may rebuild the tray in answer,
/// which removes the very view that is calling
fn later(f: impl FnOnce(&mut super::App) + Send + 'static) {
    dispatch2::DispatchQueue::main().exec_async(move || {
        super::with_app(f);
    });
}

/// The parts of a row that hovering shows and hides. The row switches them itself, so hovering
/// never needs a rebuild (which would lose a reply being typed, the detail box's scroll and any
/// selection).
#[derive(Default)]
struct HoverParts {
    /// Shown only while hovered: ✕, chevron, "Reply"
    on: Vec<Retained<NSView>>,
    /// Hidden while hovered: the status mark where ✕ takes its place
    off: Vec<Retained<NSView>>,
    /// The title and its width at rest and while hovered (narrower to make room for "Reply")
    title: Option<(Retained<NSTextField>, f64, f64)>,
}

pub struct RowIvars {
    row_no: u64,
    hovered: Cell<bool>,
    parts: RefCell<HoverParts>,
    field: RefCell<Option<Retained<NSTextField>>>,
    /// The rounded background around the reply field; a click on it goes to the field
    pill: RefCell<Option<Retained<NSView>>>,
}

fn tracking_options(inside: bool) -> NSTrackingAreaOptions {
    let mut opts =
        NSTrackingAreaOptions::MouseEnteredAndExited | NSTrackingAreaOptions::ActiveAlways | NSTrackingAreaOptions::InVisibleRect;
    if inside {
        opts |= NSTrackingAreaOptions::AssumeInside;
    }
    opts
}

define_class!(
    /// One tray row. Shows its hover controls itself and reports the pointer coming and going,
    /// opens the session on a click on its background, and closes its reply field on Escape.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "WinterTrayRow"]
    #[ivars = RowIvars]
    pub struct RowView;

    unsafe impl NSObjectProtocol for RowView {}

    impl RowView {
        /// Clicks on the background and the plain text land on the row itself (so the first click
        /// in a tray that is not the key window counts, through `acceptsFirstMouse:`); buttons, the
        /// reply field and the detail box keep theirs.
        #[unsafe(method_id(hitTest:))]
        fn hit_test(&self, p: NSPoint) -> Option<Retained<NSView>> {
            self.hit(p)
        }

        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _e: Option<&NSEvent>) -> bool {
            true
        }

        #[unsafe(method(mouseEntered:))]
        fn mouse_entered(&self, _e: &NSEvent) {
            self.set_hover(true);
            let n = self.ivars().row_no;
            later(move |a| a.claude_row_hover(n, true));
        }

        #[unsafe(method(mouseExited:))]
        fn mouse_exited(&self, _e: &NSEvent) {
            self.set_hover(false);
            let n = self.ivars().row_no;
            later(move |a| a.claude_row_hover(n, false));
        }

        /// Taken so the matching mouse up comes here
        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, _e: &NSEvent) {}

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, e: &NSEvent) {
            if self.contains(self.convertPoint_fromView(e.locationInWindow(), None)) {
                let tag = CardAction::tag(self.ivars().row_no, CardAction::Open);
                later(move |a| a.claude_card(tag));
            }
        }

        /// A row (re)built while the pointer is elsewhere must not keep the hover look it was built
        /// with, and one built under the pointer shows it
        #[unsafe(method(viewDidMoveToWindow))]
        fn did_move_to_window(&self) {
            let _: () = unsafe { msg_send![super(self), viewDidMoveToWindow] };
            if self.window().is_none() {
                return;
            }
            self.check_pointer();
            // The tray lays itself out again after adding the row (panel size, scroll position):
            // look once more when that is done
            let Some(mtm) = MainThreadMarker::new() else { return };
            let me = dispatch2::MainThreadBound::new(self.retain(), mtm);
            dispatch2::DispatchQueue::main().exec_async(move || {
                if let Some(mtm) = MainThreadMarker::new() {
                    me.get(mtm).check_pointer();
                }
            });
        }

        /// Leaving the window: the reply field must not keep a delegate that is going away
        #[unsafe(method(viewWillMoveToWindow:))]
        fn will_move_to_window(&self, w: Option<&NSWindow>) {
            if w.is_none() {
                if let Some(f) = self.ivars().field.borrow().as_ref() {
                    unsafe { f.setDelegate(None) };
                }
            }
            let _: () = unsafe { msg_send![super(self), viewWillMoveToWindow: w] };
        }
    }

    unsafe impl NSControlTextEditingDelegate for RowView {
        /// Escape in the reply field closes it (the Reply action toggles replying)
        #[unsafe(method(control:textView:doCommandBySelector:))]
        fn do_command(&self, _control: &NSControl, _text_view: &NSTextView, command: Sel) -> Bool {
            if command == sel!(cancelOperation:) {
                let tag = CardAction::tag(self.ivars().row_no, CardAction::Reply);
                later(move |a| a.claude_card(tag));
                return Bool::YES;
            }
            Bool::NO
        }
    }

    unsafe impl NSTextFieldDelegate for RowView {}
);

impl RowView {
    fn new(row_no: u64, frame: NSRect, hovered: bool, mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(RowIvars {
            row_no,
            hovered: Cell::new(hovered),
            parts: RefCell::new(HoverParts::default()),
            field: RefCell::new(None),
            pill: RefCell::new(None),
        });
        let view: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: frame] };
        view.track(hovered);
        view
    }

    /// Replace the tracking area with one that knows whether the pointer is inside now, so a row
    /// that lands under a still pointer hears it leave
    fn track(&self, inside: bool) {
        for old in self.trackingAreas().iter() {
            self.removeTrackingArea(&old);
        }
        let owner: &AnyObject = self;
        let area = unsafe {
            NSTrackingArea::initWithRect_options_owner_userInfo(
                NSTrackingArea::alloc(),
                NSRect::ZERO,
                tracking_options(inside),
                Some(owner),
                None,
            )
        };
        self.addTrackingArea(&area);
    }

    /// Match the hover look and the tracking area to where the pointer really is; tell the app if
    /// that changed the hover
    fn check_pointer(&self) {
        let Some(w) = self.window() else { return };
        let inside = self.contains(self.convertPoint_fromView(w.mouseLocationOutsideOfEventStream(), None));
        self.track(inside);
        if inside != self.ivars().hovered.get() {
            self.set_hover(inside);
            let n = self.ivars().row_no;
            later(move |a| a.claude_row_hover(n, inside));
        }
    }

    fn hit(&self, p: NSPoint) -> Option<Retained<NSView>> {
        let hit: Option<Retained<NSView>> = unsafe { msg_send![super(self), hitTest: p] };
        let hit = hit?;
        let me: &NSView = self;
        // The reply field's rounded background: the click goes to the field
        if let (Some(pill), Some(field)) = (self.ivars().pill.borrow().as_ref(), self.ivars().field.borrow().as_ref()) {
            if std::ptr::eq(&*hit, &**pill) {
                return Some(Retained::into_super(Retained::into_super(field.clone())));
            }
        }
        let mut v = Some(hit.clone());
        while let Some(cur) = v {
            if std::ptr::eq(&*cur, me) {
                break;
            }
            let active = cur.isKindOfClass(NSButton::class())
                || cur.isKindOfClass(NSScrollView::class())
                || cur.downcast_ref::<NSTextField>().is_some_and(|f| f.isEditable());
            if active {
                return Some(hit);
            }
            v = unsafe { cur.superview() };
        }
        Some(Retained::into_super(self.retain()))
    }

    fn contains(&self, p: NSPoint) -> bool {
        let b = self.bounds();
        p.x >= 0.0 && p.y >= 0.0 && p.x < b.size.width && p.y < b.size.height
    }

    /// Show or hide the hover controls, and narrow the title for "Reply"
    fn set_hover(&self, on: bool) {
        self.ivars().hovered.set(on);
        let parts = self.ivars().parts.borrow();
        for v in &parts.on {
            v.setHidden(!on);
        }
        for v in &parts.off {
            v.setHidden(on);
        }
        if let Some((title, rest, hover)) = &parts.title {
            let mut f = title.frame();
            f.size.width = if on { *hover } else { *rest };
            title.setFrame(f);
        }
    }
}

fn color(c: [f64; 3], a: f64) -> Retained<NSColor> {
    NSColor::colorWithSRGBRed_green_blue_alpha(c[0], c[1], c[2], a)
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
}

/// Give `v` a layer with rounded corners, an optional fill and optionally the faint 1 px border
fn style_layer(v: &NSView, radius: f64, fill: Option<([f64; 3], f64)>, border: bool) {
    v.setWantsLayer(true);
    if let Some(l) = v.layer() {
        l.setCornerRadius(radius);
        if let Some((c, a)) = fill {
            l.setBackgroundColor(Some(&color(c, a).CGColor()));
        }
        if border {
            l.setBorderWidth(1.0);
            l.setBorderColor(Some(&color([1.0, 1.0, 1.0], 0.12).CGColor()));
        }
    }
}

/// The dark frosted card with a faint border that a row (and the limits numbers card) is drawn on
fn card(w: f64, h: f64, mtm: MainThreadMarker) -> Retained<NSVisualEffectView> {
    let fx = NSVisualEffectView::initWithFrame(NSVisualEffectView::alloc(mtm), rect(0.0, 0.0, w, h));
    fx.setMaterial(NSVisualEffectMaterial::HUDWindow);
    fx.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
    fx.setState(NSVisualEffectState::Active);
    style_layer(&fx, CORNER, None, true);
    if let Some(l) = fx.layer() {
        l.setMasksToBounds(true);
    }
    fx
}

fn label(text: &str, size: f64, weight: f64, c: [f64; 3], a: f64, mtm: MainThreadMarker) -> Retained<NSTextField> {
    let l = NSTextField::labelWithString(&NSString::from_str(text), mtm);
    l.setFont(Some(&NSFont::systemFontOfSize_weight(size, weight)));
    l.setTextColor(Some(&color(c, a)));
    l
}

/// Text wrapped onto at most `lines` lines, the last ending in "…"
fn wrapping_label(text: &str, lines: usize, c: [f64; 3], a: f64, mtm: MainThreadMarker) -> Retained<NSTextField> {
    let l = NSTextField::wrappingLabelWithString(&NSString::from_str(text), mtm);
    l.setFont(Some(&NSFont::systemFontOfSize_weight(BODY_SIZE, unsafe { NSFontWeightRegular })));
    l.setTextColor(Some(&color(c, a)));
    l.setMaximumNumberOfLines(lines as isize);
    // Wrap onto the allowed lines and end the last one with "…" (truncating-tail mode alone keeps
    // the text to a single line)
    l.setLineBreakMode(NSLineBreakMode::ByWordWrapping);
    if let Some(cell) = l.cell() {
        cell.setTruncatesLastVisibleLine(true);
    }
    l
}

fn attributed(text: &str, size: f64, weight: f64, c: [f64; 3], a: f64) -> Retained<NSAttributedString> {
    let font = NSFont::systemFontOfSize_weight(size, weight);
    let ink = color(c, a);
    let keys = unsafe { [NSFontAttributeName, NSForegroundColorAttributeName] };
    let font_obj: &AnyObject = &font;
    let ink_obj: &AnyObject = &ink;
    let attrs = NSDictionary::from_slices(&keys, &[font_obj, ink_obj]);
    unsafe { NSAttributedString::initWithString_attributes(NSAttributedString::alloc(), &NSString::from_str(text), Some(&attrs)) }
}

/// A borderless button sending `claudeCard:` with `tag`, `w` x `h`
#[allow(clippy::too_many_arguments)]
fn action_button(
    title: &str,
    size: f64,
    weight: f64,
    ink: ([f64; 3], f64),
    tag: isize,
    (w, h): (f64, f64),
    delegate: &Delegate,
    mtm: MainThreadMarker,
) -> Retained<NSButton> {
    let b = unsafe {
        NSButton::buttonWithTitle_target_action(&NSString::from_str(title), Some(delegate), Some(sel!(claudeCard:)), mtm)
    };
    b.setBordered(false);
    b.setTag(tag);
    b.setAttributedTitle(&attributed(title, size, weight, ink.0, ink.1));
    b.setFrame(rect(0.0, 0.0, w, h));
    b
}

/// A frosted pill button `h` tall. `primary` fills it with the kind's colour.
fn pill(title: &str, tag: isize, primary: Option<[f64; 3]>, h: f64, delegate: &Delegate, mtm: MainThreadMarker) -> Retained<NSButton> {
    let ink = if primary.is_some() { [0.1, 0.08, 0.06] } else { [0.92, 0.93, 0.95] };
    let b = action_button(title, 11.0, unsafe { NSFontWeightMedium }, (ink, 1.0), tag, (button_w(title), h), delegate, mtm);
    style_layer(&b, h / 2.0, Some(primary.map_or(([1.0, 1.0, 1.0], 0.1), |c| (c, 0.9))), false);
    b
}

/// A small glyph button (✕, chevron) in a `SLOT` square
fn glyph_button(glyph: &str, size: f64, tag: isize, delegate: &Delegate, mtm: MainThreadMarker) -> Retained<NSButton> {
    action_button(glyph, size, unsafe { NSFontWeightRegular }, ([0.9, 0.9, 0.92], 0.7), tag, (SLOT, SLOT), delegate, mtm)
}

/// The reply box. Return sends what is typed (to `claudeReply:` with `tag`); dictation works in it
/// like in any text field.
fn reply_field(tag: isize, placeholder: &str, delegate: &Delegate, mtm: MainThreadMarker) -> Retained<NSTextField> {
    let f = NSTextField::initWithFrame(NSTextField::alloc(mtm), rect(0.0, 0.0, 100.0, BUTTON_H));
    f.setTag(tag);
    f.setBezeled(false);
    f.setBordered(false);
    f.setDrawsBackground(false);
    f.setEditable(true);
    f.setSelectable(true);
    f.setFocusRingType(NSFocusRingType::None);
    f.setFont(Some(&NSFont::systemFontOfSize_weight(12.0, unsafe { NSFontWeightRegular })));
    f.setTextColor(Some(&color([1.0, 1.0, 1.0], 0.95)));
    f.setPlaceholderAttributedString(Some(&attributed(placeholder, 12.0, unsafe { NSFontWeightRegular }, [0.85, 0.87, 0.9], 0.45)));
    if let Some(cell) = f.cell() {
        cell.setScrollable(true);
        cell.setWraps(false);
        cell.setUsesSingleLineMode(true);
    }
    unsafe {
        f.setTarget(Some(delegate));
        f.setAction(Some(sel!(claudeReply:)));
    }
    f
}

/// The reply field of row `row_no` inside `view` (a row view, or the tray holding row views)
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

/// What is typed in row `row_no`'s reply field, if it has one open (for carrying it over a rebuild)
pub fn reply_text(view: &NSView, row_no: u64) -> Option<String> {
    find_reply_field(view, row_no).map(|f| f.stringValue().to_string())
}

/// Put `text` into row `row_no`'s reply field, if it has one open
pub fn set_reply_text(view: &NSView, row_no: u64, text: &str) {
    if let Some(f) = find_reply_field(view, row_no) {
        f.setStringValue(&NSString::from_str(text));
    }
}

/// Everything Claude said, in a small scrolling box, from the top; the rest is reached by scrolling
fn detail_box(text: &str, y: f64, mtm: MainThreadMarker) -> Retained<NSScrollView> {
    let scroll = NSTextView::scrollableTextView(mtm);
    scroll.setFrame(rect(PAD_X, y, TEXT_W, DETAIL_H));
    scroll.setDrawsBackground(false);
    scroll.setHasVerticalScroller(true);
    scroll.setAutohidesScrollers(true);
    style_layer(&scroll, 8.0, Some(([0.0, 0.0, 0.0], 0.18)), false);
    if let Some(doc) = scroll.documentView() {
        if let Ok(tv) = doc.downcast::<NSTextView>() {
            tv.setEditable(false);
            tv.setSelectable(true);
            tv.setDrawsBackground(false);
            tv.setTextContainerInset(NSSize::new(6.0, 6.0));
            tv.setString(&NSString::from_str(text));
            tv.setFont(Some(&NSFont::systemFontOfSize_weight(11.5, unsafe { NSFontWeightRegular })));
            tv.setTextColor(Some(&color([0.88, 0.9, 0.93], 0.88)));
            // Start at the top of the text (the document view is flipped: y 0 is its top)
            tv.scrollPoint(NSPoint::new(0.0, 0.0));
        }
    }
    scroll
}

/// Font size of each status mark, so they all look the same size (the clock glyph draws small)
fn mark_size(kind: RowKind) -> f64 {
    match kind {
        RowKind::Permission => 16.0,
        RowKind::Working => 13.0,
        _ => 12.0,
    }
}

/// Where the controls at the right end of a row's title line go
#[derive(Clone, Copy, Debug, PartialEq)]
struct TitleLine {
    /// Left edge of the "Awake" switch, which ends at the title's right limit
    awake_x: f64,
    /// Left edge of "Reply" (hover only), left of the switch
    reply_x: Option<f64>,
    /// Where the title ends at rest: before the switch only while it is on (and so always shown)
    rest_right: f64,
    /// Where the title ends while hovered: before the leftmost control
    hover_right: f64,
}

/// Lay out the title line's right end: `right` is the title's right limit, `awake_w` and
/// `reply_w` the controls' widths (`reply_w` is `None` when the row has no "Reply")
fn title_line(right: f64, awake_w: f64, reply_w: Option<f64>, awake_on: bool) -> TitleLine {
    const GAP: f64 = 6.0;
    let awake_x = right - awake_w;
    let reply_x = reply_w.map(|w| awake_x - GAP - w);
    TitleLine {
        awake_x,
        reply_x,
        rest_right: if awake_on { awake_x - GAP } else { right },
        hover_right: reply_x.unwrap_or(awake_x) - GAP,
    }
}

/// The row's view, exactly `TRAY_W` x [`row_height`]. `row_no` is the number row actions carry in
/// their tags; the reply field has the tag `row_no` so the tray can find it to focus it.
/// `st.hovered` is only the starting look: the row shows and hides its hover controls itself.
pub fn row_view(
    row: &Row,
    row_no: u64,
    st: &RowState,
    placeholder: &str,
    delegate: &Delegate,
    mtm: MainThreadMarker,
) -> Retained<NSView> {
    let p = plan(row, st);
    let view = RowView::new(row_no, rect(0.0, 0.0, TRAY_W, p.h), st.hovered, mtm);
    let permission = row.kind == RowKind::Permission;
    let accent = accent(row.kind);
    let mut parts = HoverParts::default();

    view.addSubview(&card(TRAY_W, p.h, mtm));

    // Line 1: the status mark (✕ in its place on hover), the title, and on hover "Reply" and the
    // chevron at the right
    let m = label(mark(row.kind), mark_size(row.kind), unsafe { NSFontWeightSemibold }, accent, 1.0, mtm);
    m.setAlignment(NSTextAlignment::Center);
    let mh = m.fittingSize().height.max(HEAD_H);
    m.setFrame(rect(PAD_X - 3.0, p.head_y + (HEAD_H - mh) / 2.0, SLOT, mh));
    view.addSubview(&m);
    if !permission && row.can_dismiss {
        let close = glyph_button("✕", 10.0, CardAction::tag(row_no, CardAction::Dismiss), delegate, mtm);
        close.setFrame(rect(PAD_X - 3.0, p.head_y, SLOT, SLOT));
        view.addSubview(&close);
        parts.on.push(Retained::into_super(Retained::into_super(close)));
        parts.off.push(Retained::into_super(Retained::into_super(m)));
    }
    let has_more = !permission && !row.detail.is_empty();
    let title_x = PAD_X + SLOT + 2.0;
    let title_right = if has_more { TRAY_W - PAD_X - SLOT - 2.0 } else { TRAY_W - PAD_X };
    // The "Awake" switch sits at the right end of the title line: always there (filled) while it
    // is on, else only on hover. "Reply" comes to its left on hover.
    let awake = pill(AWAKE_TITLE, CardAction::tag(row_no, CardAction::Awake), st.awake.then_some(AWAKE_FILL), HEAD_H, delegate, mtm);
    let reply = (!permission && row.can_reply && !st.replying)
        .then(|| pill("Reply", CardAction::tag(row_no, CardAction::Reply), None, HEAD_H, delegate, mtm));
    let line = title_line(title_right, awake.frame().size.width, reply.as_ref().map(|r| r.frame().size.width), st.awake);
    awake.setFrame(rect(line.awake_x, p.head_y, awake.frame().size.width, HEAD_H));
    awake.setToolTip(Some(&NSString::from_str(if st.awake {
        "The Mac stays awake while this session works, also with the lid closed when plugged in. Click to switch off."
    } else {
        "Keep the Mac awake while this session works (also with the lid closed when plugged in)"
    })));
    view.addSubview(&awake);
    if !st.awake {
        parts.on.push(Retained::into_super(Retained::into_super(awake)));
    }
    if let (Some(reply), Some(x)) = (reply, line.reply_x) {
        reply.setFrame(rect(x, p.head_y, reply.frame().size.width, HEAD_H));
        view.addSubview(&reply);
        parts.on.push(Retained::into_super(Retained::into_super(reply)));
    }
    let (rest_right, hover_right) = (line.rest_right, line.hover_right);
    let title = label(&row.title, 13.0, unsafe { NSFontWeightSemibold }, TITLE_INK.0, TITLE_INK.1, mtm);
    title.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
    title.setFrame(rect(title_x, p.head_y, rest_right - title_x, HEAD_H));
    view.addSubview(&title);
    parts.title = Some((title, rest_right - title_x, hover_right - title_x));
    if has_more {
        let glyph = if st.expanded { "⌃" } else { "⌄" };
        let chevron = glyph_button(glyph, 13.0, CardAction::tag(row_no, CardAction::Expand), delegate, mtm);
        chevron.setFrame(rect(TRAY_W - PAD_X - SLOT + 3.0, p.head_y, SLOT, SLOT));
        view.addSubview(&chevron);
        parts.on.push(Retained::into_super(Retained::into_super(chevron)));
    }

    // The body, or everything Claude said
    if let Some((y, h, lines)) = p.body {
        let body = wrapping_label(body_text(row), lines, BODY_INK.0, BODY_INK.1, mtm);
        body.setFrame(rect(PAD_X, y, TEXT_W, h));
        view.addSubview(&body);
    }
    if let Some(y) = p.detail_y {
        view.addSubview(&detail_box(&row.detail, y, mtm));
    }

    // Permission: each request's text with its buttons under it, a hairline between requests
    for (r, rp) in row.requests.iter().zip(&p.requests) {
        if let Some(y) = rp.rule_y {
            let rule = NSView::initWithFrame(NSView::alloc(mtm), rect(PAD_X, y, TEXT_W, HAIRLINE));
            style_layer(&rule, 0.0, Some(([1.0, 1.0, 1.0], 0.12)), false);
            view.addSubview(&rule);
        }
        let text = wrapping_label(&r.text, rp.lines, [0.9, 0.91, 0.94], 0.88, mtm);
        text.setFrame(rect(PAD_X, rp.text_y, TEXT_W, rp.text_h));
        view.addSubview(&text);
        for (i, b) in rp.buttons.iter().enumerate() {
            let primary = (i == 0).then_some(accent);
            let made = pill(b.title, CardAction::tag(r.id, b.action), primary, BUTTON_H, delegate, mtm);
            made.setFrame(rect(b.x, b.y, b.w, BUTTON_H));
            view.addSubview(&made);
        }
    }

    // While replying: the reply field under the body
    if p.reply_row {
        let back = NSView::initWithFrame(NSView::alloc(mtm), rect(PAD_X, PAD_Y, TEXT_W, BUTTON_H));
        style_layer(&back, BUTTON_H / 2.0, Some(([1.0, 1.0, 1.0], 0.08)), true);
        view.addSubview(&back);
        let field = reply_field(row_no as isize, placeholder, delegate, mtm);
        field.setFrame(rect(PAD_X + 10.0, PAD_Y + 3.0, TEXT_W - 20.0, BUTTON_H - 6.0));
        unsafe { field.setDelegate(Some(ProtocolObject::from_ref(&*view))) };
        view.addSubview(&field);
        *view.ivars().field.borrow_mut() = Some(field);
        *view.ivars().pill.borrow_mut() = Some(back);
    }

    *view.ivars().parts.borrow_mut() = parts;
    view.set_hover(st.hovered);
    Retained::into_super(view)
}

// MARK: The limits numbers card

/// One line of the numbers card: label, bar, percent, note
const LIMIT_LINE_H: f64 = HEAD_H;
const LIMIT_LINE_GAP: f64 = 4.0;
/// The footnote's line under them
const LIMIT_FOOT_H: f64 = 14.0;
const LIMIT_TEXT: f64 = 12.0;
const LIMIT_SMALL: f64 = 11.0;
const BAR_H: f64 = 6.0;
/// The least a bar shows once anything is used
const BAR_SLIVER: f64 = 3.0;
/// The longest note there is; its width is the note column's
const LONGEST_NOTE: &str = "resets in 23h 59m";

/// Height of the numbers card for `lines` lines and a footnote (or none)
fn limits_height(lines: usize, footnote: bool) -> f64 {
    let mut h = lines as f64 * LIMIT_LINE_H + lines.saturating_sub(1) as f64 * LIMIT_LINE_GAP;
    if footnote {
        h += LIMIT_FOOT_H + if lines > 0 { LIMIT_LINE_GAP } else { 0.0 };
    }
    PAD_Y + h + PAD_Y
}

/// Width of a bar's fill for `percent` of a bar `w` wide: a sliver at least, once anything is used
fn bar_fill(percent: f64, w: f64) -> f64 {
    if percent <= 0.0 {
        return 0.0;
    }
    (w * percent.min(100.0) / 100.0).max(BAR_SLIVER.min(w))
}

/// A level's colour: green, then amber from 75%, red from 90% (the Done, Permission and Failed rows)
pub fn level_accent(l: Level) -> [f64; 3] {
    accent(match l {
        Level::Ok => RowKind::Done,
        Level::Warm => RowKind::Permission,
        Level::Hot => RowKind::Failed,
    })
}

/// Width of `text` on one line in the system font, with the space a text field keeps on each side
fn field_w(text: &str, size: f64, weight: f64) -> f64 {
    let attrs = font_attrs(&NSFont::systemFontOfSize_weight(size, weight));
    let w = unsafe { NSString::from_str(text).sizeWithAttributes(Some(&attrs)) }.width;
    w.ceil() + 2.0 * TEXT_INSET
}

/// The limits numbers card's content, [`LIMITS_W`] wide and as high as it needs, on the same card as a
/// row: per running window its label, a thin bar, the percent and when it resets, in fixed columns
/// so the bars line up; under them the footnote, if there is one (alone when there are no lines).
pub fn limits_view(v: &limits::View, mtm: MainThreadMarker) -> Retained<NSView> {
    let h = limits_height(v.lines.len(), v.footnote.is_some());
    let view = NSView::initWithFrame(NSView::alloc(mtm), rect(0.0, 0.0, LIMITS_W, h));
    view.addSubview(&card(LIMITS_W, h, mtm));

    let (bold, regular) = unsafe { (NSFontWeightSemibold, NSFontWeightRegular) };
    // As wide as the widest label here ("Week" at least; a model's name can be longer)
    let label_w = v.lines.iter().map(|l| field_w(&l.label, LIMIT_TEXT, bold)).fold(field_w("Week", LIMIT_TEXT, bold), f64::max);
    let percent_w = field_w("100%", LIMIT_TEXT, regular);
    let note_w = field_w(LONGEST_NOTE, LIMIT_SMALL, regular);
    // The columns stand closer by the space a field keeps inside itself, so that what is drawn
    // is `GAP` apart
    let bar_x = PAD_X + label_w - TEXT_INSET + GAP;
    let note_x = LIMITS_W - PAD_X - note_w;
    let percent_x = note_x + 2.0 * TEXT_INSET - GAP - percent_w;
    let bar_w = percent_x + TEXT_INSET - GAP - bar_x;
    // A field in its column, centred on the line that starts at `y`
    let place = |f: &NSTextField, x: f64, w: f64, y: f64, line_h: f64| {
        let fh = f.fittingSize().height;
        f.setFrame(rect(x, y + (line_h - fh) / 2.0, w, fh));
        view.addSubview(f);
    };

    let mut y = h - PAD_Y;
    for line in &v.lines {
        y -= LIMIT_LINE_H;
        place(&label(&line.label, LIMIT_TEXT, bold, TITLE_INK.0, TITLE_INK.1, mtm), PAD_X, label_w, y, LIMIT_LINE_H);
        let track = NSView::initWithFrame(NSView::alloc(mtm), rect(bar_x, y + (LIMIT_LINE_H - BAR_H) / 2.0, bar_w, BAR_H));
        style_layer(&track, BAR_H / 2.0, Some(([1.0, 1.0, 1.0], 0.14)), false);
        if let Some(l) = track.layer() {
            l.setMasksToBounds(true);
        }
        let fill_w = bar_fill(line.percent, bar_w);
        if fill_w > 0.0 {
            let fill = NSView::initWithFrame(NSView::alloc(mtm), rect(0.0, 0.0, fill_w, BAR_H));
            style_layer(&fill, (BAR_H / 2.0).min(fill_w / 2.0), Some((level_accent(line.level), 1.0)), false);
            track.addSubview(&fill);
        }
        view.addSubview(&track);
        let percent = label(&format!("{:.0}%", line.percent), LIMIT_TEXT, regular, TITLE_INK.0, TITLE_INK.1, mtm);
        percent.setAlignment(NSTextAlignment::Right);
        place(&percent, percent_x, percent_w, y, LIMIT_LINE_H);
        place(&label(&line.note, LIMIT_SMALL, regular, BODY_INK.0, BODY_INK.1, mtm), note_x, note_w, y, LIMIT_LINE_H);
        y -= LIMIT_LINE_GAP;
    }
    if let Some(note) = &v.footnote {
        let foot = label(note, LIMIT_SMALL, regular, BODY_INK.0, BODY_INK.1, mtm);
        foot.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
        place(&foot, PAD_X, LIMITS_W - 2.0 * PAD_X, PAD_Y, LIMIT_FOOT_H);
    }
    view
}

#[cfg(test)]
mod tests {
    use super::*;
    use winter_claude::tray::RowRequest;

    #[test]
    fn the_awake_switch_ends_the_title_line_and_reply_sits_left_of_it() {
        // Off: the title runs to the limit at rest; on hover it stops before "Reply"
        let off = title_line(300.0, 50.0, Some(40.0), false);
        assert_eq!(off, TitleLine { awake_x: 250.0, reply_x: Some(204.0), rest_right: 300.0, hover_right: 198.0 });
        // On: the switch always shows, so the title stops before it at rest too, and the switch
        // stays where it is on hover
        let on = title_line(300.0, 50.0, Some(40.0), true);
        assert_eq!(on.awake_x, off.awake_x);
        assert_eq!(on.rest_right, 244.0);
        assert_eq!(on.hover_right, off.hover_right);
        // No "Reply": the title stops before the switch on hover
        assert_eq!(title_line(300.0, 50.0, None, false).hover_right, 244.0);
    }

    #[test]
    fn the_numbers_card_is_as_high_as_its_lines() {
        let two = limits_height(2, false);
        assert_eq!(two, PAD_Y + 2.0 * LIMIT_LINE_H + LIMIT_LINE_GAP + PAD_Y);
        assert_eq!(limits_height(1, false), PAD_Y + LIMIT_LINE_H + PAD_Y);
        // The footnote adds its line and a gap; alone, only its line
        assert_eq!(limits_height(2, true) - two, LIMIT_LINE_GAP + LIMIT_FOOT_H);
        assert_eq!(limits_height(0, true), PAD_Y + LIMIT_FOOT_H + PAD_Y);
    }

    #[test]
    fn a_bar_shows_a_sliver_once_anything_is_used() {
        assert_eq!(bar_fill(0.0, 60.0), 0.0);
        assert_eq!(bar_fill(0.4, 60.0), BAR_SLIVER);
        assert_eq!(bar_fill(50.0, 60.0), 30.0);
        assert_eq!(bar_fill(100.0, 60.0), 60.0);
        assert_eq!(bar_fill(140.0, 60.0), 60.0, "never past the track");
    }

    #[test]
    fn the_bar_takes_the_colour_of_its_level() {
        assert_eq!(level_accent(Level::Ok), accent(RowKind::Done));
        assert_eq!(level_accent(Level::Warm), accent(RowKind::Permission));
        assert_eq!(level_accent(Level::Hot), accent(RowKind::Failed));
    }

    fn row(kind: RowKind, body: &str, detail: &str, n: usize) -> Row {
        let permission = kind == RowKind::Permission;
        Row {
            session: "s1".into(),
            kind,
            title: "winter-is-coming-rs".into(),
            body: body.into(),
            detail: detail.into(),
            requests: (0..n)
                .map(|i| RowRequest {
                    id: 7 + i as u64,
                    text: format!("Claude wants to run:\n{}", "cargo test --workspace ".repeat(13)),
                    always: i == 0,
                    in_terminal: true,
                })
                .collect(),
            can_reply: !permission,
            can_dismiss: !permission,
            updated: 1.0,
        }
    }

    #[test]
    fn tracking_assumes_inside_only_when_the_pointer_is_inside() {
        assert!(tracking_options(true).contains(NSTrackingAreaOptions::AssumeInside));
        assert!(!tracking_options(false).contains(NSTrackingAreaOptions::AssumeInside));
        for inside in [true, false] {
            let o = tracking_options(inside);
            assert!(o.contains(NSTrackingAreaOptions::MouseEnteredAndExited | NSTrackingAreaOptions::ActiveAlways));
            assert!(o.contains(NSTrackingAreaOptions::InVisibleRect));
        }
    }

    #[test]
    fn flow_wraps_buttons_that_do_not_fit() {
        // 6 pt between buttons
        assert_eq!(flow(&[50.0, 50.0], 296.0), vec![(0.0, 0), (56.0, 0)]);
        assert_eq!(flow(&[150.0, 150.0, 40.0], 296.0), vec![(0.0, 0), (0.0, 1), (156.0, 1)]);
        assert!(flow(&[], 296.0).is_empty());
    }

    #[test]
    fn permission_height_grows_with_each_request() {
        let one = permission_height(&[(60.0, 1)]);
        let two = permission_height(&[(60.0, 1), (60.0, 1)]);
        // A second request adds its text, its buttons and a hairline with space around it
        assert!(two > one + 60.0 + BUTTON_H);
        // A second button row adds one button and the gap
        assert_eq!(permission_height(&[(60.0, 2)]) - one, BUTTON_H + BUTTON_GAP);
    }

    #[test]
    fn session_height_adds_the_reply_field() {
        assert_eq!(session_height(30.0, true) - session_height(30.0, false), GAP + BUTTON_H);
        assert_eq!(session_height(0.0, false), PAD_Y + HEAD_H + PAD_Y);
    }

    #[test]
    fn permission_row_with_two_requests_is_taller() {
        let one = row_height(&row(RowKind::Permission, "", "", 1), &RowState::default());
        let two = row_height(&row(RowKind::Permission, "", "", 2), &RowState::default());
        assert!(two > one * 1.6, "{one} {two}");
    }

    #[test]
    fn permission_row_without_requests_shows_one_waiting_line() {
        let r = row(RowKind::Permission, "", "", 0);
        let h = row_height(&r, &RowState::default());
        assert_eq!(body_text(&r), WAITING);
        assert_eq!(h, session_height(block_h(1), false));
        assert!(h > PAD_Y + HEAD_H + PAD_Y);
        // No buttons, no hover controls: hovering changes nothing
        assert_eq!(h, row_height(&r, &RowState { hovered: true, expanded: true, replying: true, awake: true }));
    }

    #[test]
    fn hover_never_changes_the_height() {
        for kind in [RowKind::Permission, RowKind::Question, RowKind::Failed, RowKind::Done, RowKind::Working] {
            let r = row(kind, "All tests pass.", "Long detail\n".repeat(20).as_str(), 1);
            for (expanded, replying) in [(false, false), (true, false), (false, true), (true, true)] {
                let off = RowState { expanded, replying, awake: false, hovered: false };
                let on = RowState { hovered: true, ..off };
                assert_eq!(row_height(&r, &off), row_height(&r, &on), "{kind:?}");
            }
        }
    }

    #[test]
    fn a_row_that_can_reply_keeps_no_empty_strip() {
        let r = row(RowKind::Done, "All tests pass.", "", 0);
        let mut silent = r.clone();
        silent.can_reply = false;
        let off = RowState::default();
        assert_eq!(row_height(&r, &off), row_height(&silent, &off));
        assert_eq!(row_height(&r, &RowState { hovered: true, ..off }), row_height(&silent, &off));
    }

    #[test]
    fn replying_adds_the_reply_field_under_the_body() {
        let r = row(RowKind::Done, "All tests pass.", "", 0);
        let off = RowState::default();
        assert_eq!(row_height(&r, &RowState { replying: true, ..off }) - row_height(&r, &off), GAP + BUTTON_H);
        // No reply field on a row that cannot reply
        let mut silent = r.clone();
        silent.can_reply = false;
        assert_eq!(row_height(&silent, &RowState { replying: true, ..off }), row_height(&silent, &off));
    }

    #[test]
    fn expanded_swaps_the_body_for_the_detail_box() {
        let r = row(RowKind::Done, "All tests pass.", "Everything Claude said", 0);
        let closed = row_height(&r, &RowState::default());
        let open = row_height(&r, &RowState { expanded: true, ..RowState::default() });
        let body = body_lines(&r.body) as f64 * line_height(BODY_SIZE);
        assert!((open - closed - (DETAIL_H - body.ceil())).abs() < 1.5, "{closed} {open}");
        // Nothing to expand: no detail box
        let plain = row(RowKind::Done, "All tests pass.", "", 0);
        assert_eq!(row_height(&plain, &RowState::default()), row_height(&plain, &RowState { expanded: true, ..RowState::default() }));
    }

    #[test]
    fn body_keeps_to_two_lines_and_requests_to_four() {
        let short = row_height(&row(RowKind::Done, "ok", "", 0), &RowState::default());
        let long = row_height(&row(RowKind::Done, &"word ".repeat(80), "", 0), &RowState::default());
        let lh = line_height(BODY_SIZE);
        assert!((long - short - lh).abs() < 1.5, "{short} {long} {lh}");
        assert_eq!(body_lines(""), 0);
        assert_eq!(request_lines(&"cargo test ".repeat(60)), 4);
    }
}
