//! What the round buttons switch in Windows.
//!
//! Do not disturb, the night light, the energy saver and the airplane mode have no public interface. They are done the
//! way other open programs do it, and they only ever change what Windows would change itself.

use barkit::shell;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{SystemTime, UNIX_EPOCH};
use windows::Win32::Foundation::{ERROR_SUCCESS, HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::*;
use windows::Win32::System::Power::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::SystemServices::GUID_POWER_SAVING_STATUS;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{GUID, HRESULT, HSTRING, IUnknown, PCWSTR, PWSTR, Result, interface, w};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct States {
    pub quiet: bool,
    pub night: bool,
    pub dark: bool,
    pub airplane: bool,
    /// The radios have just been switched.
    pub flown: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Look,
    Quiet(bool),
    Night(bool),
    Dark(bool),
    Saver(bool),
    Airplane(bool),
}

/// A thread of its own: do not disturb lives in another process, and a new theme is told to every window.
pub struct Switches {
    commands: Sender<Command>,
    states: Receiver<States>,
}

impl Switches {
    pub fn new(notify: impl Fn() + Send + 'static) -> Self {
        let (commands, asked) = channel();
        let (answer, states) = channel();
        let thread = std::thread::Builder::new().name("switches".into()).stack_size(512 * 1024);
        let _ = thread.spawn(move || {
            let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            while let Ok(first) = asked.recv() {
                let mut flown = false;
                for command in std::iter::once(first).chain(asked.try_iter()) {
                    flown |= matches!(command, Command::Airplane(_));
                    match command {
                        Command::Look => {}
                        Command::Quiet(on) => set_quiet(on),
                        Command::Night(on) => set_night(on),
                        Command::Dark(on) => set_dark(on),
                        // What didn't work here works there.
                        Command::Saver(on) if !set_saver(on) => shell::open(w!("ms-settings:batterysaver")),
                        Command::Airplane(on) if set_airplane(on).is_err() => {
                            shell::open(w!("ms-settings:network-airplanemode"));
                        }
                        Command::Saver(_) | Command::Airplane(_) => {}
                    }
                }
                let now = States {
                    quiet: quiet().unwrap_or(false),
                    night: night().unwrap_or(false),
                    dark: dark(),
                    airplane: airplane(),
                    flown,
                };
                if answer.send(now).is_err() {
                    return;
                }
                notify();
            }
        });
        Self { commands, states }
    }

    pub fn send(&self, command: Command) {
        let _ = self.commands.send(command);
    }

    pub fn news(&self) -> Option<States> {
        self.states.try_iter().last()
    }
}

// ---------------------------------------------------------------- do not disturb

const QUIET_HOURS: GUID = GUID::from_u128(0xf53321fa_34f8_4b7f_b9a3_361877cb94cf);
const EVERYTHING: &str = "Microsoft.QuietHoursProfile.Unrestricted";
const PRIORITY: &str = "Microsoft.QuietHoursProfile.PriorityOnly";

#[interface("6bff4732-81ec-4ffb-ae67-b6c1bc29631f")]
unsafe trait IQuietHoursSettings: IUnknown {
    fn user_selected_profile(&self, profile: *mut PWSTR) -> HRESULT;
    fn set_user_selected_profile(&self, profile: PCWSTR) -> HRESULT;
}

fn quiet_hours() -> Result<IQuietHoursSettings> {
    unsafe { CoCreateInstance(&QUIET_HOURS, None, CLSCTX_LOCAL_SERVER) }
}

/// None if this version of Windows does it in some other way.
pub fn quiet() -> Option<bool> {
    unsafe {
        let mut profile = PWSTR::null();
        quiet_hours().ok()?.user_selected_profile(&mut profile).ok().ok()?;
        let name = profile.to_string().ok()?;
        CoTaskMemFree(Some(profile.0 as _));
        Some(name != EVERYTHING)
    }
}

pub fn set_quiet(on: bool) {
    let profile = HSTRING::from(if on { PRIORITY } else { EVERYTHING });
    if let Ok(settings) = quiet_hours() {
        let _ = unsafe { settings.set_user_selected_profile(PCWSTR(profile.as_ptr())) };
    }
}

// ---------------------------------------------------------------- night light

const NIGHT: PCWSTR = w!(
    r"Software\Microsoft\Windows\CurrentVersion\CloudStore\Store\DefaultAccount\Current\default$windows.data.bluelightreduction.bluelightreductionstate\windows.data.bluelightreduction.bluelightreductionstate"
);

pub fn night() -> Option<bool> {
    let mut data = [0u8; 256];
    let mut size = data.len() as u32;
    let to = Some(data.as_mut_ptr() as _);
    let read =
        unsafe { RegGetValueW(HKEY_CURRENT_USER, NIGHT, w!("Data"), RRF_RT_REG_BINARY, None, to, Some(&mut size)) };
    (read == ERROR_SUCCESS).then(|| night_on(&data[..size as usize]))
}

pub fn set_night(on: bool) {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let data = night_state(on, now);
    let (bytes, size) = (Some(data.as_ptr() as _), data.len() as u32);
    let _ = unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, NIGHT, w!("Data"), REG_BINARY.0, bytes, size) };
}

