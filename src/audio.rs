//! Sound: the volume, the devices and the programs that play. A thread of its own, the interface never waits for it.

use barkit::gfx::Image;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::mpsc::{Receiver, Sender, channel};
use windows::Win32::Devices::FunctionDiscovery::{PKEY_Device_DeviceDesc, PKEY_Device_FriendlyName};
use windows::Win32::Foundation::{CloseHandle, PROPERTYKEY};
use windows::Win32::Media::Audio::Endpoints::*;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;
use windows::Win32::System::Com::*;
use windows::Win32::System::Threading::*;
use windows::core::{GUID, HRESULT, HSTRING, IUnknown, Interface, PCWSTR, PWSTR, Result, implement, interface};

use barkit::headphones::looks::Look;
use barkit::headphones::models;
pub use barkit::sound::Form;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub form: Form,
    /// The picture of the model, if these are headphones.
    pub look: Option<&'static Look>,
}

/// The class that Bluetooth headphones have. Windows has already told what these are, so an unknown name is fine too.
const HEADPHONES: u32 = 0x240418;

/// What to draw for a sound device.
pub fn look(form: Form, name: &str) -> Option<&'static Look> {
    if form != Form::Headphones {
        return None;
    }
    models::recognize(name, HEADPHONES, None).map(|m| m.look)
}

/// A volume from 0 to 100.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Volume {
    pub level: f32,
    pub muted: bool,
}

/// A program that plays or has just played something.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct App {
    /// The path of the exe, empty for the sounds of Windows.
    pub path: String,
    pub name: String,
    pub volume: Volume,
    pub icon: Option<Image>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sound {
    pub outputs: Vec<Device>,
    pub inputs: Vec<Device>,
    /// Indexes of the chosen ones.
    pub output: Option<usize>,
    pub input: Option<usize>,
    pub volume: Option<Volume>,
    pub microphone: Option<Volume>,
    pub apps: Vec<App>,
}

impl Volume {
    /// Nothing is heard: muted, or turned down to zero.
    pub fn silent(&self) -> bool {
        self.muted || self.level.round() <= 0.0
    }
}

impl Sound {
    pub fn device(&self) -> Option<&Device> {
        self.output.and_then(|i| self.outputs.get(i))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    /// The window has opened or closed. While it is closed only the volume is followed, the taskbar shows it.
    Watch(bool),
    /// How many pixels an icon of a program takes.
    Icons(i32),
    Level(f32),
    /// One notch of the wheel and so on, counted from where the volume really is.
    Nudge(f32),
    ToggleMute,
    MicrophoneLevel(f32),
    ToggleMicrophone,
    Output(String),
    Input(String),
    App(String, f32),
    ToggleApp(String),
    /// Something has changed in Windows.
    Devices,
    Volume,
}

pub struct Audio {
    commands: Sender<Command>,
    states: Receiver<Sound>,
}

impl Audio {
    pub fn new(notify: impl Fn() + Send + 'static) -> Self {
        let (commands, asked) = channel();
        let (answer, states) = channel();
        let own = commands.clone();
        let thread = std::thread::Builder::new().name("sound".into()).stack_size(512 * 1024);
        let _ = thread.spawn(move || {
            let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            if let Ok(mut desk) = Desk::new(own) {
                desk.serve(&asked, |sound| {
                    let sent = answer.send(sound.clone()).is_ok();
                    notify();
                    sent
                });
            }
        });
        Self { commands, states }
    }

    pub fn send(&self, command: Command) {
        let _ = self.commands.send(command);
    }

