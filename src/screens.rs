//! All monitors and a thread for each of them.
//!
//! A command to a monitor takes about 60 ms, and one that doesn't answer keeps its caller for seconds. So every
//! monitor has a thread of its own, and the interface only leaves the wish there: when several come while the
//! monitor is busy, the last one wins. That is as close to real time as DDC/CI gets.

use crate::ddc::{Ddc, Handle};
use crate::panel::Panel;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use windows::Win32::Devices::Display::*;
use windows::Win32::Foundation::{ERROR_SUCCESS, INVALID_HANDLE_VALUE, LPARAM, RECT};
use windows::Win32::Graphics::Gdi::*;
use windows::core::BOOL;

/// How a monitor gets to a new level.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pace {
    /// At once: somebody is moving the slider.
    Now,
    /// In small steps, within a second or so.
    Glide,
}

pub enum Event {
    /// The monitors that are connected now, from left to right.
    Screens(Vec<Screen>),
    /// The level a monitor has, None if it doesn't answer. The number is `Screen::token`.
    Level(u32, Option<f32>),
}

pub struct Screen {
    /// New after every search: a late answer from before it can't be taken for a fresh one.
    pub token: u32,
    /// The model and the port. Stays the same after a restart.
    pub id: String,
    /// What the monitor calls itself. Empty when it doesn't.
    pub name: String,
    pub built_in: bool,
    /// `HMONITOR`: tells which taskbar stands on it.
    pub monitor: isize,
    pub dial: Dial,
}

/// Turns the brightness of one monitor. Its thread ends together with it.
#[derive(Default)]
pub struct Dial(Arc<Desk>);

impl Dial {
    pub fn set(&self, percent: f32, pace: Pace) {
        self.0.order().level = Some((percent.clamp(0.0, 100.0), pace));
        self.0.bell.notify_one();
    }

    /// Asks what the level is now: it may have been changed with the buttons of the monitor.
    pub fn check(&self) {
        self.0.order().check = true;
        self.0.bell.notify_one();
    }
}

impl Drop for Dial {
    fn drop(&mut self) {
        self.0.order().closed = true;
        self.0.bell.notify_one();
    }
}

/// Where wishes are left for the thread of a monitor.
#[derive(Default)]
struct Desk {
    order: Mutex<Order>,
    bell: Condvar,
}

#[derive(Clone, Copy, Default)]
struct Order {
    level: Option<(f32, Pace)>,
    check: bool,
    closed: bool,
}

impl Desk {
    fn order(&self) -> MutexGuard<'_, Order> {
        self.order.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Sleeps until there is something to do and takes it.
    fn next(&self) -> Order {
        let nothing = |o: &mut Order| o.level.is_none() && !o.check && !o.closed;
        let mut order = self.bell.wait_while(self.order(), nothing).unwrap_or_else(PoisonError::into_inner);
        let taken = *order;
        *order = Order { closed: taken.closed, ..Order::default() };
        taken
    }

    /// Waits, but not longer than until the monitor is gone.
    fn pause(&self, time: Duration) -> bool {
        let wait = self.bell.wait_timeout_while(self.order(), time, |o| !o.closed);
        !wait.unwrap_or_else(PoisonError::into_inner).0.closed
    }
}

/// The search for monitors. It takes a while too, so it also has a thread.
pub struct Screens {
    ask: Sender<()>,
    events: Receiver<Event>,
}

impl Screens {
    /// `notify` is called from other threads when there is something in `events`.
    pub fn new(notify: impl Fn() + Clone + Send + 'static) -> Self {
        let (ask, asked) = channel::<()>();
        let (tell, events) = channel();
        spawn("screens", move || {
            while asked.recv().is_ok() {
                // Several questions in a row need one answer.
                while asked.try_recv().is_ok() {}
                // Nobody answers before the monitors are known.
                let (screens, threads) = find(&tell, &notify);
                if tell.send(Event::Screens(screens)).is_err() {
                    return;
                }
                notify();
                threads.into_iter().for_each(|run| spawn("monitor", run));
            }
        });
        Self { ask, events }
    }

