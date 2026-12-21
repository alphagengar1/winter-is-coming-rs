//! Keeps the Mac awake while a chosen Claude Code session works, in two parts.
//!
//! [`Hold`] keeps it from going to sleep on its own. This is the same request `caffeinate -i`
//! makes: idle sleep is held off, the display may still turn off, and closing the lid still
//! sleeps. `pmset -g assertions` lists it under the app's name.
//!
//! [`LidHold`] keeps it awake with the lid closed, by switching off the system's sleep on lid
//! close (what `pmset -g` shows as `SleepDisabled 1`). That is one setting for the whole Mac and
//! it outlives the app, so a marker file records that this app switched it on: a run that died
//! with it on is cleaned up by the next launch ([`LidHold::recover`]). The call is the one the
//! system's own power daemon uses (`kPMSetClamshellSleepState` on `IOPMrootDomain`); Apple does
//! not promise it to apps, and a future macOS may refuse it, in which case nothing happens.

use std::ffi::{c_char, c_void};
use std::path::PathBuf;

use objc2::rc::Retained;
use objc2::runtime::{NSObjectProtocol, ProtocolObject};
use objc2_foundation::{NSActivityOptions, NSProcessInfo, NSString};

/// The hold on idle sleep: taken with `set(true)`, given back with `set(false)` or on drop
#[derive(Default)]
pub struct Hold {
    token: Option<Retained<ProtocolObject<dyn NSObjectProtocol>>>,
}

impl Hold {
    pub fn on(&self) -> bool {
        self.token.is_some()
    }

    /// Take or give back the hold. Asking for what is already so does nothing.
    pub fn set(&mut self, on: bool) {
        if on == self.on() {
            return;
        }
        let info = NSProcessInfo::processInfo();
        if on {
            let reason = NSString::from_str("A Claude Code session chosen to keep the Mac awake is working");
            self.token = Some(info.beginActivityWithOptions_reason(NSActivityOptions::IdleSystemSleepDisabled, &reason));
        } else if let Some(t) = self.token.take() {
            unsafe { info.endActivity(&t) };
        }
    }
}

impl Drop for Hold {
    fn drop(&mut self) {
        self.set(false);
    }
}

#[link(name = "IOKit", kind = "framework")]
extern "C" {
    fn IOServiceMatching(name: *const c_char) -> *mut c_void;
    fn IOServiceGetMatchingService(main_port: u32, matching: *mut c_void) -> u32;
    fn IOServiceOpen(service: u32, owning_task: u32, kind: u32, connect: *mut u32) -> i32;
    fn IOConnectCallScalarMethod(connect: u32, selector: u32, input: *const u64, inputs: u32, output: *mut u64, outputs: *mut u32) -> i32;
    fn IOServiceClose(connect: u32) -> i32;
    fn IOObjectRelease(object: u32) -> i32;
}

extern "C" {
    static mach_task_self_: u32;
}

/// `kPMSetClamshellSleepState` in the SDK's `IOKit/pwr_mgt/IOPMLibDefs.h`
const PM_SET_CLAMSHELL_SLEEP_STATE: u32 = 12;

/// Tell the system whether closing the lid may put the Mac to sleep. False when the system
/// refused or the power root could not be reached.
fn set_lid_sleep(allowed: bool) -> bool {
    unsafe {
        // The matching dictionary is consumed by the lookup
        let root = IOServiceGetMatchingService(0, IOServiceMatching(c"IOPMrootDomain".as_ptr()));
        if root == 0 {
            return false;
        }
        let mut connect = 0u32;
        let opened = IOServiceOpen(root, mach_task_self_, 0, &mut connect);
        IOObjectRelease(root);
        if opened != 0 {
            return false;
        }
        let input = u64::from(!allowed);
        let mut outputs = 0u32;
        let r = IOConnectCallScalarMethod(connect, PM_SET_CLAMSHELL_SLEEP_STATE, &input, 1, std::ptr::null_mut(), &mut outputs);
        IOServiceClose(connect);
        r == 0
    }
}

/// The hold on sleep when the lid closes. See the module notes for why it leaves a marker file.
pub struct LidHold {
    on: bool,
    /// Exists while this app has the system's lid sleep switched off
    marker: Option<PathBuf>,
}

impl LidHold {
    /// With the marker at `~/Library/Application Support/WinterIsComing/lid-hold`
    pub fn new() -> Self {
        let marker = std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Library/Application Support/WinterIsComing/lid-hold"));
        LidHold { on: false, marker }
    }

    #[cfg(test)]
    fn at(marker: PathBuf) -> Self {
        LidHold { on: false, marker: Some(marker) }
    }

    #[cfg(test)]
    fn on(&self) -> bool {
        self.on
    }

