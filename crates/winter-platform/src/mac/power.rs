//! Power state (`Power.swift`, `SnowModel.updateEnvironment`).

use crate::power::{PowerState, SuspendReasons, ThermalState};
use objc2_app_kit::NSWorkspace;
use objc2_core_foundation::CFString;
use objc2_foundation::{NSProcessInfo, NSProcessInfoThermalState};

#[link(name = "IOKit", kind = "framework")]
extern "C" {
    // Returns an unretained CFStringRef ("Get" rule), or NULL
    fn IOPSGetProvidingPowerSourceType(snapshot: *const std::ffi::c_void) -> *const CFString;
}

/// The machine runs on battery power.
pub fn on_battery() -> bool {
    let p = unsafe { IOPSGetProvidingPowerSourceType(std::ptr::null()) };
    // kIOPSBatteryPowerValue
    !p.is_null() && unsafe { &*p }.to_string() == "Battery Power"
}

/// Read the current power state. `suspended` comes from [`SystemEvents`](super::events::SystemEvents),
/// which tracks the sleep, session and lock notifications.
pub fn read_power(suspended: SuspendReasons) -> PowerState {
    let pi = NSProcessInfo::processInfo();
    let thermal = match pi.thermalState() {
        NSProcessInfoThermalState::Fair => ThermalState::Fair,
        NSProcessInfoThermalState::Serious => ThermalState::Serious,
        NSProcessInfoThermalState::Critical => ThermalState::Critical,
        _ => ThermalState::Nominal,
    };
    PowerState {
        on_battery: on_battery(),
        low_power_mode: pi.isLowPowerModeEnabled(),
        thermal,
        reduce_motion: NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion(),
        suspended,
    }
}