/// The state is a record in the Bond format inside of another one. A field that is there only while the light is
/// on makes the inner record two bytes longer.
fn night_on(data: &[u8]) -> bool {
    data.windows(6).skip(4).any(|part| part == [0x43, 0x42, 0x01, 0x00, 0x10, 0x00])
}

fn night_state(on: bool, now: u64) -> Vec<u8> {
    // The time of the change: Windows takes only what is newer than what it has. 100 nanoseconds since 1601.
    let ticks = (now + 11_644_473_600) * 10_000_000;
    let mut inner = vec![0x43, 0x42, 0x01, 0x00];
    if on {
        inner.extend([0x10, 0x00]);
    }
    inner.extend([0xD0, 0x0A, 0x02, 0xC6, 0x14]);
    inner.extend(varint(ticks));
    inner.push(0x00);
    let mut data = vec![0x43, 0x42, 0x01, 0x00, 0x0A, 0x02, 0x01, 0x00, 0x2A, 0x06];
    data.extend(varint(now));
    data.extend([0x2A, 0x2B, 0x0E, inner.len() as u8]);
    data.extend(inner);
    data.extend([0x00; 3]);
    data
}

fn varint(mut value: u64) -> Vec<u8> {
    let mut out = Vec::new();
    while value >= 0x80 {
        out.push(value as u8 | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
    out
}

// ---------------------------------------------------------------- the dark theme

const COLORS: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");

pub fn dark() -> bool {
    shell::registry_number(HKEY_CURRENT_USER, COLORS, w!("AppsUseLightTheme")) == Some(0)
}

pub fn set_dark(on: bool) {
    let light = !on as u32;
    for value in [w!("AppsUseLightTheme"), w!("SystemUsesLightTheme")] {
        let data = Some(&raw const light as _);
        let _ = unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, COLORS, value, REG_DWORD.0, data, 4) };
    }
    // A program that hangs must not hang everybody else.
    unsafe {
        let what = LPARAM(w!("ImmersiveColorSet").0 as isize);
        SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), what, SMTO_ABORTIFHUNG, 200, None);
    }
}

// ---------------------------------------------------------------- the energy saver

/// The first version of Windows where the saver also works with a cable and without a battery.
const NEW_SAVER: u32 = 26_100;

/// What a window has to register for to hear about the saver: 0 is off.
pub fn saver_status() -> GUID {
    const GUID_ENERGY_SAVER_STATUS: GUID = GUID::from_u128(0x550e8400_e29b_41d4_a716_446655440000);
    if shell::Windows::current().build < NEW_SAVER { GUID_POWER_SAVING_STATUS } else { GUID_ENERGY_SAVER_STATUS }
}

