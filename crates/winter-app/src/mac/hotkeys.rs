//! Control-Shift-Y and Control-Shift-N answer the newest permission card from any app, and
//! Control-Option-Command-Shift-W switches the pet's hover on and off.
//!
//! Carbon hot keys need no Accessibility permission. The answer keys are registered only while a
//! permission card is on screen, so they belong to other apps the rest of the time; the hover key
//! stays registered while the app runs.

use std::ffi::c_void;
use std::ptr;

use super::with_app;

#[repr(C)]
struct EventTypeSpec {
    event_class: u32,
    event_kind: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct EventHotKeyID {
    signature: u32,
    id: u32,
}

type Handler = extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> i32;

#[link(name = "Carbon", kind = "framework")]
extern "C" {
    fn GetApplicationEventTarget() -> *mut c_void;
    fn InstallEventHandler(
        target: *mut c_void,
        handler: Handler,
        count: usize,
        list: *const EventTypeSpec,
        user_data: *mut c_void,
        out_ref: *mut *mut c_void,
    ) -> i32;
    fn RegisterEventHotKey(
        key_code: u32,
        modifiers: u32,
        id: EventHotKeyID,
        target: *mut c_void,
        options: u32,
        out_ref: *mut *mut c_void,
    ) -> i32;
    fn UnregisterEventHotKey(hot_key: *mut c_void) -> i32;
    fn GetEventParameter(
        event: *mut c_void,
        name: u32,
        desired_type: u32,
        actual_type: *mut u32,
        buffer_size: usize,
        actual_size: *mut usize,
        data: *mut c_void,
    ) -> i32;
}

const fn four(c: &[u8; 4]) -> u32 {
    ((c[0] as u32) << 24) | ((c[1] as u32) << 16) | ((c[2] as u32) << 8) | c[3] as u32
}

const K_EVENT_CLASS_KEYBOARD: u32 = four(b"keyb");
const K_EVENT_HOT_KEY_PRESSED: u32 = 5;
const K_EVENT_PARAM_DIRECT_OBJECT: u32 = four(b"----");
const TYPE_EVENT_HOT_KEY_ID: u32 = four(b"hkid");
const SIGNATURE: u32 = four(b"WnCl");
const CONTROL_KEY: u32 = 1 << 12;
const SHIFT_KEY: u32 = 1 << 9;
const OPTION_KEY: u32 = 1 << 11;
const COMMAND_KEY: u32 = 1 << 8;
const KEY_Y: u32 = 0x10;
const KEY_N: u32 = 0x2D;
const KEY_W: u32 = 0x0D;

/// Hot key ids
pub const ALLOW: u32 = 1;
pub const DENY: u32 = 2;
pub const TOGGLE_HOVER: u32 = 3;

extern "C" fn on_hot_key(_next: *mut c_void, event: *mut c_void, _user: *mut c_void) -> i32 {
    let mut id = EventHotKeyID { signature: 0, id: 0 };
    let status = unsafe {
        GetEventParameter(
            event,
            K_EVENT_PARAM_DIRECT_OBJECT,
            TYPE_EVENT_HOT_KEY_ID,
            ptr::null_mut(),
            std::mem::size_of::<EventHotKeyID>(),
            ptr::null_mut(),
            (&mut id as *mut EventHotKeyID).cast(),
        )
    };
    if status == 0 && id.signature == SIGNATURE {
        with_app(|a| a.claude_hot_key(id.id));
    }
    0
}

pub struct HotKeys {
    installed: bool,
    keys: Vec<*mut c_void>,
    /// The hover key, once registered
    toggle: *mut c_void,
}

impl Default for HotKeys {
    fn default() -> Self {
        HotKeys { installed: false, keys: Vec::new(), toggle: ptr::null_mut() }
    }
}

impl HotKeys {
    pub fn registered(&self) -> bool {
        !self.keys.is_empty()
    }

    /// The target hot keys are registered on, with the handler installed; None when that failed
    fn target(&mut self) -> Option<*mut c_void> {
        let target = unsafe { GetApplicationEventTarget() };
        if !self.installed {
            let spec = EventTypeSpec { event_class: K_EVENT_CLASS_KEYBOARD, event_kind: K_EVENT_HOT_KEY_PRESSED };
            if unsafe { InstallEventHandler(target, on_hot_key, 1, &spec, ptr::null_mut(), ptr::null_mut()) } != 0 {
                return None;
            }
            self.installed = true;
        }
        Some(target)
    }

    /// Register one key with `modifiers`; null when the system refuses (another app has it)
    fn register(target: *mut c_void, code: u32, modifiers: u32, id: u32) -> *mut c_void {
        let mut r = ptr::null_mut();
        let hk = EventHotKeyID { signature: SIGNATURE, id };
        if unsafe { RegisterEventHotKey(code, modifiers, hk, target, 0, &mut r) } == 0 {
            r
        } else {
            ptr::null_mut()
        }
    }

    /// Register or unregister both answer keys
    pub fn set(&mut self, on: bool) {
        if on == self.registered() {
            return;
        }
        if !on {
            for k in self.keys.drain(..) {
                unsafe { UnregisterEventHotKey(k) };
            }
            return;
        }
        let Some(target) = self.target() else { return };
        for (code, id) in [(KEY_Y, ALLOW), (KEY_N, DENY)] {
            let r = Self::register(target, code, CONTROL_KEY | SHIFT_KEY, id);
            if !r.is_null() {
                self.keys.push(r);
            }
        }
    }

    /// Register the hover key (all four modifiers and W), once; it stays until the app quits
    pub fn register_toggle(&mut self) {
        if !self.toggle.is_null() {
            return;
        }
        let Some(target) = self.target() else { return };
        self.toggle = Self::register(target, KEY_W, CONTROL_KEY | OPTION_KEY | COMMAND_KEY | SHIFT_KEY, TOGGLE_HOVER);
    }
}

impl Drop for HotKeys {
    fn drop(&mut self) {
        self.set(false);
        if !self.toggle.is_null() {
            unsafe { UnregisterEventHotKey(self.toggle) };
        }
    }
}