    /// The newest state, if there is a new one.
    pub fn news(&self) -> Option<Sound> {
        self.states.try_iter().last()
    }
}

/// Keeps only the last of the volumes in a row: while a slider moves they come faster than they are needed.
fn squeeze(commands: Vec<Command>) -> Vec<Command> {
    let mut out: Vec<Command> = Vec::with_capacity(commands.len());
    for command in commands {
        let same = match (out.last(), &command) {
            (Some(Command::Level(_)), Command::Level(_)) => true,
            (Some(Command::MicrophoneLevel(_)), Command::MicrophoneLevel(_)) => true,
            (Some(Command::App(a, _)), Command::App(b, _)) => a == b,
            (Some(Command::Devices), Command::Devices) | (Some(Command::Volume), Command::Volume) => true,
            _ => false,
        };
        if same {
            out.pop();
        }
        out.push(command);
    }
    out
}

struct Desk {
    own: Sender<Command>,
    devices: IMMDeviceEnumerator,
    /// Somebody looks at the window.
    open: bool,
    watch: Option<(IMMNotificationClient, Vec<(IAudioEndpointVolume, IAudioEndpointVolumeCallback)>)>,
    /// Names and icons of programs: reading them from the exe takes longer than everything else.
    known: BTreeMap<String, (String, Option<Image>)>,
    icon: i32,
    sound: Sound,
}

impl Desk {
    fn new(own: Sender<Command>) -> Result<Self> {
        let devices = unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)? };
        Ok(Self { own, devices, open: false, watch: None, known: BTreeMap::new(), icon: 24, sound: Sound::default() })
    }

    fn serve(&mut self, commands: &Receiver<Command>, tell: impl Fn(&Sound) -> bool) {
        while let Ok(first) = commands.recv() {
            let all = squeeze(std::iter::once(first).chain(commands.try_iter()).collect());
            let moved = all.contains(&Command::Devices);
            let whole = all.iter().any(|c| matches!(c, Command::Output(_) | Command::Input(_) | Command::Watch(true)))
                || moved && (self.open || self.sound.outputs.is_empty());
            let programs = all.iter().any(|c| matches!(c, Command::App(..) | Command::ToggleApp(_)));
            for command in all {
                // A device may go away at any moment, then there is simply nothing to do.
                let _ = self.act(command);
            }
            let before = self.sound.clone();
            if whole {
                // The lists take a tenth of a second, and the slider must not wait for them.
                self.read_volumes();
                if before != self.sound && !tell(&self.sound) {
                    return;
                }
                self.look();
            } else if programs {
                self.read_apps();
            } else if moved {
                self.follow();
            }
            self.read_volumes();
            if (whole || before != self.sound) && !tell(&self.sound) {
                return;
            }
        }
    }

    fn act(&mut self, command: Command) -> Result<()> {
        let volume =
            |flow| -> Result<IAudioEndpointVolume> { unsafe { self.default(flow)?.Activate(CLSCTX_ALL, None) } };
        let nobody = std::ptr::null();
        unsafe {
            match command {
                Command::Watch(open) => {
                    self.open = open;
                    self.follow();
                }
                Command::Icons(size) => {
                    if std::mem::replace(&mut self.icon, size) != size {
                        self.known.clear();
                    }
                }
                Command::Level(level) => set(&volume(eRender)?, level)?,
                Command::Nudge(by) => {
                    let volume = volume(eRender)?;
                    let now = volume.GetMasterVolumeLevelScalar()? * 100.0;
                    set(&volume, stepped(now, by))?;
                }
                Command::ToggleMute => {
                    let volume = volume(eRender)?;
                    volume.SetMute(!volume.GetMute()?.as_bool(), nobody)?;
                }
                Command::MicrophoneLevel(level) => set(&volume(eCapture)?, level)?,
                Command::ToggleMicrophone => {
                    let volume = volume(eCapture)?;
                    volume.SetMute(!volume.GetMute()?.as_bool(), nobody)?;
                }
                Command::Output(id) | Command::Input(id) => {
                    let policy: IPolicyConfig = CoCreateInstance(&POLICY_CONFIG, None, CLSCTX_ALL)?;
                    let id = HSTRING::from(id);
                    for role in [eConsole, eMultimedia, eCommunications] {
                        policy.set_default_endpoint(PCWSTR(id.as_ptr()), role).ok()?;
                    }
                }
                Command::App(path, level) => {
                    self.each_session(&path, |volume| {
                        let _ = volume.SetMasterVolume((level / 100.0).clamp(0.0, 1.0), nobody);
                        let _ = volume.SetMute(false, nobody);
                    })?;
                }
                Command::ToggleApp(path) => {
                    let muted = self.sound.apps.iter().any(|a| a.path == path && a.volume.muted);
                    self.each_session(&path, |volume| drop(volume.SetMute(!muted, nobody)))?;
                }
                Command::Devices | Command::Volume => {}
            }
        }
        Ok(())
    }

    fn default(&self, flow: EDataFlow) -> Result<IMMDevice> {
        unsafe { self.devices.GetDefaultAudioEndpoint(flow, eMultimedia) }
    }

    /// Listens to the devices that are the default ones now.
    fn follow(&mut self) {
        unsafe {
            if let Some((client, volumes)) = self.watch.take() {
                let _ = self.devices.UnregisterEndpointNotificationCallback(&client);
                for (volume, callback) in volumes {
                    let _ = volume.UnregisterControlChangeNotify(&callback);
                }
            }
            let client: IMMNotificationClient = Ear(self.own.clone()).into();
            let _ = self.devices.RegisterEndpointNotificationCallback(&client);
            let listen = |flow| -> Result<_> {
                let volume: IAudioEndpointVolume = self.default(flow)?.Activate(CLSCTX_ALL, None)?;
                let callback: IAudioEndpointVolumeCallback = Ear(self.own.clone()).into();
                volume.RegisterControlChangeNotify(&callback)?;
                Ok((volume, callback))
            };
            let flows: &[EDataFlow] = if self.open { &[eRender, eCapture] } else { &[eRender] };
            let volumes = flows.iter().filter_map(|flow| listen(*flow).ok()).collect();
            self.watch = Some((client, volumes));
        }
    }

    /// Devices and programs from the beginning.
    fn look(&mut self) {
        (self.sound.outputs, self.sound.output) = self.list(eRender).unwrap_or_default();
        (self.sound.inputs, self.sound.input) = self.list(eCapture).unwrap_or_default();
        if self.watch.is_some() {
            // The volume has to be listened to on the device that is the default one now.
            self.follow();
        }
        self.sound.apps = self.apps().unwrap_or_default();
    }

    fn read_volumes(&mut self) {
        let read = |flow| -> Result<Volume> {
            unsafe {
                let volume: IAudioEndpointVolume = self.default(flow)?.Activate(CLSCTX_ALL, None)?;
                Ok(Volume { level: volume.GetMasterVolumeLevelScalar()? * 100.0, muted: volume.GetMute()?.as_bool() })
            }
        };
        let (volume, microphone) = (read(eRender).ok(), read(eCapture).ok());
        (self.sound.volume, self.sound.microphone) = (volume, microphone);
    }

    /// The programs are in the list already, only their volume may have changed.
    fn read_apps(&mut self) {
        let Ok(sessions) = self.sessions() else { return };
        for app in &mut self.sound.apps {
            let session = sessions.iter().find(|(path, _)| *path == app.path);
            if let Some(volume) = session.and_then(|(_, s)| volume_of(&s.cast().ok()?).ok()) {
                app.volume = volume;
            }
        }
    }

    fn list(&self, flow: EDataFlow) -> Result<(Vec<Device>, Option<usize>)> {
        unsafe {
            let all = self.devices.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE)?;
            let mut devices = Vec::new();
            for i in 0..all.GetCount()? {
                let device = all.Item(i)?;
                let id = text(device.GetId()?);
                let kind = number(&device, &PKEY_AudioEndpoint_FormFactor).unwrap_or(0) as i32;
                let form = match EndpointFormFactor(kind) {
                    _ if flow == eCapture => Form::Microphone,
                    f if [Headphones, Headset].contains(&f) => Form::Headphones,
                    f if f == DigitalAudioDisplayDevice => Form::Screen,
                    _ => Form::Speakers,
                };
                let whole = property(&device, &PKEY_Device_FriendlyName).unwrap_or_default();
                let part = property(&device, &PKEY_Device_DeviceDesc).unwrap_or_default();
                let name = short_name(&whole, &part);
                devices.push(Device { id, look: look(form, &name), name, form });
            }
            let default = self.default(flow).and_then(|d| d.GetId()).map(text).unwrap_or_default();
            let chosen = devices.iter().position(|d| d.id == default);
            Ok((devices, chosen))
        }
    }

    fn sessions(&self) -> Result<Vec<(String, IAudioSessionControl2)>> {
        unsafe {
            let manager: IAudioSessionManager2 = self.default(eRender)?.Activate(CLSCTX_ALL, None)?;
            let all = manager.GetSessionEnumerator()?;
            let mut sessions = Vec::new();
            for i in 0..all.GetCount()? {
                let session: IAudioSessionControl2 = all.GetSession(i)?.cast()?;
                if session.GetState()? == AudioSessionStateExpired {
                    continue;
                }
                // The answer is S_OK for the sounds of Windows and S_FALSE for everybody else.
                let path = if session.IsSystemSoundsSession() == HRESULT(0) {
                    String::new()
                } else {
                    match session.GetProcessId().ok().and_then(path_of) {
                        Some(path) => path,
                        None => continue,
                    }
                };
                sessions.push((path, session));
            }
            Ok(sessions)
        }
    }

    fn each_session(&self, path: &str, mut f: impl FnMut(&ISimpleAudioVolume)) -> Result<()> {
        for (_, session) in self.sessions()?.iter().filter(|(p, _)| p == path) {
            f(&session.cast()?);
        }
        Ok(())
    }

    fn apps(&mut self) -> Result<Vec<App>> {
        let mut apps: Vec<App> = Vec::new();
        for (path, session) in self.sessions()? {
            // A browser has a session for every tab that plays.
            if apps.iter().any(|a| a.path == path) {
                continue;
            }
            let volume = volume_of(&session.cast()?)?;
            let size = self.icon;
            let (name, icon) = self
                .known
                .entry(path.clone())
                .or_insert_with(|| if path.is_empty() { Default::default() } else { crate::exe::look(&path, size) })
                .clone();
            apps.push(App { path, name, volume, icon });
        }
        apps.sort_by_key(|a| (a.path.is_empty(), a.name.to_lowercase()));
        Ok(apps)
    }
}

