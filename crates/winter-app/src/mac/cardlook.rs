//! The look of the Claude cards: small, calm and quiet. A dark frosted card, a coloured dot and
//! label for the event (the same colours as the status lights), the title, one or two lines of
//! text, a dim line of context, and plain pill buttons or a reply box. Nothing moves.

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{sel, AllocAnyThread, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSButton, NSColor, NSFocusRingType, NSTextView, NSFont, NSFontAttributeName, NSFontWeightMedium, NSFontWeightRegular,
    NSFontWeightSemibold, NSForegroundColorAttributeName, NSLineBreakMode, NSTextField, NSView, NSVisualEffectBlendingMode,
    NSVisualEffectMaterial, NSVisualEffectState, NSVisualEffectView,
};
use objc2_foundation::{NSAttributedString, NSDictionary, NSPoint, NSRect, NSSize, NSString};
use winter_claude::present::CardText;

use super::delegate::Delegate;

/// What a card is about. It picks the colour and the label.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardKind {
    /// A permission request waits for Allow or Deny
    Permission,
    /// Claude asked a question or waits for the next prompt
    Question,
    Done,
    Error,
}

impl CardKind {
    /// The event colour, close to the status lights
    pub fn accent(self) -> [f64; 3] {
        match self {
            CardKind::Permission => [0.95, 0.66, 0.3],
            CardKind::Question => [0.45, 0.68, 0.95],
            CardKind::Done => [0.5, 0.8, 0.5],
            CardKind::Error => [0.9, 0.4, 0.35],
        }
    }

    fn label(self) -> &'static str {
        match self {
            CardKind::Permission => "Needs your OK",
            CardKind::Question => "Question for you",
            CardKind::Done => "Done",
            CardKind::Error => "Stopped on an error",
        }
    }
}

const CORNER: f64 = 12.0;
const PAD: f64 = 14.0;
pub const BUTTON_H: f64 = 22.0;
const BUTTON_Y: f64 = 12.0;
/// Height of the dim context line
const CONTEXT_H: f64 = 15.0;
/// Height of the scrolling box with everything Claude said
pub const DETAIL_H: f64 = 150.0;

fn color(c: [f64; 3], a: f64) -> Retained<NSColor> {
    NSColor::colorWithSRGBRed_green_blue_alpha(c[0], c[1], c[2], a)
}

fn label(text: &str, size: f64, weight: f64, c: [f64; 3], a: f64, mtm: MainThreadMarker) -> Retained<NSTextField> {
    let l = NSTextField::labelWithString(&NSString::from_str(text), mtm);
    l.setFont(Some(&NSFont::systemFontOfSize_weight(size, weight)));
    l.setTextColor(Some(&color(c, a)));
    l
}

/// A frosted pill button. `primary` fills it with the event colour.
pub fn button(
    title: &str,
    tag: isize,
    primary: Option<[f64; 3]>,
    delegate: &Delegate,
    mtm: MainThreadMarker,
) -> Retained<NSButton> {
    let b = unsafe {
        NSButton::buttonWithTitle_target_action(&NSString::from_str(title), Some(delegate), Some(sel!(claudeCard:)), mtm)
    };
    b.setBordered(false);
    b.setTag(tag);
    let font = NSFont::systemFontOfSize_weight(11.0, unsafe { NSFontWeightMedium });
    let ink = if primary.is_some() { color([0.1, 0.08, 0.06], 1.0) } else { color([0.92, 0.93, 0.95], 1.0) };
    let keys = unsafe { [NSFontAttributeName, NSForegroundColorAttributeName] };
    let font_obj: &AnyObject = &font;
    let ink_obj: &AnyObject = &ink;
    let attrs = NSDictionary::from_slices(&keys, &[font_obj, ink_obj]);
    let text =
        unsafe { NSAttributedString::initWithString_attributes(NSAttributedString::alloc(), &NSString::from_str(title), Some(&attrs)) };
    b.setAttributedTitle(&text);
    b.sizeToFit();
    let w = b.frame().size.width + 18.0;
    b.setFrame(NSRect::new(NSPoint::new(0.0, BUTTON_Y), NSSize::new(w, BUTTON_H)));
    b.setWantsLayer(true);
    if let Some(l) = b.layer() {
        l.setCornerRadius(BUTTON_H / 2.0);
        match primary {
            Some(c) => l.setBackgroundColor(Some(&color(c, 0.9).CGColor())),
            None => l.setBackgroundColor(Some(&color([1.0, 1.0, 1.0], 0.1).CGColor())),
        }
    }
    b
}

