//! One transparent, click-through overlay window per display (`OverlayController.swift`), each with its
//! own Metal layer and display link.

use std::cell::Cell;

use objc2::rc::Retained;
use objc2::runtime::{NSObject, NSObjectProtocol};
use objc2::{define_class, msg_send, sel, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSBackingStoreType, NSColor, NSEvent, NSPanel, NSScreen, NSView, NSWindow, NSWindowCollectionBehavior, NSWindowStyleMask,
};
use objc2_foundation::{NSPoint, NSRect, NSRunLoop, NSRunLoopCommonModes, NSSize};
use objc2_quartz_core::{CADisplayLink, CAFrameRateRange};
use winter_core::Rect;
use winter_render::{DisplayRenderer, Gpu};

use super::with_app;

/// `NSFloatingWindowLevel`: above normal windows, below the Dock and the menu bar
const FLOATING_LEVEL: isize = 3;

/// The overlay's window level; WINTER_OVERLAY_LEVEL overrides it, for trying levels out
pub fn overlay_level() -> isize {
    std::env::var("WINTER_OVERLAY_LEVEL").ok().and_then(|v| v.parse().ok()).unwrap_or(FLOATING_LEVEL)
}

define_class!(
    /// Stops macOS from pushing the window below the menu bar
    #[unsafe(super(NSPanel))]
    #[thread_kind = MainThreadOnly]
    #[name = "WinterOverlayWindow"]
    pub struct OverlayWindow;

    impl OverlayWindow {
        #[unsafe(method(constrainFrameRect:toScreen:))]
        fn constrain(&self, frame: NSRect, _screen: Option<&NSScreen>) -> NSRect {
            frame
        }
    }
);

define_class!(
    /// The overlay's content view. It hosts the Metal layer and, in Play Mode, takes clicks on
    /// snowballs (the window ignores clicks the rest of the time).
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "WinterOverlayView"]
    #[ivars = Cell<i64>]
    pub struct OverlayView;

    impl OverlayView {
        /// The very first click reaches a snowball even though this app is never the active app
        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _e: Option<&NSEvent>) -> bool {
            true
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, _e: &NSEvent) {
            let id = self.ivars().get();
            with_app(|a| a.mouse(id, MouseKind::Down));
        }

        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, _e: &NSEvent) {
            let id = self.ivars().get();
            with_app(|a| a.mouse(id, MouseKind::Dragged));
        }

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, _e: &NSEvent) {
            let id = self.ivars().get();
            with_app(|a| a.mouse(id, MouseKind::Up));
        }
    }
);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouseKind {
    Down,
    Dragged,
    Up,
}

define_class!(
    /// Receives one display's display-link ticks
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "WinterFrameTarget"]
    #[ivars = Cell<i64>]
    pub struct FrameTarget;

    unsafe impl NSObjectProtocol for FrameTarget {}

    impl FrameTarget {
        #[unsafe(method(tick:))]
        fn tick(&self, link: &CADisplayLink) {
            let id = self.ivars().get();
            let now = link.timestamp();
            with_app(|a| a.frame(id, now));
        }
    }
);

pub struct Overlay {
    pub id: i64,
    pub rect: Rect,
    pub window: Retained<OverlayWindow>,
    /// Kept so the view lives as long as the overlay
    _view: Retained<OverlayView>,
    link: Retained<CADisplayLink>,
    _target: Retained<FrameTarget>,
    pub renderer: DisplayRenderer,
    /// The band under the menu bar, drawn at the display's full (Retina) scale for the lights. The
    /// rest of the scene is soft snow and is drawn at 1x to save memory; fine art like the bulbs
    /// looks blurry at 1x. A sublayer of the main layer, about 3 MB of drawables.
    pub strip: DisplayRenderer,
    /// Menu bar height on this display
    pub top_inset: f64,
    fps: i64,
    /// The window currently takes clicks (Play Mode, cursor over a snowball)
    pub capture: bool,
    pub ordered_in: bool,
}

/// Height below the menu bar that the lights (bulbs, sag and glow) can reach
const STRIP_BELOW_MENU: f64 = 72.0;

/// The lights band of a display, in global points
pub fn strip_rect(display: Rect, top_inset: f64) -> Rect {
    let h = (top_inset.max(2.0) + STRIP_BELOW_MENU).min(display.height);
    Rect::new(display.min_x, display.max_y() - h, display.width, h)
}

/// Put the strip's layer at the top of the main layer (layer coordinates start bottom-left)
fn place_strip(strip: &DisplayRenderer, display: Rect, top_inset: f64) {
    let r = strip_rect(display, top_inset);
    strip.layer().setFrame(NSRect::new(NSPoint::new(0.0, display.height - r.height), NSSize::new(r.width, r.height)));
}

fn ns_rect(r: Rect) -> NSRect {
    NSRect::new(NSPoint::new(r.min_x, r.min_y), NSSize::new(r.width, r.height))
}

