//! The charge of the battery. Windows knows it at any time and tells when it changes, so nothing is polled.

use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Battery {
    /// From 0 to 100.
    pub percent: u8,
    pub plugged: bool,
    /// Windows saves energy.
    pub saver: bool,
}

/// None if there is no battery. `saver` comes from outside: the flag for it here is only about the older one that worked
/// without a cable, see `switches::saver_status`.
pub fn now(saver: bool) -> Option<Battery> {
    let mut status = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut status) }.ok()?;
    read(&status, saver)
}

fn read(status: &SYSTEM_POWER_STATUS, saver: bool) -> Option<Battery> {
    const NONE: u8 = 128;
    const UNKNOWN: u8 = 255;
    // "Unknown" has the bit of "none" too, and without a percentage there is nothing to show anyway.
    if status.BatteryFlag & NONE != 0 || status.BatteryLifePercent == UNKNOWN {
        return None;
    }
    Some(Battery { percent: status.BatteryLifePercent.min(100), plugged: status.ACLineStatus == 1, saver })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_computer_without_a_battery_shows_none() {
        let status = |flag, percent, line| SYSTEM_POWER_STATUS {
            BatteryFlag: flag,
            BatteryLifePercent: percent,
            ACLineStatus: line,
            ..Default::default()
        };
        assert_eq!(read(&status(128, 255, 1), false), None);
        assert_eq!(read(&status(255, 255, 255), false), None);
        assert_eq!(read(&status(0, 255, 0), true), None);
        // Charging and high.
        assert_eq!(read(&status(9, 79, 1), false), Some(Battery { percent: 79, plugged: true, saver: false }));
        assert_eq!(read(&status(2, 12, 0), true), Some(Battery { percent: 12, plugged: false, saver: true }));
    }

    #[test]
    #[ignore = "asks the real battery"]
    fn live() {
        println!("{:?}", now(false));
    }
}
