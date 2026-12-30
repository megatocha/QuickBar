//! Brightness of an external monitor over DDC/CI: the same thing its own buttons change.

use std::time::Duration;
use windows::Win32::Devices::Display::*;
use windows::Win32::Foundation::*;

/// Where monitors keep the brightness. Almost all of them use the first one; the other two were found by
/// Twinkle Tray on those that don't.
const CODES: [u8; 3] = [0x10, 0x13, 0x6B];
/// A cable picks up noise, and a message gets garbled. The next one usually comes through.
const ATTEMPTS: usize = 3;
const PAUSE: Duration = Duration::from_millis(50);

pub struct Ddc {
    handle: Handle,
    code: u8,
    max: u32,
}

/// Owned by one thread at a time, but it is made in another one.
pub struct Handle(HANDLE);

unsafe impl Send for Handle {}

impl Handle {
    pub fn new(handle: HANDLE) -> Self {
        Self(handle)
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        let _ = unsafe { DestroyPhysicalMonitor(self.0) };
    }
}

impl Ddc {
    /// Finds where this monitor keeps the brightness. On a failure gives the handle back, to try later. If there is
    /// no monitor behind it, trying again is of no use, and nothing comes back.
    pub fn open(handle: Handle) -> Result<Self, Option<Handle>> {
        let found = CODES.into_iter().find_map(|code| get(handle.0, code).map(|(_, max)| (code, max)));
        match found {
            Some((code, max)) => Ok(Self { handle, code, max: max.max(1) }),
            None => {
                let empty = unsafe { GetLastError() }.0 == ERROR_GRAPHICS_INVALID_PHYSICAL_MONITOR_HANDLE.0 as u32;
                Err((!empty).then_some(handle))
            }
        }
    }

    /// In percent of what the monitor can.
    pub fn read(&self) -> Option<f32> {
        get(self.handle.0, self.code).map(|(level, _)| (level as f32 * 100.0 / self.max as f32).min(100.0))
    }

    pub fn write(&self, percent: f32) -> bool {
        let level = (percent * self.max as f32 / 100.0).round() as u32;
        attempt(|| unsafe { SetVCPFeature(self.handle.0, self.code, level) != 0 })
    }
}

/// The current value and the largest one.
fn get(handle: HANDLE, code: u8) -> Option<(u32, u32)> {
    let (mut level, mut max) = (0, 0);
    let read = || unsafe { GetVCPFeatureAndVCPFeatureReply(handle, code, None, &mut level, Some(&mut max)) != 0 };
    // Some answer about a code they don't have with a zero maximum.
    (attempt(read) && max > 0).then_some((level, max))
}

fn attempt(mut run: impl FnMut() -> bool) -> bool {
    for i in 0..ATTEMPTS {
        if i > 0 {
            std::thread::sleep(PAUSE);
        }
        if run() {
            return true;
        }
        if !noise(unsafe { GetLastError() }) {
            return false;
        }
    }
    false
}

/// The message was lost on the way, as opposed to a monitor that can't or is gone.
fn noise(error: WIN32_ERROR) -> bool {
    [
        ERROR_GRAPHICS_I2C_ERROR_TRANSMITTING_DATA,
        ERROR_GRAPHICS_I2C_ERROR_RECEIVING_DATA,
        ERROR_GRAPHICS_DDCCI_INVALID_DATA,
        ERROR_GRAPHICS_DDCCI_MONITOR_RETURNED_INVALID_TIMING_STATUS_BYTE,
        ERROR_GRAPHICS_DDCCI_INVALID_MESSAGE_COMMAND,
        ERROR_GRAPHICS_DDCCI_INVALID_MESSAGE_LENGTH,
        ERROR_GRAPHICS_DDCCI_INVALID_MESSAGE_CHECKSUM,
    ]
    .iter()
    .any(|e| e.0 as u32 == error.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nobody_waits_for_an_empty_handle() {
        // Windows numbers the monitors of a program from zero, and there are never so many.
        assert!(matches!(Ddc::open(Handle::new(HANDLE(0xBAD0 as _))), Err(None)));
    }
}