/// The step lands on round numbers: from 37 five up is 40.
pub fn stepped(level: f32, by: f32) -> f32 {
    let step = by.abs().max(1.0);
    let notch = level / step;
    // The volume comes back from Windows a little off, that is not a reason to make a step shorter.
    let to = if by > 0.0 { (notch + 0.05).floor() + 1.0 } else { (notch - 0.05).ceil() - 1.0 };
    (to * step).clamp(0.0, 100.0)
}

unsafe fn set(volume: &IAudioEndpointVolume, level: f32) -> Result<()> {
    unsafe {
        volume.SetMasterVolumeLevelScalar((level / 100.0).clamp(0.0, 1.0), std::ptr::null())?;
        if level > 0.0 && volume.GetMute()?.as_bool() {
            volume.SetMute(false, std::ptr::null())?;
        }
    }
    Ok(())
}

fn volume_of(volume: &ISimpleAudioVolume) -> Result<Volume> {
    unsafe { Ok(Volume { level: volume.GetMasterVolume()? * 100.0, muted: volume.GetMute()?.as_bool() }) }
}

/// "Headphones (Galaxy Buds2 Pro)" is what Windows calls a device. The model says more than the word before it.
fn short_name(whole: &str, part: &str) -> String {
    let inside = whole.strip_prefix(part).and_then(|rest| rest.trim().strip_prefix('(')?.strip_suffix(')'));
    match inside {
        // Sound cards: "Speakers (Realtek(R) Audio)" and "Digital Output (Realtek(R) Audio)" differ only in the first word.
        Some(model) if !generic(model) => model.trim().to_owned(),
        _ if !part.is_empty() => part.to_owned(),
        _ => whole.to_owned(),
    }
}