    pub fn look(&self) {
        let _ = self.ask.send(());
    }

    pub fn events(&self) -> impl Iterator<Item = Event> {
        self.events.try_iter()
    }
}

fn spawn(name: &str, run: impl FnOnce() + Send + 'static) {
    let _ = std::thread::Builder::new().name(name.into()).stack_size(256 * 1024).spawn(run);
}

enum Way {
    External(Option<Handle>),
    BuiltIn,
}

enum Device {
    External(Ddc),
    BuiltIn(Panel),
}

impl Device {
    fn read(&self) -> Option<f32> {
        match self {
            Self::External(ddc) => ddc.read(),
            Self::BuiltIn(panel) => panel.read(),
        }
    }

    fn write(&self, percent: f32) -> bool {
        match self {
            Self::External(ddc) => ddc.write(percent),
            Self::BuiltIn(panel) => panel.write(percent),
        }
    }
}

/// A monitor that has just been switched on is silent for a few seconds.
const PATIENCE: [Duration; 4] =
    [Duration::ZERO, Duration::from_millis(500), Duration::from_millis(1500), Duration::from_millis(3000)];

fn open(way: Way, desk: &Desk) -> Option<(Device, f32)> {
    let mut handle = match way {
        Way::BuiltIn => {
            let device = Device::BuiltIn(Panel::open().ok()?);
            return device.read().map(|level| (device, level));
        }
        Way::External(handle) => handle?,
    };
    for time in PATIENCE {
        if !desk.pause(time) {
            return None;
        }
        match Ddc::open(handle) {
            Ok(ddc) => {
                let device = Device::External(ddc);
                return device.read().map(|level| (device, level));
            }
            Err(back) => handle = back?,
        }
    }
    None
}

/// The next stop on the way: fast at first and slower at the end.
fn step(from: f32, to: f32) -> f32 {
    let left = to - from;
    if left.abs() <= 1.0 { to } else { from + left.signum() * (left.abs() * 0.2).clamp(1.0, 8.0) }
}

/// The life of one monitor.
fn serve(token: u32, way: Way, desk: Arc<Desk>, tell: Sender<Event>, notify: impl Fn()) {
    let say = |level| {
        let _ = tell.send(Event::Level(token, level));
        notify();
    };
    let Some((device, mut now)) = open(way, &desk) else { return say(None) };
    say(Some(now));
    loop {
        let order = desk.next();
        if let Some((goal, pace)) = order.level {
            // The last wish is carried out even when the monitor is about to go: the window may close right after it.
            let next = if pace == Pace::Glide && !order.closed { step(now, goal) } else { goal };
            if next.round() != now.round() && !device.write(next) {
                return say(None);
            }
            now = next;
            if next != goal {
                let mut newer = desk.order();
                newer.level = newer.level.or(order.level);
            }
        }
        if order.closed {
            return;
        }
        if order.check {
            match device.read() {
                // Somebody has already asked for another level.
                Some(_) if desk.order().level.is_some() => {}
                Some(level) => {
                    now = level;
                    say(Some(level));
                }
                None => return say(None),
            }
        }
    }
}

// ---------------------------------------------------------------- what is connected

/// A monitor as Windows describes it.
#[derive(Clone, Debug)]
struct Target {
    /// `\\.\DISPLAY1`
    source: String,
    id: String,
    name: String,
    built_in: bool,
}

