//! The real system behind [`Host`]: window server, Dock, cursor, power and appearance, all read through
//! `winter-platform`.

use std::ffi::c_void;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use objc2::MainThreadMarker;
use objc2_core_foundation::{CFDictionary, CFNumber, CFString, CFType, CGRect};
use objc2_core_graphics::{
    kCGNullWindowID, kCGWindowAlpha, kCGWindowBounds, kCGWindowLayer, kCGWindowNumber, kCGWindowOwnerName,
    kCGWindowOwnerPID,
    CGDisplayBounds, CGMainDisplayID, CGRectMakeWithDictionaryRepresentation, CGWindowListCopyWindowInfo,
    CGWindowListOption,
};
use objc2_app_kit::{NSAppearanceNameAqua, NSAppearanceNameDarkAqua, NSApplication, NSEvent};
use objc2_core_graphics::{CGEventSource, CGEventSourceStateID, CGEventType};
use objc2_foundation::NSArray;
use winter_core::{DisplayInfo, Rect, VanishDecision, WindowInfo};
use winter_platform::{read_power, DockTracker, RawWindow, SystemEvents, SystemWindowSource, WindowList, WindowSource};

use crate::model::{Environment, Host};

pub struct SystemHost {
    mtm: MainThreadMarker,
    pub events: SystemEvents,
    source: SystemWindowSource,
    reader: WindowReader,
    pub dock: DockTracker,
}

impl SystemHost {
    pub fn new(mtm: MainThreadMarker) -> Self {
        let events = SystemEvents::new(mtm);
        let source = SystemWindowSource::new(&events);
        // Never ask for Accessibility at launch: Dock snow is optional and asked for from Preferences
        let dock = DockTracker::new(false);
        Self { mtm, events, source, reader: WindowReader::spawn(), dock }
    }
}

/// Light or dark menu bar and windows
pub fn light_appearance(mtm: MainThreadMarker) -> bool {
    let app = NSApplication::sharedApplication(mtm);
    let names = unsafe { NSArray::from_slice(&[NSAppearanceNameDarkAqua, NSAppearanceNameAqua]) };
    let best = app.effectiveAppearance().bestMatchFromAppearancesWithNames(&names);
    match best {
        Some(n) => !n.isEqualToString(unsafe { NSAppearanceNameDarkAqua }),
        None => false,
    }
}

impl Host for SystemHost {
    fn windows(&mut self, out: &mut Vec<WindowInfo>) {
        if NSEvent::pressedMouseButtons() != 0 || slid_within(0.5) {
            // A window may be moving, or a desktop slide is under way or just ended: read it now, so
            // piles and lights stay on their windows and the old desktop's snow is not drawn on the
            // new one for a frame. Waiting on the window server costs a few ms per frame, only then.
            self.reader.read_now(out);
        } else {
            self.reader.latest(out);
        }
        // Late in a desktop slide the old desktop is mostly off screen, and at the end macOS snaps
        // the overlay back before the app can redraw it, which flashed the old desktop's snow on
        // the new one. So from then until just after the slide no windows are reported: their
        // snow is kept out of sight (as for any window on another desktop) and comes back with it.
        let far = LAST_FAR_SLIDE_MS.load(std::sync::atomic::Ordering::Relaxed);
        if far != 0 && now_ms().saturating_sub(far) < 250 {
            out.clear();
        }
    }

    fn classify(&mut self, id: i64, elapsed: f64) -> VanishDecision {
        // Windows that leave during or right after a desktop slide went to the other desktop: keep
        // their snow out of sight at once, instead of drawing it on the new desktop while waiting
        // for macOS to report the change
        // The same for windows that Mission Control took out of the list
        if (slid_within(1.0) || spread_within(1.0)) && self.source.still_exists(id) {
            return VanishDecision::Keep;
        }
        self.source.classify(id, elapsed)
    }

    fn window_exists(&mut self, id: i64) -> bool {
        self.source.still_exists(id)
    }

    fn dock_rect(&mut self, displays: &[DisplayInfo]) -> Option<Rect> {
        self.dock.snow_rect(self.mtm, displays)
    }

    fn cursor(&mut self) -> (f64, f64) {
        let p = NSEvent::mouseLocation();
        (p.x, p.y)
    }