#[link(name = "ntdll", kind = "raw-dylib")]
unsafe extern "system" {
    fn NtUpdateWnfStateData(
        name: *const u64,
        data: *const u32,
        size: u32,
        kind: *const GUID,
        scope: *const std::ffi::c_void,
        stamp: u32,
        check: u32,
    ) -> i32;
}

/// The button of Windows publishes the same: WNF_PO_ENERGY_SAVER_OVERRIDE_V2.
pub fn set_saver(on: bool) -> bool {
    const OVERRIDE: u64 = 0x41C6_013D_A3BC_3075;
    if shell::Windows::current().build < NEW_SAVER {
        return false;
    }
    let wanted = if on { 1 } else { 2 };
    unsafe { NtUpdateWnfStateData(&OVERRIDE, &wanted, 4, std::ptr::null(), std::ptr::null(), 0, 0) >= 0 }
}

// ---------------------------------------------------------------- the airplane mode

const RADIO_MANAGEMENT: GUID = GUID::from_u128(0x581333f6_28db_41be_bc7a_ff201f12f3f6);

/// The master switch of all radios. Windows itself remembers which ones were on.
#[interface("db3afbfb-08e6-46c6-aa70-bf9a34c30ab7")]
unsafe trait IRadioManager: IUnknown {
    fn is_supported(&self, supported: *mut u32) -> HRESULT;
    fn radios(&self, list: *mut *mut std::ffi::c_void) -> HRESULT;
    fn state(&self, on: *mut i32, hardware: *mut i32, reason: *mut u32) -> HRESULT;
    /// 1 lets the radios work, 0 is the airplane mode.
    fn set_state(&self, on: i32) -> HRESULT;
}

pub fn airplane() -> bool {
    let key = w!(r"SYSTEM\CurrentControlSet\Control\RadioManagement\SystemRadioState");
    shell::registry_number(HKEY_LOCAL_MACHINE, key, PCWSTR::null()).is_some_and(|v| v != 0)
}

pub fn set_airplane(on: bool) -> Result<()> {
    unsafe {
        let radios: IRadioManager = CoCreateInstance(&RADIO_MANAGEMENT, None, CLSCTX_LOCAL_SERVER)?;
        radios.set_state(!on as i32).ok()
    }
}

// ---------------------------------------------------------------- the rest

/// It holds while the thread that has asked for it is alive, so only the main one may call it.
pub fn set_awake(on: bool) {
    let what = if on { ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED } else { ES_CONTINUOUS };
    unsafe { SetThreadExecutionState(what) };
}

/// Turns the monitors off until the mouse moves.
pub fn screen_off(window: HWND) {
    const OFF: isize = 2;
    let _ = unsafe { PostMessageW(Some(window), WM_SYSCOMMAND, WPARAM(SC_MONITORPOWER as usize), LPARAM(OFF)) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn night_state_looks_like_the_one_of_windows() {
        let on = night_state(true, 1_798_400_000);
        let off = night_state(false, 1_798_400_000);
        assert_eq!((on.len(), off.len()), (43, 41));
        // The places other programs look at.
        assert_eq!((on[18], off[18]), (0x15, 0x13));
        assert_eq!(on[23..25], [0x10, 0x00]);
        assert!(night_on(&on) && !night_on(&off));
        // Never touched since Windows was installed.
        assert!(!night_on(&[0x43, 0x42, 1, 0, 0x0A, 2, 1, 0, 0x2A, 0x2A, 0, 0, 0]));
    }

    #[test]
    #[ignore = "asks the real Windows, changes nothing"]
    fn live() {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        println!("quiet {:?}, night {:?}, dark {}, airplane {}", quiet(), night(), dark(), airplane());
        // As it is: the call goes the whole way and changes nothing.
        println!("radios {:?}", set_airplane(airplane()));
    }
}