/// The monitors and what their threads have to do.
fn find(
    tell: &Sender<Event>,
    notify: &(impl Fn() + Clone + Send + 'static),
) -> (Vec<Screen>, Vec<impl FnOnce() + Send + 'static>) {
    static TOKENS: AtomicU32 = AtomicU32::new(0);
    let mut by_source: HashMap<String, Vec<Target>> = HashMap::new();
    for target in targets() {
        by_source.entry(target.source.clone()).or_default().push(target);
    }
    let (mut screens, mut threads) = (Vec::new(), Vec::new());
    for (monitor, source) in monitors() {
        let mut handles = handles(monitor).into_iter();
        // When the picture is mirrored, one place on the desktop has several monitors.
        for target in by_source.remove(&source).unwrap_or_default() {
            let handle = handles.next().flatten();
            let way = if target.built_in { Way::BuiltIn } else { Way::External(handle) };
            let desk = Arc::new(Desk::default());
            let token = TOKENS.fetch_add(1, Ordering::Relaxed);
            let (theirs, tell, notify) = (desk.clone(), tell.clone(), notify.clone());
            threads.push(move || serve(token, way, theirs, tell, notify));
            screens.push(Screen {
                token,
                id: target.id,
                name: target.name,
                built_in: target.built_in,
                monitor: monitor.0 as isize,
                dial: Dial(desk),
            });
        }
    }
    (screens, threads)
}

/// Places on the desktop with their names, from left to right.
fn monitors() -> Vec<(HMONITOR, String)> {
    unsafe extern "system" fn collect(monitor: HMONITOR, _: HDC, _: *mut RECT, list: LPARAM) -> BOOL {
        unsafe { (*(list.0 as *mut Vec<HMONITOR>)).push(monitor) };
        true.into()
    }
    let mut list: Vec<HMONITOR> = Vec::new();
    let _ = unsafe { EnumDisplayMonitors(None, None, Some(collect), LPARAM(&raw mut list as isize)) };
    let mut found: Vec<_> = list
        .into_iter()
        .filter_map(|monitor| {
            let mut info = MONITORINFOEXW::default();
            info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
            let read = unsafe { GetMonitorInfoW(monitor, &raw mut info as _) };
            let place = info.monitorInfo.rcMonitor;
            read.as_bool().then(|| ((place.left, place.top), monitor, text(&info.szDevice)))
        })
        .collect();
    found.sort_by_key(|(place, ..)| *place);
    found.into_iter().map(|(_, monitor, source)| (monitor, source)).collect()
}

/// Handles for DDC/CI. Right after a change some of them may be empty.
fn handles(monitor: HMONITOR) -> Vec<Option<Handle>> {
    unsafe {
        let mut count = 0;
        if GetNumberOfPhysicalMonitorsFromHMONITOR(monitor, &mut count).is_err() || count == 0 {
            return Vec::new();
        }
        let mut list = vec![PHYSICAL_MONITOR::default(); count as usize];
        if GetPhysicalMonitorsFromHMONITOR(monitor, &mut list).is_err() {
            return Vec::new();
        }
        // The structure is packed: its fields can only be copied. The first monitor a program asks for has the handle 0,
        // and it is as good as any other. `Ddc::open` tells it from an empty one.
        let handle = |m: &PHYSICAL_MONITOR| Some(m.hPhysicalMonitor).filter(|h| *h != INVALID_HANDLE_VALUE);
        let handle = |m| handle(m).map(Handle::new);
        list.iter().map(handle).collect()
    }
}

fn targets() -> Vec<Target> {
    let mut paths;
    // Between the two questions a monitor may come or go.
    let mut tries = 0;
    loop {
        let (mut count, mut modes) = (0, 0);
        unsafe {
            if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut count, &mut modes) != ERROR_SUCCESS {
                return Vec::new();
            }
            paths = vec![DISPLAYCONFIG_PATH_INFO::default(); count as usize];
            let mut mode = vec![DISPLAYCONFIG_MODE_INFO::default(); modes as usize];
            let (to, modes_to) = (paths.as_mut_ptr(), mode.as_mut_ptr());
            if QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, &mut count, to, &mut modes, modes_to, None) == ERROR_SUCCESS {
                paths.truncate(count as usize);
                break;
            }
        }
        tries += 1;
        if tries == 3 {
            return Vec::new();
        }
    }
    paths.iter().filter_map(target).collect()
}