    /// At launch: a marker left behind means an earlier run died with lid sleep switched off.
    /// Switch it back on. True when there was something to clean up.
    pub fn recover(&mut self) -> bool {
        let left = self.marker.as_ref().is_some_and(|m| m.exists());
        if left && !self.on {
            set_lid_sleep(true);
            self.forget();
        }
        left
    }

    fn forget(&self) {
        if let Some(m) = &self.marker {
            let _ = std::fs::remove_file(m);
        }
    }

    /// Switch the hold on or off. Asking for what is already so does nothing. Without a marker
    /// (no home folder, or it cannot be written) the hold is never taken: it could not be
    /// cleaned up after a crash.
    pub fn set(&mut self, on: bool) {
        if on == self.on {
            return;
        }
        if on {
            let Some(m) = &self.marker else { return };
            if let Some(dir) = m.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            if std::fs::write(m, b"WinterIsComing switched off sleep on lid close\n").is_err() {
                return;
            }
            if set_lid_sleep(false) {
                self.on = true;
            } else {
                self.forget();
            }
        } else {
            set_lid_sleep(true);
            self.forget();
            self.on = false;
        }
    }
}

impl Drop for LidHold {
    fn drop(&mut self) {
        self.set(false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The kernel's own record of the lid setting changing in the last few seconds, oldest first:
    /// lines like `PMRD: setClamShellSleepDisable(0->2)` (2 is the bit for this kind of caller).
    /// `pmset -g` does not show this setting.
    fn lid_changes() -> Vec<String> {
        let out = std::process::Command::new("/usr/bin/log")
            .args(["show", "--last", "20s", "--style", "compact", "--predicate", "eventMessage CONTAINS \"setClamShellSleepDisable\""])
            .output()
            .expect("log runs");
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .filter(|l| l.contains("kernel") && l.contains("PMRD: setClamShellSleepDisable("))
            .filter_map(|l| l.rsplit("setClamShellSleepDisable").next().map(str::to_string))
            .collect()
    }

    /// Flips the real setting for the whole Mac for a moment, so it only runs when asked for:
    /// `cargo test -p winter-app lid_hold -- --ignored`
    #[test]
    #[ignore = "switches the Mac's sleep on lid close off and on again"]
    fn the_lid_hold_switches_the_systems_setting_and_cleans_up() {
        let marker = std::env::temp_dir().join(format!("winter-lid-hold-test-{}", std::process::id()));
        let _ = std::fs::remove_file(&marker);

        let mut h = LidHold::at(marker.clone());
        assert!(!h.recover(), "no marker: nothing to clean up");
        h.set(true);
        assert!(h.on() && marker.exists());
        h.set(false);
        assert!(!h.on() && !marker.exists());

        // A run that died with it on: the marker and the setting stay behind, the next launch
        // cleans both up
        let mut dead = LidHold::at(marker.clone());
        dead.set(true);
        std::mem::forget(dead);
        assert!(marker.exists());
        let mut next = LidHold::at(marker.clone());
        assert!(next.recover());
        assert!(!marker.exists());

        // The kernel saw it go on and off twice, and it ends off
        std::thread::sleep(std::time::Duration::from_millis(500));
        let seen = lid_changes();
        let n = seen.len();
        assert!(n >= 4, "kernel log: {seen:?}");
        assert_eq!(&seen[n - 4..], ["(0->2)", "(2->0)", "(0->2)", "(2->0)"], "kernel log: {seen:?}");
    }

    #[test]
    fn a_lid_hold_without_a_marker_is_never_taken() {
        let mut h = LidHold { on: false, marker: None };
        h.set(true);
        assert!(!h.on());
    }

    /// The system's own list of what keeps it awake, cut down to this process's lines
    fn my_assertions() -> String {
        let out = std::process::Command::new("/usr/bin/pmset").args(["-g", "assertions"]).output().expect("pmset runs");
        let me = format!("pid {}(", std::process::id());
        String::from_utf8_lossy(&out.stdout).lines().filter(|l| l.contains(&me)).collect::<Vec<_>>().join("\n")
    }

    #[test]
    fn the_hold_shows_in_the_systems_list_and_goes_when_given_back() {
        let mut h = Hold::default();
        assert!(!h.on());
        assert!(!my_assertions().contains("PreventUserIdleSystemSleep"), "nothing held before");
        h.set(true);
        h.set(true); // asking twice takes it once
        assert!(h.on());
        assert!(my_assertions().contains("PreventUserIdleSystemSleep"), "held: {}", my_assertions());
        h.set(false);
        assert!(!h.on());
        assert!(!my_assertions().contains("PreventUserIdleSystemSleep"), "given back: {}", my_assertions());
        // Dropping a hold gives it back too
        let mut h = Hold::default();
        h.set(true);
        drop(h);
        assert!(!my_assertions().contains("PreventUserIdleSystemSleep"));
    }
}