fn attributed(text: &str, size: f64, c: [f64; 3], a: f64) -> Retained<NSAttributedString> {
    let font = NSFont::systemFontOfSize_weight(size, unsafe { NSFontWeightRegular });
    let ink = color(c, a);
    let keys = unsafe { [NSFontAttributeName, NSForegroundColorAttributeName] };
    let font_obj: &AnyObject = &font;
    let ink_obj: &AnyObject = &ink;
    let attrs = NSDictionary::from_slices(&keys, &[font_obj, ink_obj]);
    unsafe { NSAttributedString::initWithString_attributes(NSAttributedString::alloc(), &NSString::from_str(text), Some(&attrs)) }
}

/// The reply box along the bottom of a session card. Return sends what is typed (to `claudeReply:`);
/// dictation works in it like in any text field.
pub fn reply_field(tag: isize, placeholder: &str, delegate: &Delegate, mtm: MainThreadMarker) -> Retained<NSTextField> {
    let f = NSTextField::initWithFrame(NSTextField::alloc(mtm), NSRect::new(NSPoint::new(0.0, BUTTON_Y), NSSize::new(100.0, BUTTON_H)));
    f.setTag(tag);
    f.setBezeled(false);
    f.setBordered(false);
    f.setDrawsBackground(false);
    f.setEditable(true);
    f.setSelectable(true);
    f.setFocusRingType(NSFocusRingType::None);
    f.setFont(Some(&NSFont::systemFontOfSize_weight(12.0, unsafe { NSFontWeightRegular })));
    f.setTextColor(Some(&color([1.0, 1.0, 1.0], 0.95)));
    f.setPlaceholderAttributedString(Some(&attributed(placeholder, 12.0, [0.85, 0.87, 0.9], 0.45)));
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

/// A small × in the top right corner that closes the card
pub fn close_button(tag: isize, delegate: &Delegate, mtm: MainThreadMarker) -> Retained<NSButton> {
    let b = unsafe {
        NSButton::buttonWithTitle_target_action(&NSString::from_str("✕"), Some(delegate), Some(sel!(claudeCard:)), mtm)
    };
    b.setBordered(false);
    b.setTag(tag);
    b.setAttributedTitle(&attributed("✕", 10.0, [0.9, 0.9, 0.92], 0.55));
    b.setFrame(NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(18.0, 18.0)));
    b
}

