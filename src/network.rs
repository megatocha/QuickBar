//! What the computer is connected to. Networks are chosen in the list of Windows itself: it knows how to ask
//! for passwords, certificates and logins, and there is nothing to gain from doing it again.

use std::sync::mpsc::{Receiver, Sender, channel};
use windows::Devices::Radios::{Radio, RadioKind, RadioState};
use windows::Networking::Connectivity::{
    NetworkConnectivityLevel, NetworkInformation, NetworkStatusChangedEventHandler,
};
use windows::Networking::NetworkOperators::{
    NetworkOperatorTetheringManager, TetheringCapability, TetheringOperationStatus, TetheringOperationalState,
};
use windows::Win32::System::Com::*;
use windows::core::w;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Reach {
    #[default]
    None,
    /// Connected, but there is no internet behind it.
    Local,
    Internet,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Network {
    pub name: String,
    pub reach: Reach,
    /// Now through Wi-Fi: how good the signal is, up to 5.
    pub bars: Option<u8>,
    /// Whether Wi-Fi is turned on, if the computer has it.
    pub wifi: Option<bool>,
    /// Whether this computer shares its internet, if it can.
    pub hotspot: Option<bool>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Command {
    Look,
    Wifi(bool),
    Hotspot(bool),
}

pub struct Networks {
    commands: Sender<Command>,
    states: Receiver<Network>,
}

impl Networks {
    pub fn new(notify: impl Fn() + Send + 'static) -> Self {
        let (commands, asked) = channel();
        let (answer, states) = channel();
        let own: Sender<Command> = commands.clone();
        let thread = std::thread::Builder::new().name("network".into()).stack_size(512 * 1024);
        let _ = thread.spawn(move || {
            let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            let _ = NetworkInformation::NetworkStatusChanged(&NetworkStatusChangedEventHandler::new(move |_| {
                let _ = own.send(Command::Look);
                Ok(())
            }));
            while let Ok(first) = asked.recv() {
                for command in std::iter::once(first).chain(asked.try_iter()) {
                    match command {
                        Command::Look => {}
                        Command::Wifi(on) => {
                            let state = if on { RadioState::On } else { RadioState::Off };
                            let _ = radio().map(|r| r.SetStateAsync(state).and_then(|done| done.join()));
                        }
                        // The page of Windows tells what is missing: Wi-Fi is off, or there is nothing to share.
                        Command::Hotspot(on) if !share(on) => {
                            barkit::shell::open(w!("ms-settings:network-mobilehotspot"));
                        }
                        Command::Hotspot(_) => {}
                    }
                }
                if answer.send(look()).is_err() {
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

    pub fn news(&self) -> Option<Network> {
        self.states.try_iter().last()
    }
}

fn radio() -> Option<Radio> {
    Radio::GetRadiosAsync().ok()?.join().ok()?.into_iter().find(|r| r.Kind() == Ok(RadioKind::WiFi))
}

/// None without internet, without Wi-Fi or if it is forbidden.
fn sharing() -> Option<NetworkOperatorTetheringManager> {
    let profile = NetworkInformation::GetInternetConnectionProfile().ok()?;
    let able = NetworkOperatorTetheringManager::GetTetheringCapabilityFromConnectionProfile(&profile).ok()?;
    let manager = || NetworkOperatorTetheringManager::CreateFromConnectionProfile(&profile).ok();
    (able == TetheringCapability::Enabled).then(manager).flatten()
}

/// Turns the hotspot on with the name and the password that Windows has for it. Takes a few seconds.
fn share(on: bool) -> bool {
    let Some(manager) = sharing() else { return false };
    let done = if on { manager.StartTetheringAsync() } else { manager.StopTetheringAsync() };
    let status = done.and_then(|done| done.join()).and_then(|result| result.Status());
    matches!(status, Ok(TetheringOperationStatus::Success | TetheringOperationStatus::AlreadyOn))
}

fn look() -> Network {
    let wifi = radio().map(|r| r.State() == Ok(RadioState::On));
    let Ok(profile) = NetworkInformation::GetInternetConnectionProfile() else {
        return Network { wifi, ..Default::default() };
    };
    let reach = match profile.GetNetworkConnectivityLevel() {
        Ok(NetworkConnectivityLevel::InternetAccess) => Reach::Internet,
        Ok(NetworkConnectivityLevel::None) | Err(_) => Reach::None,
        _ => Reach::Local,
    };
    let bars = profile
        .IsWlanConnectionProfile()
        .unwrap_or(false)
        .then(|| profile.GetSignalBars().and_then(|bars| bars.Value()).unwrap_or(0));
    let hotspot = sharing().map(|m| m.TetheringOperationalState() == Ok(TetheringOperationalState::On));
    Network { name: profile.ProfileName().map(|n| n.to_string_lossy()).unwrap_or_default(), reach, bars, wifi, hotspot }
}

#[cfg(test)]
mod tests {
    #[test]
    #[ignore = "asks the real network"]
    fn live() {
        println!("{:?}", super::look());
    }
}