    fn mouse_down(&mut self) -> bool {
        NSEvent::pressedMouseButtons() != 0
    }

    fn windows_moving(&mut self) -> bool {
        windows_moving()
    }

    fn windows_spread(&mut self) -> bool {
        spread_within(0.15)
    }

    fn typing(&mut self) -> bool {
        CGEventSource::seconds_since_last_event_type(CGEventSourceStateID::CombinedSessionState, CGEventType::KeyDown) < 1.2
    }

    fn environment(&mut self) -> Environment {
        let p = read_power(self.events.suspended());
        Environment {
            light_background: light_appearance(self.mtm),
            reduce_motion: p.reduce_motion,
            low_power: p.low_power_mode,
            thermal_pressure: p.thermal_pressure(),
            on_battery: p.on_battery,
        }
    }
}

/// Reads the window list on its own thread. Asking the window server for it takes from under a
/// millisecond to over 10 ms depending on what the server is doing, and that wait must not hold up
/// a frame while nothing moves. Each request then returns the list from the previous request (one
/// poll interval old) and starts a new read. While a mouse button is down a window may be moving,
/// so the host reads on the main thread instead ([`read_now`](Self::read_now)). Between requests
/// the thread also looks by itself ([`WATCH_IDLE`]) and keeps the stored list fresh, so a move
/// nobody announced is seen within a couple of frames.
struct WindowReader {
    shared: Arc<(Mutex<ReaderState>, Condvar)>,
    /// Results older than this request number are not used
    wanted: u64,
    my_pid: i32,
    list: WindowList,
}

#[derive(Default)]
struct ReaderState {
    /// Number of the newest request
    requested: u64,
    /// Request number the stored list answers
    answered: u64,
    windows: Vec<WindowInfo>,
}

impl WindowReader {
    fn spawn() -> Self {
        let shared = Arc::new((Mutex::new(ReaderState::default()), Condvar::new()));
        let s = shared.clone();
        std::thread::Builder::new()
            .name("window-list".into())
            .spawn(move || reader_loop(&s))
            .expect("window-list thread");
        // Request 1 is the first read; the first `latest` waits for it so the model starts with real windows
        let mut r = Self { shared, wanted: 1, my_pid: std::process::id() as i32, list: WindowList::default() };
        r.request();
        r
    }

    fn request(&mut self) -> u64 {
        let (lock, cv) = &*self.shared;
        let mut st = lock.lock().unwrap();
        st.requested += 1;
        cv.notify_one();
        st.requested
    }

    /// Copy the newest usable list into `out` and start the next read
    fn latest(&mut self, out: &mut Vec<WindowInfo>) {
        let (lock, cv) = &*self.shared;
        let mut st = lock.lock().unwrap();
        while st.answered < self.wanted {
            st = cv.wait(st).unwrap();
        }
        out.extend_from_slice(&st.windows);
        st.requested += 1;
        cv.notify_one();
    }

    /// Read the list on this thread, for when an old one will not do
    fn read_now(&mut self, out: &mut Vec<WindowInfo>) {
        read_windows(&mut self.list, self.my_pid);
        out.extend_from_slice(self.list.as_slice());
        // Anything the thread started before this read is older: wait for a read started after it
        self.wanted = self.request();
    }
}

/// How often the thread looks at the windows by itself while nothing is moving. The app asks only
/// five times a second then, and each answer is one request old, so without this a window that
/// starts to move (Mission Control, a tiling tool, an app moving itself: nothing that holds a mouse
/// button) was not seen for up to 0.4 s, most of the length of the animation.
const WATCH_IDLE: Duration = Duration::from_millis(33);
/// The same while windows are moving, so each frame gets positions a few ms old
const WATCH_MOVING: Duration = Duration::from_millis(8);
/// With no request for this long nothing is being drawn (paused, no season): stop looking
const WATCH_STOPS_AFTER: Duration = Duration::from_secs(1);
/// How long after the last change windows still count as moving
const MOVING_FOR_MS: u64 = 300;