/// On every desktop, also over full-screen apps, and left alone by Mission Control
pub fn all_spaces() -> NSWindowCollectionBehavior {
    NSWindowCollectionBehavior::CanJoinAllSpaces
        | NSWindowCollectionBehavior::Stationary
        | NSWindowCollectionBehavior::FullScreenAuxiliary
        | NSWindowCollectionBehavior::IgnoresCycle
}

/// macOS now and then leaves one of the app's windows on a single desktop although it is set to
/// show on all of them (seen after days of running; what sets it off is not known). A shown window
/// that is not on the desktop in front gets its setting sent again and is brought here.
pub fn rejoin_spaces(w: &NSWindow) {
    if w.isVisible() && !w.isOnActiveSpace() {
        w.setCollectionBehavior(NSWindowCollectionBehavior(0));
        w.setCollectionBehavior(all_spaces());
        w.orderFrontRegardless();
    }
}

impl Overlay {
    /// Back onto every desktop, should the window have dropped to one
    pub fn rejoin(&self) {
        if self.ordered_in {
            rejoin_spaces(&self.window);
        }
    }

    pub fn new(mtm: MainThreadMarker, gpu: &Gpu, id: i64, rect: Rect, screen: &NSScreen, scale: f64) -> Self {
        let frame = ns_rect(rect);
        // A non-activating panel can take a click (to grab a snowball) without stealing focus from your apps
        let window: Retained<OverlayWindow> = unsafe {
            msg_send![
                OverlayWindow::alloc(mtm),
                initWithContentRect: frame,
                styleMask: NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel,
                backing: NSBackingStoreType::Buffered,
                defer: false
            ]
        };
        unsafe { window.setReleasedWhenClosed(false) };
        window.setHidesOnDeactivate(false);
        window.setBecomesKeyOnlyIfNeeded(true);
        window.setOpaque(false);
        window.setBackgroundColor(Some(&NSColor::clearColor()));
        window.setHasShadow(false);
        window.setIgnoresMouseEvents(true); // clicks pass straight through
        window.setLevel(overlay_level());
        window.setCollectionBehavior(all_spaces());

        let view: Retained<OverlayView> = {
            let this = OverlayView::alloc(mtm).set_ivars(Cell::new(id));
            unsafe { msg_send![super(this), initWithFrame: NSRect::new(NSPoint::new(0.0, 0.0), frame.size)] }
        };
        let renderer = DisplayRenderer::new(gpu, rect, scale);
        renderer.attach(&view);
        let inset = top_inset(screen);
        let strip = DisplayRenderer::new(gpu, strip_rect(rect, inset), screen.backingScaleFactor());
        renderer.layer().addSublayer(strip.layer());
        place_strip(&strip, rect, inset);
        window.setContentView(Some(&view));
        window.setFrame_display(frame, true);

        let target: Retained<FrameTarget> = {
            let this = FrameTarget::alloc(mtm).set_ivars(Cell::new(id));
            unsafe { msg_send![super(this), init] }
        };
        let link = unsafe { view.displayLinkWithTarget_selector(&target, sel!(tick:)) };
        unsafe { link.addToRunLoop_forMode(&NSRunLoop::mainRunLoop(), NSRunLoopCommonModes) };

        let mut o = Overlay {
            id,
            rect,
            window,
            _view: view,
            link,
            _target: target,
            renderer,
            strip,
            top_inset: inset,
            fps: 0,
            capture: false,
            ordered_in: false,
        };
        o.set_fps(60);
        o
    }

    /// The display moved, resized or changed scale
    pub fn set_frame(&mut self, rect: Rect, screen: &NSScreen, scale: f64) {
        self.rect = rect;
        self.window.setFrame_display(ns_rect(rect), true);
        self.renderer.set_view(rect, scale);
        self.top_inset = top_inset(screen);
        self.strip.set_view(strip_rect(rect, self.top_inset), screen.backingScaleFactor());
        place_strip(&self.strip, rect, self.top_inset);
    }

    pub fn set_fps(&mut self, fps: i64) {
        if fps != self.fps {
            self.fps = fps;
            let f = fps as f32;
            self.link.setPreferredFrameRateRange(CAFrameRateRange { minimum: f / 2.0, maximum: f, preferred: f });
        }
    }

    /// Draw and simulate (running) or stop the display link (paused, suspended)
    pub fn set_running(&mut self, running: bool) {
        self.link.setPaused(!running);
    }

    pub fn order(&mut self, visible: bool) {
        if visible != self.ordered_in {
            self.ordered_in = visible;
            if visible {
                self.window.orderFrontRegardless();
            } else {
                self.window.orderOut(None);
            }
        }
    }

    pub fn set_capture(&mut self, capture: bool) {
        if capture != self.capture {
            self.capture = capture;
            self.window.setIgnoresMouseEvents(!capture);
        }
    }

    pub fn close(self) {
        self.link.invalidate();
        self.window.orderOut(None);
        self.window.close();
    }
}

/// Lights hang just below the menu bar; its height comes from the screen
fn top_inset(screen: &NSScreen) -> f64 {
    let f = screen.frame();
    let v = screen.visibleFrame();
    ((f.origin.y + f.size.height) - (v.origin.y + v.size.height)).max(2.0)
}