fn generic(model: &str) -> bool {
    ["realtek", "high definition audio", "usb audio", "vb-audio"].iter().any(|word| model.to_lowercase().contains(word))
}

fn property(device: &IMMDevice, key: &PROPERTYKEY) -> Option<String> {
    unsafe {
        let value = device.OpenPropertyStore(STGM_READ).ok()?.GetValue(key).ok()?;
        Some(text(PropVariantToStringAlloc(&value).ok()?))
    }
}

fn number(device: &IMMDevice, key: &PROPERTYKEY) -> Option<u32> {
    property(device, key)?.parse().ok()
}

/// A text that Windows has allocated for us.
fn text(from: PWSTR) -> String {
    unsafe {
        let text = from.to_string().unwrap_or_default();
        CoTaskMemFree(Some(from.0 as _));
        text
    }
}

pub fn path_of(process: u32) -> Option<String> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process).ok()?;
        let (mut path, mut size) = ([0u16; 1024], 1024);
        let read = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut size);
        let _ = CloseHandle(process);
        read.ok()?;
        Some(String::from_utf16_lossy(&path[..size as usize]))
    }
}

pub fn file_name(path: &str) -> String {
    Path::new(path).file_stem().unwrap_or_default().to_string_lossy().into_owned()
}

/// Hears that something has changed and passes it on. Windows calls it from its own threads.
#[implement(IMMNotificationClient, IAudioEndpointVolumeCallback)]
struct Ear(Sender<Command>);

impl IMMNotificationClient_Impl for Ear_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
        let _ = self.0.send(Command::Devices);
        Ok(())
    }

    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }

    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }

    fn OnDefaultDeviceChanged(&self, _: EDataFlow, role: ERole, _: &PCWSTR) -> Result<()> {
        if role == eMultimedia {
            let _ = self.0.send(Command::Devices);
        }
        Ok(())
    }

    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> {
        Ok(())
    }
}

