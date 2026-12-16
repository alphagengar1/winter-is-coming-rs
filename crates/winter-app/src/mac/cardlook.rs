//! The winter look of the Claude cards: a night-sky frosted card with a strand of lights along the
//! top in the colour of the event, the snowman with a speech bubble, falling-snow specks, a snow
//! drift along the bottom and frosted pill buttons. The colours match the status lights (see
//! `winter_festive::StatusGlow`), so a card and the strand above it tell the same story.

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{sel, AllocAnyThread, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSBitmapImageRep, NSButton, NSColor, NSDeviceRGBColorSpace, NSFont, NSFontAttributeName, NSFontWeightBold,
    NSFontWeightMedium, NSFontWeightSemibold, NSForegroundColorAttributeName, NSImage, NSImageScaling, NSImageView,
    NSLineBreakMode, NSTextField, NSView, NSVisualEffectBlendingMode, NSVisualEffectMaterial, NSVisualEffectState,
    NSVisualEffectView,
};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_core_graphics::CGColor;
use objc2_foundation::{NSArray, NSAttributedString, NSDictionary, NSNumber, NSPoint, NSRect, NSSize, NSString};
use objc2_quartz_core::{CABasicAnimation, CAGradientLayer, CALayer, CAMediaTiming};
use winter_claude::present::CardText;
use winter_festive::art::{self, BubbleMark};
use winter_festive::raster::Canvas;

use super::delegate::Delegate;

/// What a card is about. It picks the colour, the label and the snowman's bubble.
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
    /// The event colour, the same as the status lights
    pub fn accent(self) -> [f64; 3] {
        match self {
            CardKind::Permission => [1.0, 0.66, 0.18],
            CardKind::Question => [0.38, 0.68, 1.0],
            CardKind::Done => [0.36, 0.95, 0.5],
            CardKind::Error => [1.0, 0.36, 0.3],
        }
    }

    fn label(self) -> &'static str {
        match self {
            CardKind::Permission => "NEEDS YOUR OK",
            CardKind::Question => "WAITING FOR YOU",
            CardKind::Done => "ALL DONE",
            CardKind::Error => "STOPPED ON AN ERROR",
        }
    }

    fn bubble(self) -> BubbleMark {
        match self {
            CardKind::Permission | CardKind::Question => BubbleMark::Alert,
            CardKind::Done => BubbleMark::Done,
            CardKind::Error => BubbleMark::Error,
        }
    }

    /// Colour of bulb `i` on the card's strand: a finished session gets the happy green and gold
    fn bulb(self, i: usize) -> [f64; 3] {
        const HAPPY: [[f64; 3]; 4] = [[0.3, 1.0, 0.42], [1.0, 0.82, 0.25], [0.5, 1.0, 0.78], [1.0, 0.9, 0.4]];
        match self {
            CardKind::Done => HAPPY[i % HAPPY.len()],
            k => k.accent(),
        }
    }

    /// Seconds for one bulb pulse
    fn pulse(self) -> f64 {
        match self {
            CardKind::Permission => 0.65,
            CardKind::Question => 1.2,
            CardKind::Done => 0.45,
            CardKind::Error => 0.4,
        }
    }
}

/// Night-sky colours, top and bottom
const SKY_TOP: [f64; 3] = [0.07, 0.12, 0.25];
const SKY_BOTTOM: [f64; 3] = [0.12, 0.2, 0.36];
const ICE_TEXT: [f64; 3] = [0.8, 0.88, 0.97];
const CORNER: f64 = 16.0;
const PAD: f64 = 14.0;
/// Left edge of the text column (the snowman stands left of it)
const TEXT_X: f64 = 66.0;
pub const BUTTON_H: f64 = 24.0;
const BUTTON_Y: f64 = 12.0;

fn color(c: [f64; 3], a: f64) -> Retained<NSColor> {
    NSColor::colorWithSRGBRed_green_blue_alpha(c[0], c[1], c[2], a)
}

