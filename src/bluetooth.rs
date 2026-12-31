//! Bluetooth: the adapter, the paired devices and connecting them. A thread of its own.
//!
//! Windows has no public "connect" for a paired device. For everything that plays sound there is a documented
//! request to the audio driver, the same one the Windows settings use. Mice, keyboards and gamepads connect by themselves.

use barkit::bluetooth::{battery, records};
use barkit::headphones::looks::Look;
use barkit::headphones::models;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};
use windows::Devices::Radios::{Radio, RadioKind, RadioState};
use windows::Win32::Foundation::ERROR_MORE_DATA;
use windows::Win32::Media::Audio::*;
use windows::Win32::Media::KernelStreaming::*;
use windows::Win32::System::Com::*;
use windows::core::{HSTRING, Result};

/// How long headphones may take to connect.
const PATIENCE: Duration = Duration::from_secs(12);
const LOOK_AGAIN: Duration = Duration::from_millis(500);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Other,
    Headphones,
    Computer,
    Phone,
    Keyboard,
    Mouse,
    Gamepad,
}

impl Kind {
    /// The class of a device: the major one is in the bits 8 to 12, the minor one in the bits 2 to 7.
    pub fn of(class: u32) -> Self {
        let minor = class >> 2 & 0x3F;
        match class >> 8 & 0x1F {
            1 => Self::Computer,
            2 => Self::Phone,
            4 => Self::Headphones,
            5 if minor & 0x30 == 0x10 => Self::Keyboard,
            5 if minor & 0x30 == 0x20 => Self::Mouse,
            5 if matches!(minor & 0xF, 1 | 2) => Self::Gamepad,
            _ => Self::Other,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Link {
    #[default]
    Off,
    /// Somebody has asked for it, and it takes seconds.
    Busy,
    On,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Device {
    pub address: u64,
    pub name: String,
    pub kind: Kind,
    /// The picture of the model, if these are headphones.
    pub look: Option<&'static Look>,
    pub link: Link,
    pub battery: Option<u8>,
}

impl Device {
    /// Whether a click can connect it.
    pub fn obeys(&self) -> bool {
        self.kind == Kind::Headphones
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bluetooth {
    /// None when there is no adapter.
    pub on: Option<bool>,
    pub devices: Vec<Device>,
}

impl Bluetooth {
    /// The one worth showing on the button.
    pub fn connected(&self) -> Option<&Device> {
        let on = |d: &&Device| d.link == Link::On;
        self.devices.iter().filter(on).find(|d| d.obeys()).or_else(|| self.devices.iter().find(on))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Command {
    Look,
    Power(bool),
    Connect(u64, bool),
}

pub struct Radios {
    commands: Sender<Command>,
    states: Receiver<Bluetooth>,
}

impl Radios {
    pub fn new(notify: impl Fn() + Send + 'static) -> Self {
        let (commands, asked) = channel();
        let (answer, states) = channel();
        let thread = std::thread::Builder::new().name("bluetooth".into()).stack_size(512 * 1024);
        let _ = thread.spawn(move || {
            let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            serve(&asked, |state| {
                let sent = answer.send(state).is_ok();
                notify();
                sent
            });
        });
        Self { commands, states }
    }

    pub fn send(&self, command: Command) {
        let _ = self.commands.send(command);
    }

    pub fn news(&self) -> Option<Bluetooth> {
        self.states.try_iter().last()
    }
}

/// What was asked for and has not happened yet.
struct Wish {
    address: u64,
    on: bool,
    until: Instant,
}

fn serve(commands: &Receiver<Command>, tell: impl Fn(Bluetooth) -> bool) {
    let mut wishes: Vec<Wish> = Vec::new();
    loop {
        // It wakes up by itself only while a device is connecting.
        let command = if wishes.is_empty() {
            commands.recv().map_err(|_| RecvTimeoutError::Disconnected)
        } else {
            commands.recv_timeout(LOOK_AGAIN)
        };
        match command {
            Err(RecvTimeoutError::Disconnected) => return,
            Ok(Command::Power(on)) => {
                if let Some(radio) = radio() {
                    let state = if on { RadioState::On } else { RadioState::Off };
                    let _ = radio.SetStateAsync(state).and_then(|done| done.join());
                }
            }
            Ok(Command::Connect(address, on)) => {
                wishes.retain(|w| w.address != address);
                wishes.push(Wish { address, on, until: Instant::now() + PATIENCE });
                // The driver answers only when the device does.
                std::thread::spawn(move || {
                    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
                    let _ = connect(address, on);
                });
            }
            Ok(Command::Look) | Err(RecvTimeoutError::Timeout) => {}
        }
        let mut state = Bluetooth { on: radio().map(|r| r.State() == Ok(RadioState::On)), devices: devices() };
        wishes.retain(|w| {
            let now = state.devices.iter().any(|d| d.address == w.address && d.link == Link::On);
            now != w.on && Instant::now() < w.until
        });
        for device in &mut state.devices {
            if wishes.iter().any(|w| w.address == device.address) {
                device.link = Link::Busy;
            }
        }
        if !tell(state) {
            return;
        }
    }
}

fn radio() -> Option<Radio> {
    let all = Radio::GetRadiosAsync().ok()?.join().ok()?;
    all.into_iter().find(|r| r.Kind() == Ok(RadioKind::Bluetooth))
}

/// Nothing for speakers: their names may be the same as the ones of headphones.
pub fn look(class: u32, name: &str) -> Option<&'static Look> {
    if Kind::of(class) != Kind::Headphones {
        return None;
    }
    models::recognize(name, class, None).map(|m| m.look)
}

/// Paired devices, connected ones first.
fn devices() -> Vec<Device> {
    let known = barkit::bluetooth::devices(true).into_iter().map(|d| Device {
        address: d.address,
        name: d.name.trim().to_owned(),
        kind: Kind::of(d.class),
        look: look(d.class, &d.name),
        link: if d.connected { Link::On } else { Link::Off },
        battery: d.connected.then(|| records(d.address).find_map(|record| battery(&record))).flatten(),
    });
    let mut all: Vec<_> = known.filter(|d| !d.name.is_empty()).collect();
    all.sort_by_key(|d| (d.link == Link::Off, d.name.to_lowercase()));
    all
}

/// Asks every audio driver of the device: music and calls have one each.
fn connect(address: u64, on: bool) -> Result<()> {
    let property = if on { KSPROPERTY_ONESHOT_RECONNECT } else { KSPROPERTY_ONESHOT_DISCONNECT };
    let request = KSIDENTIFIER {
        Anonymous: KSIDENTIFIER_0 {
            Anonymous: KSIDENTIFIER_0_0 { Set: KSPROPSETID_BtAudio, Id: property.0 as u32, Flags: KSPROPERTY_TYPE_GET },
        },
    };
    for control in drivers(address)? {
        let mut returned = 0;
        let size = size_of::<KSIDENTIFIER>() as u32;
        let asked = unsafe { control.KsProperty(&request, size, std::ptr::null_mut(), 0, &mut returned) };
        debug_assert!(asked.as_ref().err().is_none_or(|e| e.code() != ERROR_MORE_DATA.to_hresult()));
    }
    Ok(())
}

fn drivers(address: u64) -> Result<Vec<IKsControl>> {
    let address = format!("{address:012x}");
    let mut found = Vec::new();
    let mut seen = Vec::new();
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        // Those that are not connected are "unplugged".
        let all = devices.EnumAudioEndpoints(eAll, DEVICE_STATE(DEVICE_STATEMASK_ALL))?;
        for i in 0..all.GetCount()? {
            let mut one = || -> Result<()> {
                let topology: IDeviceTopology = all.Item(i)?.Activate(CLSCTX_ALL, None)?;
                let id = topology.GetConnector(0)?.GetDeviceIdConnectedTo()?;
                let driver = HSTRING::from(id.to_string().unwrap_or_default());
                CoTaskMemFree(Some(id.0 as _));
                if driver.to_string_lossy().to_lowercase().contains(&address) && !seen.contains(&driver) {
                    found.push(devices.GetDevice(&driver)?.Activate(CLSCTX_ALL, None)?);
                    seen.push(driver);
                }
                Ok(())
            };
            let _ = one();
        }
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_come_from_the_class() {
        assert_eq!(Kind::of(0x240404), Kind::Headphones);
        assert_eq!(Kind::of(0x5A020C), Kind::Phone);
        assert_eq!(Kind::of(0x002540), Kind::Keyboard);
        assert_eq!(Kind::of(0x002580), Kind::Mouse);
        assert_eq!(Kind::of(0x002508), Kind::Gamepad);
        assert_eq!(Kind::of(0), Kind::Other);
    }

    #[test]
    fn headphones_go_first_on_the_button() {
        let device = |name: &str, kind, link| Device { name: name.into(), kind, link, ..Default::default() };
        let devices = vec![
            device("Mouse", Kind::Mouse, Link::On),
            device("Old", Kind::Headphones, Link::Off),
            device("Buds", Kind::Headphones, Link::On),
        ];
        let name = |b: &Bluetooth| b.connected().map(|d| d.name.clone());
        assert_eq!(name(&Bluetooth { on: Some(true), devices: devices.clone() }).unwrap(), "Buds");
        assert_eq!(name(&Bluetooth { on: Some(true), devices: devices[..2].to_vec() }).unwrap(), "Mouse");
        assert_eq!(name(&Bluetooth::default()), None);
    }

    #[test]
    fn only_headphones_have_a_picture() {
        let name = |class, name| look(class, name).map(|l| l.name);
        assert_eq!(name(0x240404, "Galaxy Buds2 Pro"), Some("buds2-pro"));
        assert_eq!(name(0x240418, "Something new"), Some("over-ear"));
        assert_eq!((name(0x240414, "JBL Flip 6"), name(0x5A020C, "Galaxy S25")), (None, None));
    }

    /// Reads real devices and finds their drivers, asks for nothing.
    #[test]
    #[ignore = "asks the real adapter"]
    fn live() {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let time = Instant::now();
        println!("on {:?} in {:?}", radio().map(|r| r.State()), time.elapsed());
        let time = Instant::now();
        let all = devices();
        println!("{} devices in {:?}", all.len(), time.elapsed());
        for d in all {
            let drivers = drivers(d.address).map_or(0, |d| d.len());
            println!("{} {:?} {:?} {:?} drivers {drivers}", d.name, d.kind, d.link, d.battery);
        }
    }
}