fn target(path: &DISPLAYCONFIG_PATH_INFO) -> Option<Target> {
    let mut source = DISPLAYCONFIG_SOURCE_DEVICE_NAME::default();
    source.header = DISPLAYCONFIG_DEVICE_INFO_HEADER {
        r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
        size: size_of_val(&source) as u32,
        adapterId: path.sourceInfo.adapterId,
        id: path.sourceInfo.id,
    };
    let mut target = DISPLAYCONFIG_TARGET_DEVICE_NAME::default();
    target.header = DISPLAYCONFIG_DEVICE_INFO_HEADER {
        r#type: DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
        size: size_of_val(&target) as u32,
        adapterId: path.targetInfo.adapterId,
        id: path.targetInfo.id,
    };
    unsafe {
        if DisplayConfigGetDeviceInfo(&mut source.header) != 0 || DisplayConfigGetDeviceInfo(&mut target.header) != 0 {
            return None;
        }
    }
    let built_in = [
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INTERNAL,
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DISPLAYPORT_EMBEDDED,
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_UDI_EMBEDDED,
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_LVDS,
    ];
    Some(Target {
        source: text(&source.viewGdiDeviceName),
        id: short(&text(&target.monitorDevicePath)),
        name: text(&target.monitorFriendlyDeviceName),
        built_in: built_in.contains(&target.outputTechnology),
    })
}

/// `\\?\DISPLAY#HWP3320#5&32ef5e6e&2&UID4353#{e6f07b5f-...}` without what is the same for all.
fn short(path: &str) -> String {
    let parts: Vec<_> = path.split('#').collect();
    match parts[..] {
        [_, model, port, ..] => format!("{model}#{port}"),
        _ => path.replace(['[', ']'], ""),
    }
}

fn text(wide: &[u16]) -> String {
    let end = wide.iter().position(|c| *c == 0).unwrap_or(wide.len());
    String::from_utf16_lossy(&wide[..end]).trim().into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_short() {
        let path = r"\\?\DISPLAY#HWP3320#5&32ef5e6e&2&UID4353#{e6f07b5f-ee97-4a90-b076-33f57bf4eaa7}";
        assert_eq!(short(path), "HWP3320#5&32ef5e6e&2&UID4353");
        assert_eq!(short("[odd]"), "odd");
    }

    #[test]
    fn glides_there_and_stops() {
        for (from, to) in [(0.0, 100.0), (100.0, 0.0), (40.0, 41.5), (69.0, 69.0)] {
            let (mut now, mut steps) = (from, 0);
            while now != to {
                let next = step(now, to);
                assert!((next - to).abs() < (now - to).abs());
                (now, steps) = (next, steps + 1);
            }
            assert!(steps <= 25, "{from} to {to}: {steps}");
        }
    }

    #[test]
    fn the_last_wish_wins() {
        let desk = Arc::new(Desk::default());
        let dial = Dial(desk.clone());
        dial.set(10.0, Pace::Now);
        dial.set(140.0, Pace::Glide);
        dial.check();
        let order = desk.next();
        assert_eq!((order.level, order.check, order.closed), (Some((100.0, Pace::Glide)), true, false));
        drop(dial);
        assert!(desk.next().closed);
        assert!(!desk.pause(Duration::from_secs(60)), "doesn't wait for a monitor that is gone");
    }

    /// Reads the brightness of real monitors and changes nothing: `cargo test --lib live -- --ignored --nocapture`.
    #[test]
    #[ignore = "needs a monitor"]
    fn live() {
        let start = std::time::Instant::now();
        let screens = Screens::new(|| {});
        screens.look();
        let mut connected = Vec::new();
        let mut levels = 0;
        while start.elapsed() < Duration::from_secs(8) && (connected.is_empty() || levels < connected.len()) {
            for event in screens.events() {
                match event {
                    Event::Screens(found) => {
                        for s in &found {
                            println!("{:?}: {} {} built in: {}", start.elapsed(), s.id, s.name, s.built_in);
                        }
                        connected = found;
                    }
                    Event::Level(id, level) => {
                        println!("{:?}: {id} {level:?}", start.elapsed());
                        levels += 1;
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(!connected.is_empty());
    }
}