/// A CGColor as an object for an NSArray (CF types are toll-free bridged)
fn cf_obj(c: &CGColor) -> &AnyObject {
    unsafe { &*(c as *const CGColor as *const AnyObject) }
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> CGRect {
    CGRect::new(CGPoint::new(x, y), CGSize::new(w, h))
}

fn layer(frame: CGRect, fill: [f64; 3], alpha: f64, radius: f64) -> Retained<CALayer> {
    let l = CALayer::new();
    l.setFrame(frame);
    l.setBackgroundColor(Some(&color(fill, alpha).CGColor()));
    l.setCornerRadius(radius);
    l
}

/// An NSImage from a premultiplied canvas (2 px per point)
fn image(c: &Canvas) -> Option<Retained<NSImage>> {
    let (w, h) = (c.pixel_width() as isize, c.pixel_height() as isize);
    let rep = unsafe {
        NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
            NSBitmapImageRep::alloc(),
            std::ptr::null_mut(),
            w,
            h,
            8,
            4,
            true,
            false,
            NSDeviceRGBColorSpace,
            w * 4,
            32,
        )
    }?;
    let data = c.to_rgba8();
    let dst = rep.bitmapData();
    if dst.is_null() {
        return None;
    }
    // Both are premultiplied RGBA8 with row 0 at the top
    unsafe { std::ptr::copy_nonoverlapping(data.as_ptr(), dst, data.len()) };
    let size = NSSize::new(w as f64 / 2.0, h as f64 / 2.0);
    rep.setSize(size);
    let img = NSImage::initWithSize(NSImage::alloc(), size);
    img.addRepresentation(&rep);
    Some(img)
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
    let font = NSFont::systemFontOfSize_weight(11.5, unsafe { NSFontWeightSemibold });
    let ink = if primary.is_some() { color([0.05, 0.09, 0.18], 1.0) } else { color([0.93, 0.97, 1.0], 1.0) };
    let keys = unsafe { [NSFontAttributeName, NSForegroundColorAttributeName] };
    let font_obj: &AnyObject = &font;
    let ink_obj: &AnyObject = &ink;
    let attrs = NSDictionary::from_slices(&keys, &[font_obj, ink_obj]);
    let text =
        unsafe { NSAttributedString::initWithString_attributes(NSAttributedString::alloc(), &NSString::from_str(title), Some(&attrs)) };
    b.setAttributedTitle(&text);
    b.sizeToFit();
    let w = b.frame().size.width + 22.0;
    b.setFrame(NSRect::new(NSPoint::new(0.0, BUTTON_Y), NSSize::new(w, BUTTON_H)));
    b.setWantsLayer(true);
    if let Some(l) = b.layer() {
        l.setCornerRadius(BUTTON_H / 2.0);
        match primary {
            Some(c) => {
                l.setBackgroundColor(Some(&color(c, 0.95).CGColor()));
                l.setShadowColor(Some(&color(c, 1.0).CGColor()));
                l.setShadowOpacity(0.7);
                l.setShadowRadius(6.0);
                l.setShadowOffset(CGSize::new(0.0, 0.0));
                l.setMasksToBounds(false);
            }
            None => {
                l.setBackgroundColor(Some(&color([1.0, 1.0, 1.0], 0.1).CGColor()));
                l.setBorderColor(Some(&color([0.85, 0.93, 1.0], 0.35).CGColor()));
                l.setBorderWidth(1.0);
            }
        }
    }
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
    mtm: MainThreadMarker,
) -> Retained<NSView> {
    let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(w, h));
    let fx = NSVisualEffectView::initWithFrame(NSVisualEffectView::alloc(mtm), frame);
    fx.setMaterial(NSVisualEffectMaterial::HUDWindow);
    fx.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
    fx.setState(NSVisualEffectState::Active);
    fx.setWantsLayer(true);
    let accent = kind.accent();

    if let Some(l) = fx.layer() {
        l.setCornerRadius(CORNER);
        l.setMasksToBounds(true);
        l.setBorderWidth(1.0);
        l.setBorderColor(Some(&color([0.78, 0.9, 1.0], 0.3).CGColor()));
    }
    // The decoration goes on its own layer-backed view under the text, so the frosted glass
    // view keeps its own layer to itself
    let deco = NSView::initWithFrame(NSView::alloc(mtm), frame);
    deco.setWantsLayer(true);
    fx.addSubview(&deco);
    if let Some(root) = deco.layer() {

        // Night sky over the frosted glass
        let sky = CAGradientLayer::new();
        sky.setFrame(rect(0.0, 0.0, w, h));
        let top = color(SKY_TOP, 0.9).CGColor();
        let bottom = color(SKY_BOTTOM, 0.86).CGColor();
        let stops: [&AnyObject; 2] = [cf_obj(&top), cf_obj(&bottom)];
        unsafe { sky.setColors(Some(&NSArray::from_slice(&stops))) };
        sky.setStartPoint(CGPoint::new(0.5, 1.0));
        sky.setEndPoint(CGPoint::new(0.5, 0.0));
        root.addSublayer(&sky);

        // A faint wash of the event colour from the top
        let wash = CAGradientLayer::new();
        wash.setFrame(rect(0.0, h * 0.45, w, h * 0.55));
        let a = color(accent, 0.16).CGColor();
        let b = color(accent, 0.0).CGColor();
        let stops: [&AnyObject; 2] = [cf_obj(&a), cf_obj(&b)];
        unsafe { wash.setColors(Some(&NSArray::from_slice(&stops))) };
        wash.setStartPoint(CGPoint::new(0.5, 1.0));
        wash.setEndPoint(CGPoint::new(0.5, 0.0));
        root.addSublayer(&wash);

        // Snow specks, the same every time
        let mut seed = 0x9e37_79b9_u32;
        let mut rnd = || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed as f64 / u32::MAX as f64
        };
        for _ in 0..22 {
            let (x, y, r) = (rnd() * w, 30.0 + rnd() * (h - 46.0), 0.8 + rnd() * 1.4);
            root.addSublayer(&layer(rect(x, y, r * 2.0, r * 2.0), [1.0, 1.0, 1.0], 0.12 + rnd() * 0.25, r));
        }

        // A soft snow drift along the bottom
        let mut x = -20.0;
        while x < w + 20.0 {
            let r = 16.0 + rnd() * 14.0;
            root.addSublayer(&layer(rect(x - r, -r * 1.25, r * 2.0, r * 2.0), [0.92, 0.96, 1.0], 0.1, r));
            x += r * 1.3;
        }

        strand(&root, kind, w, h);
    }

    // The snowman with a bubble, standing on the drift
    if let Some(img) = image(&art::snowman()) {
        let v = NSImageView::imageViewWithImage(&img, mtm);
        v.setImageScaling(NSImageScaling::ScaleProportionallyUpOrDown);
        let (sw, sh) = (34.0, 54.4);
        v.setFrame(NSRect::new(NSPoint::new(PAD + 2.0, (h - sh) / 2.0 - 6.0), NSSize::new(sw, sh)));
        fx.addSubview(&v);
        if let Some(bub) = image(&art::bubble(kind.bubble())) {
            let bv = NSImageView::imageViewWithImage(&bub, mtm);
            bv.setFrame(NSRect::new(NSPoint::new(PAD + sw - 6.0, (h - sh) / 2.0 - 6.0 + sh - 10.0), NSSize::new(18.0, 18.0)));
            fx.addSubview(&bv);
        }
    }

    let tw = w - TEXT_X - PAD;
    let kind_label = label(kind.label(), 10.0, unsafe { NSFontWeightBold }, accent, 1.0, mtm);
    kind_label.setFrame(NSRect::new(NSPoint::new(TEXT_X, h - 36.0), NSSize::new(tw, 14.0)));
    fx.addSubview(&kind_label);

    let title = label(&text.title, 13.5, unsafe { NSFontWeightSemibold }, [1.0, 1.0, 1.0], 0.97, mtm);
    title.setLineBreakMode(NSLineBreakMode::ByTruncatingMiddle);
    title.setFrame(NSRect::new(NSPoint::new(TEXT_X, h - 55.0), NSSize::new(tw, 18.0)));
    fx.addSubview(&title);

    let body = NSTextField::wrappingLabelWithString(&NSString::from_str(&text.body), mtm);
    body.setFont(Some(&NSFont::systemFontOfSize_weight(12.0, unsafe { NSFontWeightMedium })));
    body.setTextColor(Some(&color(ICE_TEXT, 0.88)));
    body.setMaximumNumberOfLines(body_lines);
    body.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
    let body_y = BUTTON_Y + BUTTON_H + 8.0;
    body.setFrame(NSRect::new(NSPoint::new(TEXT_X, body_y), NSSize::new(tw, h - 59.0 - body_y)));
    fx.addSubview(&body);

    let mut x = TEXT_X;
    for b in buttons {
        let f = b.frame();
        b.setFrame(NSRect::new(NSPoint::new(x, BUTTON_Y), f.size));
        x += f.size.width + 6.0;
        fx.addSubview(b);
    }
    let f = right.frame();
    right.setFrame(NSRect::new(NSPoint::new(w - PAD - f.size.width, BUTTON_Y), f.size));
    fx.addSubview(right);

    Retained::into_super(fx)
}

