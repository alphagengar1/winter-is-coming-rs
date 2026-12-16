//! System notifications: active Space, display changes, display sleep, user switching, screen lock,
//! accessibility options (`AppDelegate.swift`, `OverlayController.swift`, `WindowSource.swift`).
//!
//! Every observer is delivered on the main queue, so the state here is single-threaded.

use std::cell::{Cell, RefCell};
use std::ptr::NonNull;
use std::rc::Rc;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{NSObjectProtocol, ProtocolObject};
use objc2::MainThreadMarker;
use objc2_app_kit::{
    NSApplicationDidChangeScreenParametersNotification, NSWorkspace, NSWorkspaceActiveSpaceDidChangeNotification,
    NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification, NSWorkspaceScreensDidSleepNotification,
    NSWorkspaceScreensDidWakeNotification, NSWorkspaceSessionDidBecomeActiveNotification,
    NSWorkspaceSessionDidResignActiveNotification,
};
use objc2_core_foundation::{CFBoolean, CFString};
use objc2_core_graphics::CGSessionCopyCurrentDictionary;
use objc2_foundation::{
    NSDistributedNotificationCenter, NSNotification, NSNotificationCenter, NSNotificationName, NSOperationQueue,
    NSString,
};

use crate::power::SuspendReasons;

/// Something changed in the system.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SystemEvent {
    /// The active Space changed
    SpaceChanged,
    /// Displays were connected, disconnected, rearranged or changed resolution or scaling: read
    /// [`displays`](super::displays::displays) again
    DisplaysChanged,
    /// Displays slept or woke, the screen was locked or unlocked, or the user switched sessions.
    /// Rendering and sound must stop while the reasons are not empty.
    SuspendChanged(SuspendReasons),
    /// Reduce Motion or another accessibility display option changed
    AccessibilityChanged,
}

type Handler = Rc<dyn Fn(SystemEvent)>;
type Token = (Retained<NSNotificationCenter>, Retained<ProtocolObject<dyn NSObjectProtocol>>);

pub(crate) struct Shared {
    last_space_change: Cell<f64>,
    displays_generation: Cell<u64>,
    suspended: Cell<SuspendReasons>,
    handler: RefCell<Option<Handler>>,
}

impl Shared {
    pub(crate) fn since_space_change(&self) -> f64 {
        super::now() - self.last_space_change.get()
    }

    fn emit(&self, e: SystemEvent) {
        // Clone out first, so the handler may replace itself
        let h = self.handler.borrow().clone();
        if let Some(h) = h {
            h(e);
        }
    }
}

/// Observes the system notifications this app cares about. Create one on the main thread at launch and
/// keep it alive; dropping it removes every observer.
pub struct SystemEvents {
    shared: Rc<Shared>,
    tokens: Vec<Token>,
}

impl SystemEvents {
    pub fn new(_mtm: MainThreadMarker) -> Self {
        let mut initial = SuspendReasons::default();
        if screen_locked_now() {
            initial.insert(SuspendReasons::LOCK);
        }
        let shared = Rc::new(Shared {
            last_space_change: Cell::new(-100.0),
            displays_generation: Cell::new(0),
            suspended: Cell::new(initial),
            handler: RefCell::new(None),
        });
        let mut me = Self { shared, tokens: Vec::with_capacity(9) };

        let ws: Retained<NSNotificationCenter> = NSWorkspace::sharedWorkspace().notificationCenter();
        let app: Retained<NSNotificationCenter> = NSNotificationCenter::defaultCenter();
        let dist: Retained<NSNotificationCenter> =
            Retained::into_super(NSDistributedNotificationCenter::defaultCenter());

        unsafe {
            me.observe(&ws, NSWorkspaceActiveSpaceDidChangeNotification, |s| {
                s.last_space_change.set(super::now());
                s.emit(SystemEvent::SpaceChanged);
            });
            me.observe(&app, NSApplicationDidChangeScreenParametersNotification, |s| {
                s.displays_generation.set(s.displays_generation.get() + 1);
                s.emit(SystemEvent::DisplaysChanged);
            });
            me.observe(&ws, NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification, |s| {
                s.emit(SystemEvent::AccessibilityChanged);
            });
            me.suspend_pair(&ws, NSWorkspaceScreensDidSleepNotification, NSWorkspaceScreensDidWakeNotification,
                            SuspendReasons::SLEEP);
            me.suspend_pair(&ws, NSWorkspaceSessionDidResignActiveNotification,
                            NSWorkspaceSessionDidBecomeActiveNotification, SuspendReasons::SESSION);
            let locked = NSString::from_str("com.apple.screenIsLocked");
            let unlocked = NSString::from_str("com.apple.screenIsUnlocked");
            me.suspend_pair(&dist, &locked, &unlocked, SuspendReasons::LOCK);
        }
        me
    }

    /// Called on the main thread for every event. Replaces any earlier handler.
    pub fn set_handler(&self, f: impl Fn(SystemEvent) + 'static) {
        *self.shared.handler.borrow_mut() = Some(Rc::new(f));
    }

    /// Seconds since the active Space last changed (large if it never did).
    pub fn since_space_change(&self) -> f64 {
        self.shared.since_space_change()
    }

    /// Increments on every display change. Compare with a stored value to notice a change without a
    /// handler.
    pub fn displays_generation(&self) -> u64 {
        self.shared.displays_generation.get()
    }

    /// Why rendering is stopped by the system right now (empty: it may run).
    pub fn suspended(&self) -> SuspendReasons {
        self.shared.suspended.get()
    }

    pub(crate) fn shared(&self) -> Rc<Shared> {
        self.shared.clone()
    }

    unsafe fn observe(&mut self, center: &Retained<NSNotificationCenter>, name: &NSNotificationName,
                      f: impl Fn(&Shared) + 'static) {
        let s = self.shared.clone();
        let block = RcBlock::new(move |_n: NonNull<NSNotification>| f(&s));
        let queue = NSOperationQueue::mainQueue();
        let token = center.addObserverForName_object_queue_usingBlock(Some(name), None, Some(&queue), &block);
        self.tokens.push((center.clone(), token));
    }

    unsafe fn suspend_pair(&mut self, center: &Retained<NSNotificationCenter>, on: &NSNotificationName,
                           off: &NSNotificationName, reason: SuspendReasons) {
        self.observe(center, on, move |s| {
            let mut r = s.suspended.get();
            r.insert(reason);
            s.suspended.set(r);
            s.emit(SystemEvent::SuspendChanged(r));
        });
        self.observe(center, off, move |s| {
            let mut r = s.suspended.get();
            r.remove(reason);
            s.suspended.set(r);
            s.emit(SystemEvent::SuspendChanged(r));
        });
    }
}

impl Drop for SystemEvents {
    fn drop(&mut self) {
        for (center, token) in self.tokens.drain(..) {
            unsafe { center.removeObserver(token.as_ref()) };
        }
    }
}

/// The lock notifications only report changes; this reads the state at launch.
fn screen_locked_now() -> bool {
    let Some(dict) = CGSessionCopyCurrentDictionary() else { return false };
    let key = CFString::from_static_str("CGSSessionScreenIsLocked");
    let v = unsafe { dict.value((&*key as *const CFString).cast()) };
    if v.is_null() {
        return false;
    }
    let v: &objc2_core_foundation::CFType = unsafe { &*v.cast() };
    v.downcast_ref::<CFBoolean>().is_some_and(|b| b.as_bool())
}
