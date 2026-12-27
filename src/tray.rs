//! Finds the network and sound icons on the taskbar. Our transparent window lies over them and takes the clicks.
//!
//! XAML draws them, so there are no windows there, only UI Automation knows where they are. It takes tens of
//! milliseconds to answer, so it is asked in a thread, and only when something has moved.

use barkit::shell::Taskbar;
use std::sync::mpsc::{Receiver, Sender, channel};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::*;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::*;
use windows::core::Result;

/// The sound. Next to it on the left are the network and, on a laptop, the battery.
const SOUND: &str = "SystemTray.OmniButtonRight";
const OTHERS: &str = "SystemTray.AccentButton";
/// Icons that belong together stand closer than this, in units of 1/96 inch.
const GAP: f32 = 12.0;

/// Along the taskbar, in pixels from its beginning.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Zone {
    pub start: i32,
    pub end: i32,
}

pub struct Tray {
    ask: Sender<(isize, i32, f32)>,
    answers: Receiver<Option<Zone>>,
}

impl Tray {
    pub fn new(notify: impl Fn() + Send + 'static) -> Self {
        let (ask, asked) = channel::<(isize, i32, f32)>();
        let (answer, answers) = channel();
        let thread = std::thread::Builder::new().name("tray".into()).stack_size(512 * 1024);
        let _ = thread.spawn(move || {
            let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            let automation: Result<IUIAutomation> =
                unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER) };
            let Ok(automation) = automation else { return };
            while let Ok(first) = asked.recv() {
                let (window, origin, scale) = asked.try_iter().last().unwrap_or(first);
                let buttons = buttons(&automation, HWND(window as _), origin).unwrap_or_default();
                if answer.send(zone(&buttons, (GAP * scale) as i32)).is_err() {
                    return;
                }
                notify();
            }
        });
        Self { ask, answers }
    }

    pub fn ask(&self, bar: &Taskbar) {
        let _ = self.ask.send((bar.window.0 as isize, bar.origin(), bar.scale));
    }

    pub fn news(&self) -> Option<Option<Zone>> {
        self.answers.try_iter().last()
    }
}

/// Which button it is and where it stands.
type Button = (bool, Zone);

fn buttons(automation: &IUIAutomation, taskbar: HWND, origin: i32) -> Result<Vec<Button>> {
    unsafe {
        let class = |name: &str| automation.CreatePropertyCondition(UIA_ClassNamePropertyId, &VARIANT::from(name));
        let either = automation.CreateOrCondition(&class(SOUND)?, &class(OTHERS)?)?;
        let cache = automation.CreateCacheRequest()?;
        cache.AddProperty(UIA_ClassNamePropertyId)?;
        cache.AddProperty(UIA_BoundingRectanglePropertyId)?;
        let root = automation.ElementFromHandle(taskbar)?;
        let found = root.FindAllBuildCache(TreeScope_Descendants, &either, &cache)?;
        let mut all = Vec::new();
        for i in 0..found.Length()? {
            let element = found.GetElement(i)?;
            let r = element.CachedBoundingRectangle()?;
            all.push((element.CachedClassName()? == SOUND, Zone { start: r.left - origin, end: r.right - origin }));
        }
        Ok(all)
    }
}

/// From the sound to the left, while the icons stand side by side.
fn zone(buttons: &[Button], gap: i32) -> Option<Zone> {
    let mut zone = buttons.iter().find(|(sound, z)| *sound && z.end > z.start)?.1;
    let mut others: Vec<_> = buttons.iter().filter(|(sound, z)| !sound && z.end > z.start).map(|b| b.1).collect();
    others.sort_by_key(|z| -z.start);
    for other in others {
        if other.end <= zone.start + gap && other.end + gap >= zone.start {
            zone.start = other.start;
        }
    }
    Some(zone)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icons_next_to_the_sound_belong_to_it() {
        let z = |start, end| Zone { start, end };
        // As it is on 24H2: something far away, the network, the sound.
        let all = [(false, z(1600, 1624)), (false, z(1761, 1785)), (true, z(1789, 1813))];
        assert_eq!(zone(&all, 12), Some(z(1761, 1813)));
        assert_eq!(zone(&all[2..], 12), Some(z(1789, 1813)));
        assert_eq!(zone(&all[..2], 12), None);
        // With a battery there are three of them, and UI Automation keeps no order.
        let all = [(true, z(200, 224)), (false, z(144, 168)), (false, z(172, 196))];
        assert_eq!(zone(&all, 12), Some(z(144, 224)));
    }

    #[test]
    #[ignore = "asks the real taskbar"]
    fn live() {
        let (tell, told) = channel();
        let tray = Tray::new(move || {
            let _ = tell.send(());
        });
        let bar = Taskbar::find().unwrap();
        let time = std::time::Instant::now();
        tray.ask(&bar);
        told.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
        println!("{:?} in {:?}", tray.news(), time.elapsed());
    }
}