/// Make the card's content view, `w` x `h`. `buttons` are already made by [`button`]; they go left
/// to right along the bottom, and `right` (Open) goes on the right edge.
#[allow(clippy::too_many_arguments)]
pub fn card_view(
    kind: CardKind,
    text: &CardText,
    w: f64,
    h: f64,
    body_lines: isize,
    buttons: &[Retained<NSButton>],
    right: &Retained<NSButton>,
    reply: Option<&Retained<NSTextField>>,
    close: Option<&Retained<NSButton>>,
    mtm: MainThreadMarker,
) -> Retained<NSView> {
    let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(w, h));
    let fx = NSVisualEffectView::initWithFrame(NSVisualEffectView::alloc(mtm), frame);
    fx.setMaterial(NSVisualEffectMaterial::HUDWindow);
    fx.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
    fx.setState(NSVisualEffectState::Active);
    fx.setWantsLayer(true);
    if let Some(l) = fx.layer() {
        l.setCornerRadius(CORNER);
        l.setMasksToBounds(true);
        l.setBorderWidth(1.0);
        l.setBorderColor(Some(&color([1.0, 1.0, 1.0], 0.12).CGColor()));
    }
    let accent = kind.accent();
    let tw = w - 2.0 * PAD;

    // A small dot in the event colour, then the label
    let dot = NSView::initWithFrame(NSView::alloc(mtm), NSRect::new(NSPoint::new(PAD, h - 24.0), NSSize::new(7.0, 7.0)));
    dot.setWantsLayer(true);
    if let Some(l) = dot.layer() {
        l.setBackgroundColor(Some(&color(accent, 1.0).CGColor()));
        l.setCornerRadius(3.5);
    }
    fx.addSubview(&dot);
    let kind_label = label(kind.label(), 10.0, unsafe { NSFontWeightSemibold }, accent, 0.95, mtm);
    kind_label.setFrame(NSRect::new(NSPoint::new(PAD + 13.0, h - 27.0), NSSize::new(tw - 13.0, 14.0)));
    fx.addSubview(&kind_label);

    let title = label(&text.title, 13.0, unsafe { NSFontWeightSemibold }, [1.0, 1.0, 1.0], 0.95, mtm);
    title.setLineBreakMode(NSLineBreakMode::ByTruncatingMiddle);
    title.setFrame(NSRect::new(NSPoint::new(PAD, h - 46.0), NSSize::new(tw, 18.0)));
    fx.addSubview(&title);

    let body = NSTextField::wrappingLabelWithString(&NSString::from_str(&text.body), mtm);
    body.setFont(Some(&NSFont::systemFontOfSize_weight(12.0, unsafe { NSFontWeightRegular })));
    body.setTextColor(Some(&color([0.85, 0.87, 0.9], 0.8)));
    body.setMaximumNumberOfLines(body_lines);
    // Wrap onto the allowed lines and end the last one with "…" (truncating-tail mode alone keeps
    // the text to a single line)
    body.setLineBreakMode(NSLineBreakMode::ByWordWrapping);
    if let Some(cell) = body.cell() {
        cell.setTruncatesLastVisibleLine(true);
    }
    let mut body_y = BUTTON_Y + BUTTON_H + 8.0;
    if !text.detail.is_empty() {
        // Everything Claude said, in a small scrolling box, shown from the end (where it asks)
        let scroll = NSTextView::scrollableTextView(mtm);
        scroll.setFrame(NSRect::new(NSPoint::new(PAD, body_y), NSSize::new(tw, DETAIL_H)));
        scroll.setDrawsBackground(false);
        scroll.setHasVerticalScroller(true);
        scroll.setAutohidesScrollers(true);
        scroll.setWantsLayer(true);
        if let Some(l) = scroll.layer() {
            l.setCornerRadius(8.0);
            l.setBackgroundColor(Some(&color([0.0, 0.0, 0.0], 0.18).CGColor()));
        }
        if let Some(doc) = scroll.documentView() {
            if let Ok(tv) = doc.downcast::<NSTextView>() {
                tv.setEditable(false);
                tv.setSelectable(true);
                tv.setDrawsBackground(false);
                tv.setTextContainerInset(NSSize::new(6.0, 6.0));
                tv.setString(&NSString::from_str(&text.detail));
                tv.setFont(Some(&NSFont::systemFontOfSize_weight(11.5, unsafe { NSFontWeightRegular })));
                tv.setTextColor(Some(&color([0.88, 0.9, 0.93], 0.88)));
                {
                    use objc2_app_kit::NSStandardKeyBindingResponding;
                    unsafe { tv.scrollToEndOfDocument(None) };
                }
            }
        }
        fx.addSubview(&scroll);
        body_y += DETAIL_H + 6.0;
    } else if !text.context.is_empty() {
        let ctx = label(&text.context, 11.0, unsafe { NSFontWeightRegular }, [0.85, 0.87, 0.9], 0.5, mtm);
        ctx.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
        ctx.setFrame(NSRect::new(NSPoint::new(PAD, body_y), NSSize::new(tw, CONTEXT_H)));
        fx.addSubview(&ctx);
        body_y += CONTEXT_H + 2.0;
    }
    body.setFrame(NSRect::new(NSPoint::new(PAD, body_y), NSSize::new(tw, h - 48.0 - body_y)));
    fx.addSubview(&body);

    if let Some(c) = close {
        c.setFrame(NSRect::new(NSPoint::new(w - PAD - 12.0, h - 29.0), NSSize::new(18.0, 18.0)));
        fx.addSubview(c);
    }

    let mut x = PAD;
    for b in buttons {
        let f = b.frame();
        b.setFrame(NSRect::new(NSPoint::new(x, BUTTON_Y), f.size));
        x += f.size.width + 6.0;
        fx.addSubview(b);
    }
    let f = right.frame();
    right.setFrame(NSRect::new(NSPoint::new(w - PAD - f.size.width, BUTTON_Y), f.size));
    fx.addSubview(right);

    // The reply box fills the bottom row up to Open, on a faint rounded field
    if let Some(r) = reply {
        let x0 = x;
        let fw = w - PAD - f.size.width - 6.0 - x0;
        let back = NSView::initWithFrame(NSView::alloc(mtm), NSRect::new(NSPoint::new(x0, BUTTON_Y), NSSize::new(fw, BUTTON_H)));
        back.setWantsLayer(true);
        if let Some(l) = back.layer() {
            l.setCornerRadius(BUTTON_H / 2.0);
            l.setBackgroundColor(Some(&color([1.0, 1.0, 1.0], 0.08).CGColor()));
            l.setBorderWidth(1.0);
            l.setBorderColor(Some(&color([1.0, 1.0, 1.0], 0.12).CGColor()));
        }
        fx.addSubview(&back);
        r.setFrame(NSRect::new(NSPoint::new(x0 + 10.0, BUTTON_Y + 3.0), NSSize::new(fw - 20.0, BUTTON_H - 6.0)));
        fx.addSubview(r);
    }

    Retained::into_super(fx)
}