impl IAudioEndpointVolumeCallback_Impl for Ear_Impl {
    fn OnNotify(&self, _: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
        let _ = self.0.send(Command::Volume);
        Ok(())
    }
}

/// Windows has no public way to choose the default device. Every program that can do it uses this interface,
/// it has not changed since Windows 7.
const POLICY_CONFIG: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

#[interface("f8679f50-850a-41cf-9c72-430f290290c8")]
unsafe trait IPolicyConfig: IUnknown {
    fn get_mix_format(&self) -> HRESULT;
    fn get_device_format(&self) -> HRESULT;
    fn reset_device_format(&self) -> HRESULT;
    fn set_device_format(&self) -> HRESULT;
    fn get_processing_period(&self) -> HRESULT;
    fn set_processing_period(&self) -> HRESULT;
    fn get_share_mode(&self) -> HRESULT;
    fn set_share_mode(&self) -> HRESULT;
    fn get_property_value(&self) -> HRESULT;
    fn set_property_value(&self) -> HRESULT;
    fn set_default_endpoint(&self, device: PCWSTR, role: ERole) -> HRESULT;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_land_on_round_numbers() {
        assert_eq!([stepped(37.0, 5.0), stepped(37.0, -5.0)], [40.0, 35.0]);
        assert_eq!([stepped(40.0, 5.0), stepped(40.0, -5.0)], [45.0, 35.0]);
        // What Windows gives back after 40.
        assert_eq!([stepped(39.999, 5.0), stepped(40.001, -5.0)], [45.0, 35.0]);
        assert_eq!([stepped(98.0, 5.0), stepped(3.0, -5.0), stepped(100.0, 5.0)], [100.0, 0.0, 100.0]);
    }

    #[test]
    fn zero_is_as_silent_as_muted() {
        let silent = |level, muted| Volume { level, muted }.silent();
        assert_eq!([silent(0.0, false), silent(0.4, false), silent(50.0, true)], [true; 3]);
        assert!(!silent(1.0, false));
    }

    #[test]
    fn only_the_last_volume_counts() {
        use Command::*;
        let app = |name: &str, level| App(name.into(), level);
        let all = vec![Level(1.0), Level(2.0), ToggleMute, Level(3.0), app("a", 1.0), app("a", 2.0), app("b", 1.0)];
        assert_eq!(squeeze(all), [Level(2.0), ToggleMute, Level(3.0), app("a", 2.0), app("b", 1.0)]);
        // Every notch counts.
        assert_eq!(squeeze(vec![Nudge(5.0), Nudge(5.0)]).len(), 2);
    }

    #[test]
    fn only_headphones_have_a_picture() {
        let name = |form, name| look(form, name).map(|l| l.name);
        assert_eq!(name(Form::Headphones, "Galaxy Buds2 Pro #3"), Some("buds2-pro"));
        assert_eq!(name(Form::Headphones, "Realtek HD Audio"), Some("over-ear"));
        assert_eq!(
            (name(Form::Speakers, "Galaxy Buds2 Pro"), name(Form::Microphone, "Galaxy Buds2 Pro")),
            (None, None)
        );
    }

    #[test]
    fn devices_are_called_by_their_model() {
        assert_eq!(short_name("Наушники (Galaxy Buds2 Pro)", "Наушники"), "Galaxy Buds2 Pro");
        assert_eq!(short_name("Speakers (Realtek(R) Audio)", "Speakers"), "Speakers");
        assert_eq!(short_name("CABLE Input (VB-Audio Virtual Cable)", "CABLE Input"), "CABLE Input");
        assert_eq!(short_name("HP 24es (NVIDIA High Definition Audio)", "HP 24es"), "HP 24es");
        assert_eq!(short_name("Something", ""), "Something");
    }

    /// Reads the real devices, changes nothing.
    ///   cargo test --lib live -- --ignored --nocapture
    #[test]
    #[ignore = "asks the real sound system"]
    fn live() {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let mut desk = Desk::new(channel().0).unwrap();
        let time = std::time::Instant::now();
        desk.look();
        desk.read_volumes();
        let first = time.elapsed();
        let time = std::time::Instant::now();
        desk.look();
        desk.read_volumes();
        println!("first {first:?}, then {:?}", time.elapsed());
        let s = &desk.sound;
        println!("{:#?}\n{:#?}\nout {:?} in {:?}", s.outputs, s.inputs, s.output, s.input);
        println!("{:?} {:?}", s.volume, s.microphone);
        s.apps.iter().for_each(|a| println!("{} {:?} icon {}", a.name, a.volume, a.icon.is_some()));
    }
}