fn reader_loop(shared: &(Mutex<ReaderState>, Condvar)) {
    let (lock, cv) = shared;
    let my_pid = std::process::id() as i32;
    let mut list = WindowList::default();
    let mut done = 0;
    let mut last_request = Instant::now();
    loop {
        // Wait for a request, or for the next look of our own
        let asked = {
            let mut st = lock.lock().unwrap();
            loop {
                if st.requested != done {
                    break Some(st.requested);
                }
                if last_request.elapsed() > WATCH_STOPS_AFTER {
                    st = cv.wait(st).unwrap();
                    continue;
                }
                let gap = if windows_moving() { WATCH_MOVING } else { WATCH_IDLE };
                let (guard, timeout) = cv.wait_timeout(st, gap).unwrap();
                st = guard;
                if timeout.timed_out() && st.requested == done {
                    break None;
                }
            }
        };
        read_windows(&mut list, my_pid);
        let mut st = lock.lock().unwrap();
        if st.windows.as_slice() != list.as_slice() {
            LAST_MOVE_MS.store(now_ms(), std::sync::atomic::Ordering::Relaxed);
            st.windows.clear();
            st.windows.extend_from_slice(list.as_slice());
        }
        if let Some(n) = asked {
            done = n;
            last_request = Instant::now();
            st.answered = n;
            cv.notify_all();
        }
    }
}

/// When the window list last differed from the read before it (ms since the Unix epoch)
static LAST_MOVE_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// A window moved, changed size, opened or closed within the last moments
fn windows_moving() -> bool {
    let last = LAST_MOVE_MS.load(std::sync::atomic::Ordering::Relaxed);
    last != 0 && now_ms().saturating_sub(last) < MOVING_FOR_MS
}

// Read all window frames (the window server's origin is top-left, ours is bottom-left, so flip y)
fn read_windows(list: &mut WindowList, my_pid: i32) {
    list.begin();
    let opts = CGWindowListOption::OptionOnScreenOnly | CGWindowListOption::ExcludeDesktopElements;
    if let Some(info) = CGWindowListCopyWindowInfo(opts, kCGNullWindowID) {
        let h = CGDisplayBounds(CGMainDisplayID()).size.height;
        let mut raws: Vec<RawWindow> = Vec::with_capacity(info.count() as usize);
        let mut overlays: Vec<RawWindow> = Vec::new();
        let mut spread = false;
        for i in 0..info.count() {
            let d = unsafe { info.value_at_index(i) };
            if d.is_null() {
                continue;
            }
            let d: &CFType = unsafe { &*d.cast() };
            let Some(d) = d.downcast_ref::<CFDictionary>() else { continue };
            if let Some(raw) = unsafe { read_raw(d) } {
                if raw.layer == SPREAD_LAYER && raw.width >= 400.0 && unsafe { owned_by_dock(d) } {
                    spread = true;
                }
                if raw.pid == my_pid {
                    if raw.layer as isize == super::overlay::overlay_level() {
                        overlays.push(raw);
                    }
                } else if raw.layer == 0 {
                    raws.push(raw);
                }
            }
        }
        // During a desktop slide macOS slides our snow overlay along with the desktop, although it
        // is on every desktop, and reports the windows moving too. Snow that followed the reported
        // windows would then move twice as fast. So windows are measured from where the overlay is
        // now: in the overlay's own frame they stay still and its slide carries their snow.
        let shifts: Vec<(CGRect, f64)> = overlays.iter().filter_map(overlay_shift).collect();
        if shifts.iter().any(|(_, dx)| dx.abs() > 0.5) {
            LAST_SLIDE_MS.store(now_ms(), std::sync::atomic::Ordering::Relaxed);
        }
        if shifts.iter().any(|(r, dx)| dx.abs() > r.size.width / 2.0) {
            LAST_FAR_SLIDE_MS.store(now_ms(), std::sync::atomic::Ordering::Relaxed);
        }
        // Mission Control (and the other views where the Dock spreads the windows out) shrinks and
        // moves every window in a quarter of a second. Snow drawn a frame or two late cannot stay on
        // them, so while it is up no windows are reported, and the model knocks the snow off them
        // as it opens ([`Host::windows_spread`]). They start bare when it closes.
        if spread {
            LAST_SPREAD_MS.store(now_ms(), std::sync::atomic::Ordering::Relaxed);
            raws.clear();
        }
        for raw in &mut raws {
            let (cx, cy) = (raw.x + raw.width / 2.0, raw.y + raw.height / 2.0);
            if let Some((_, dx)) = shifts.iter().find(|(r, _)| {
                cy >= r.origin.y && cy <= r.origin.y + r.size.height
                    && cx >= r.origin.x - r.size.width && cx <= r.origin.x + 2.0 * r.size.width
            }) {
                raw.x -= dx;
            }
            list.push_raw(raw, my_pid, h);
        }
    }
    list.commit();
}

