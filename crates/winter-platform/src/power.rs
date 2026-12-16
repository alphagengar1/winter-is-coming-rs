//! Power and system state (`Power.swift`, the suspend logic in `AppDelegate.swift` and
//! `SnowModel.updateEnvironment`).

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ThermalState {
    #[default]
    Nominal,
    Fair,
    Serious,
    Critical,
}

/// A snapshot of the machine's power situation. Cheap to read; callers poll it every few seconds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PowerState {
    pub on_battery: bool,
    pub low_power_mode: bool,
    pub thermal: ThermalState,
    pub reduce_motion: bool,
    /// Rendering must stop: display asleep, screen locked or user switched away
    pub suspended: SuspendReasons,
}

impl PowerState {
    /// Thermal state is serious or critical.
    #[inline]
    pub fn thermal_pressure(&self) -> bool {
        matches!(self.thermal, ThermalState::Serious | ThermalState::Critical)
    }

    /// Density capped at 60% and 30 fps (`SnowModel.constrained`).
    #[inline]
    pub fn constrained(&self, battery_saver: bool) -> bool {
        self.low_power_mode || self.thermal_pressure() || (battery_saver && self.on_battery)
    }

    /// Paused automatically by the user's power settings (`AppDelegate.checkAutoPause`).
    #[inline]
    pub fn auto_pause(&self, pause_on_battery: bool, pause_on_low_power: bool) -> bool {
        (pause_on_battery && self.on_battery) || (pause_on_low_power && self.low_power_mode)
    }
}

/// Why rendering is stopped by the system right now. Each reason is set and cleared by its own pair
/// of notifications; rendering resumes only when all are clear.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct SuspendReasons(pub u8);

impl SuspendReasons {
    /// Displays asleep
    pub const SLEEP: Self = Self(1);
    /// Fast user switching moved away from this session
    pub const SESSION: Self = Self(2);
    /// Screen locked
    pub const LOCK: Self = Self(4);

    #[inline]
    pub fn is_empty(self) -> bool {
        self.0 == 0
    }
    #[inline]
    pub fn contains(self, r: Self) -> bool {
        self.0 & r.0 == r.0
    }
    #[inline]
    pub fn insert(&mut self, r: Self) {
        self.0 |= r.0;
    }
    #[inline]
    pub fn remove(&mut self, r: Self) {
        self.0 &= !r.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constrained_rules() {
        let mut p = PowerState::default();
        assert!(!p.constrained(true));
        p.on_battery = true;
        assert!(p.constrained(true));
        assert!(!p.constrained(false));
        p.on_battery = false;
        p.thermal = ThermalState::Fair;
        assert!(!p.constrained(false));
        p.thermal = ThermalState::Serious;
        assert!(p.constrained(false));
        p.thermal = ThermalState::Nominal;
        p.low_power_mode = true;
        assert!(p.constrained(false));
    }

    #[test]
    fn auto_pause_rules() {
        let p = PowerState { on_battery: true, ..Default::default() };
        assert!(p.auto_pause(true, false));
        assert!(!p.auto_pause(false, true));
        let p = PowerState { low_power_mode: true, ..Default::default() };
        assert!(p.auto_pause(false, true));
    }

    #[test]
    fn suspend_reasons() {
        let mut s = SuspendReasons::default();
        s.insert(SuspendReasons::SLEEP);
        s.insert(SuspendReasons::LOCK);
        s.remove(SuspendReasons::SLEEP);
        assert!(!s.is_empty());
        assert!(s.contains(SuspendReasons::LOCK));
        s.remove(SuspendReasons::LOCK);
        assert!(s.is_empty());
    }
}