/// A sagging strand of bulbs across the top of the card, pulsing in the event's colours
fn strand(root: &CALayer, kind: CardKind, w: f64, h: f64) {
    let n = 15;
    let span = w - 2.0 * CORNER;
    let wire_y = |t: f64| h - 7.0 - 5.0 * (std::f64::consts::PI * t).sin();
    // The wire as short straight pieces
    let pieces = 30;
    for k in 0..pieces {
        let (t0, t1) = (k as f64 / pieces as f64, (k + 1) as f64 / pieces as f64);
        let (x0, y0, x1, y1) = (CORNER + t0 * span, wire_y(t0), CORNER + t1 * span, wire_y(t1));
        let len = (x1 - x0).hypot(y1 - y0);
        let (sin, cos) = ((y1 - y0) / len, (x1 - x0) / len);
        // Centred on the piece's midpoint; the layer turns about its centre
        let seg = layer(rect((x0 + x1) / 2.0 - len / 2.0, (y0 + y1) / 2.0 - 0.6, len, 1.2), [0.2, 0.3, 0.26], 0.9, 0.6);
        seg.setAffineTransform(objc2_core_foundation::CGAffineTransform { a: cos, b: sin, c: -sin, d: cos, tx: 0.0, ty: 0.0 });
        root.addSublayer(&seg);
    }
    for i in 0..n {
        let t = (i as f64 + 0.5) / n as f64;
        let (cx, cy) = (CORNER + t * span, wire_y(t) - 4.5);
        let c = kind.bulb(i);
        let bulb = layer(rect(cx - 2.6, cy - 4.0, 5.2, 8.0), [0.15 + 0.85 * c[0], 0.15 + 0.85 * c[1], 0.15 + 0.85 * c[2]], 1.0, 2.6);
        bulb.setShadowColor(Some(&color(c, 1.0).CGColor()));
        bulb.setShadowOpacity(0.95);
        bulb.setShadowRadius(5.0);
        bulb.setShadowOffset(CGSize::new(0.0, 0.0));

        let pulse = CABasicAnimation::animationWithKeyPath(Some(&NSString::from_str("opacity")));
        let from = NSNumber::new_f32(0.35);
        let to = NSNumber::new_f32(1.0);
        let from_obj: &AnyObject = &from;
        let to_obj: &AnyObject = &to;
        unsafe {
            pulse.setFromValue(Some(from_obj));
            pulse.setToValue(Some(to_obj));
        }
        // A finished session twinkles bulb by bulb; the others pulse as one, with a ripple
        let (dur, offset) = match kind {
            CardKind::Done => (kind.pulse() * (0.7 + 0.6 * ((i * 7 % 5) as f64 / 4.0)), i as f64 * 0.13),
            _ => (kind.pulse(), i as f64 * 0.03),
        };
        pulse.setDuration(dur);
        pulse.setTimeOffset(offset);
        pulse.setAutoreverses(true);
        pulse.setRepeatCount(f32::INFINITY);
        bulb.addAnimation_forKey(&pulse, Some(&NSString::from_str("pulse")));
        root.addSublayer(&bulb);
    }
}