/// When a desktop slide was last seen (ms since the Unix epoch), from any window read
static LAST_SLIDE_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// The layer of the full-screen window the Dock puts up for Mission Control. It appears a frame or
/// so before the windows start to shrink and goes as they land back (measured on macOS 26).
const SPREAD_LAYER: i32 = 18;

/// When that window was last seen (ms since the Unix epoch)
static LAST_SPREAD_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Mission Control is up or closed within `secs`
fn spread_within(secs: f64) -> bool {
    let last = LAST_SPREAD_MS.load(std::sync::atomic::Ordering::Relaxed);
    last != 0 && (now_ms().saturating_sub(last) as f64) < secs * 1000.0
}

unsafe fn owned_by_dock(d: &CFDictionary) -> bool {
    get(d, kCGWindowOwnerName).and_then(|v| v.downcast_ref::<CFString>()).is_some_and(|n| n.to_string() == "Dock")
}

/// When the overlay was last seen more than half a screen away (the old desktop mostly gone)
static LAST_FAR_SLIDE_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// A desktop slide is under way or ended within `secs`
fn slid_within(secs: f64) -> bool {
    let last = LAST_SLIDE_MS.load(std::sync::atomic::Ordering::Relaxed);
    last != 0 && (now_ms().saturating_sub(last) as f64) < secs * 1000.0
}

/// How far an overlay window has slid from the display it covers: (its display's frame, slide in x).
/// None for windows of ours that are not a full-display overlay.
fn overlay_shift(o: &RawWindow) -> Option<(CGRect, f64)> {
    let mut ids = [0u32; 16];
    let mut n = 0u32;
    if unsafe { objc2_core_graphics::CGGetActiveDisplayList(16, ids.as_mut_ptr(), &mut n) } != objc2_core_graphics::CGError::Success {
        return None;
    }
    // The nearest display of the same size and height on screen (side-by-side displays can match)
    ids[..n as usize]
        .iter()
        .map(|&id| CGDisplayBounds(id))
        .filter(|d| (d.size.width - o.width).abs() < 1.0 && (d.size.height - o.height).abs() < 1.0 && (d.origin.y - o.y).abs() < 1.0)
        .map(|d| (d, o.x - d.origin.x))
        .filter(|(d, dx)| dx.abs() < 4.0 * d.size.width)
        .min_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))
}

#[inline]
unsafe fn get<'a>(dict: &'a CFDictionary, key: &CFString) -> Option<&'a CFType> {
    let v = dict.value((key as *const CFString).cast::<c_void>());
    (!v.is_null()).then(|| &*v.cast::<CFType>())
}

#[inline]
unsafe fn number<'a>(dict: &'a CFDictionary, key: &CFString) -> Option<&'a CFNumber> {
    get(dict, key)?.downcast_ref::<CFNumber>()
}

unsafe fn read_raw(d: &CFDictionary) -> Option<RawWindow> {
    let layer = number(d, kCGWindowLayer)?.as_i32()?;
    // Other apps' windows at layer 0, and ours at any layer (the overlay)
    let pid = number(d, kCGWindowOwnerPID)?.as_i32()?;
    let id = number(d, kCGWindowNumber)?.as_i64()?;
    let bounds = get(d, kCGWindowBounds)?.downcast_ref::<CFDictionary>()?;
    let mut b = CGRect::default();
    if !CGRectMakeWithDictionaryRepresentation(Some(bounds), &mut b) {
        return None;
    }
    let alpha = number(d, kCGWindowAlpha).and_then(|n| n.as_f64()).unwrap_or(1.0);
    Some(RawWindow { id, pid, layer, alpha, x: b.origin.x, y: b.origin.y, width: b.size.width, height: b.size.height })
}
