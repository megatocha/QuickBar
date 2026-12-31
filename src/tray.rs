//! Finds the network and sound icons on the taskbar, and the three letters of the language. Our transparent windows
//! lie over them and take the clicks.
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

/// Without a battery the sound is the last one. With it nothing in the button is: the sound is in the middle, and the
/// battery is named like the network. Then LAST can only be the bell behind the clock.
const LAST: &str = "SystemTray.OmniButtonRight";
const MIDDLE: &str = "SystemTray.OmniButtonCenter";
/// The clock when a bell stands beside it. Some versions name the network like this.
const FIRST: &str = "SystemTray.OmniButtonLeft";
const OTHERS: &str = "SystemTray.AccentButton";
/// The language, but also programs and the arrow that shows the hidden ones.
const PLAIN: &str = "SystemTray.NormalButton";
/// Icons that belong together stand closer than this, in units of 1/96 inch.
const GAP: f32 = 12.0;
/// The button of Windows is this much wider than its icons on both sides.
const EDGE: f32 = 4.0;
/// How the sound looks at every volume and muted.
const VOLUME: [&str; 5] = ["\u{E992}", "\u{E993}", "\u{E994}", "\u{E995}", "\u{E74F}"];

/// Along the taskbar, in pixels from its beginning.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Zone {
    pub start: i32,
    pub end: i32,
}

/// The button with the icons and what is known about them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Icons {
    pub button: Zone,
    pub network: Option<Zone>,
    pub sound: Zone,
    /// The letters of the language, there are some if Windows has several of them.
    pub language: Option<Zone>,
}

pub struct Tray {
    ask: Sender<(isize, i32, f32)>,
    answers: Receiver<Option<Icons>>,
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
                if answer.send(icons(&buttons, (GAP * scale) as i32, (EDGE * scale).round() as i32)).is_err() {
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

    pub fn news(&self) -> Option<Option<Icons>> {
        self.answers.try_iter().last()
    }
}

struct Button {
    /// It is the last one, on a computer without a battery that is the sound.
    last: bool,
    /// It stands between two others, and that is only the sound with a battery on its right.
    middle: bool,
    /// On the right of the sound it is the clock.
    first: bool,
    /// It doesn't belong to the button with the network and the sound.
    plain: bool,
    /// Its picture is a letter of the font with icons.
    glyph: String,
    zone: Zone,
}

fn buttons(automation: &IUIAutomation, taskbar: HWND, origin: i32) -> Result<Vec<Button>> {
    unsafe {
        let is = |property, name: &str| automation.CreatePropertyCondition(property, &VARIANT::from(name));
        let class = UIA_ClassNamePropertyId;
        let mut any = is(class, LAST)?;
        for name in [MIDDLE, FIRST, OTHERS, PLAIN] {
            any = automation.CreateOrCondition(&any, &is(class, name)?)?;
        }
        let cache = automation.CreateCacheRequest()?;
        for property in [class, UIA_BoundingRectanglePropertyId, UIA_NamePropertyId, UIA_IsOffscreenPropertyId] {
            cache.AddProperty(property)?;
        }
        cache.SetTreeScope(TreeScope(TreeScope_Element.0 | TreeScope_Children.0))?;
        cache.SetTreeFilter(&automation.RawViewCondition()?)?;
        let root = automation.ElementFromHandle(taskbar)?;
        let found = root.FindAllBuildCache(TreeScope_Descendants, &any, &cache)?;
        let mut all = Vec::new();
        for i in 0..found.Length()? {
            let element = found.GetElement(i)?;
            let r = element.CachedBoundingRectangle()?;
            let mut glyph = String::new();
            if let Ok(parts) = element.GetCachedChildren() {
                for i in 0..parts.Length()? {
                    let part = parts.GetElement(i)?;
                    if !part.CachedIsOffscreen()?.as_bool() {
                        glyph += &String::from_utf16_lossy(&part.CachedName()?);
                    }
                }
            }
            let zone = Zone { start: r.left - origin, end: r.right - origin };
            let class = element.CachedClassName()?;
            all.push(Button {
                last: class == LAST,
                middle: class == MIDDLE,
                first: class == FIRST,
                plain: class == PLAIN,
                glyph,
                zone,
            });
        }
        Ok(all)
    }
}

/// The icons that stand side by side with the sound. On its left is the network, on its right may be the battery.
fn icons(buttons: &[Button], gap: i32, edge: i32) -> Option<Icons> {
    let seen = || buttons.iter().filter(|b| b.zone.end > b.zone.start);
    // Icons are letters too, but of an alphabet of their own.
    let language = seen().find(|b| b.plain && b.glyph.chars().next().is_some_and(char::is_alphabetic));
    let mut all: Vec<_> = seen().filter(|b| !b.plain).collect();
    all.sort_by_key(|b| b.zone.start);
    let first = |is: fn(&Button) -> bool| all.iter().position(|b| is(b));
    let sound = first(|b| VOLUME.contains(&&*b.glyph)).or(first(|b| b.middle)).or(first(|b| b.last))?;
    let close = |left: &Button, right: &Button| right.zone.start - left.zone.end <= gap;
    let (mut first, mut last) = (sound, sound);
    while first > 0 && close(all[first - 1], all[first]) {
        first -= 1;
    }
    // The clock is as close to them as they are to each other.
    while last + 1 < all.len() && !all[last + 1].first && close(all[last], all[last + 1]) {
        last += 1;
    }
    Some(Icons {
        button: Zone { start: all[first].zone.start - edge, end: all[last].zone.end + edge },
        network: (first < sound).then(|| all[sound - 1].zone),
        sound: all[sound].zone,
        language: language.map(|b| b.zone),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icons_next_to_the_sound_belong_to_it() {
        let z = |start, end| Zone { start, end };
        let b = |last, glyph: &str, start, end| Button {
            last,
            middle: false,
            first: false,
            plain: false,
            glyph: glyph.into(),
            zone: z(start, end),
        };
        // As it is on 24H2: something far away, the network, the sound.
        let far = || b(false, "\u{E971}", 1600, 1624);
        let all = [far(), b(false, "\u{E839}", 1761, 1785), b(true, "\u{E995}", 1789, 1813)];
        let found = Icons { button: z(1757, 1817), network: Some(z(1761, 1785)), sound: z(1789, 1813), language: None };
        assert_eq!(icons(&all, 12, 4), Some(found));
        let alone = Icons { button: z(1785, 1817), network: None, sound: z(1789, 1813), language: None };
        assert_eq!(icons(&all[2..], 12, 4), Some(alone));
        assert_eq!(icons(&[far()], 12, 4), None);
        // With a battery there are three of them, and UI Automation keeps no order.
        let all = [b(true, "\u{E859}", 200, 224), b(false, "\u{E701}", 144, 168), b(false, "\u{E74F}", 172, 196)];
        let found = Icons { button: z(140, 228), network: Some(z(144, 168)), sound: z(172, 196), language: None };
        assert_eq!(icons(&all, 12, 4), Some(found));
        // The language stands right beside them, and the arrow and other programs beside it.
        let plain = |glyph, start, end| Button { plain: true, ..b(false, glyph, start, end) };
        let [last, network, sound] = all;
        let all = [plain("\u{E971}", 64, 96), plain("РУС", 96, 140), plain("", 40, 64), last, network, sound];
        assert_eq!(icons(&all, 12, 4), Some(Icons { language: Some(z(96, 140)), ..found }));
    }

    #[test]
    fn a_laptop_has_names_of_its_own() {
        let b = |class: &str, glyph: &str, start, end| Button {
            last: class == LAST,
            middle: class == MIDDLE,
            first: class == FIRST,
            plain: class == PLAIN,
            glyph: glyph.into(),
            zone: Zone { start, end },
        };
        let z = |start, end| Zone { start, end };
        // The places and the classes are of a real laptop with the scale of 125%. The bell comes and goes.
        for network in [OTHERS, FIRST] {
            for sound in ["\u{E994}", "a new picture"] {
                for battery in [OTHERS, LAST] {
                    let all = [
                        b(PLAIN, "ENG", 2281, 2336),
                        b(network, "\u{E701}", 2341, 2371),
                        b(MIDDLE, sound, 2376, 2406),
                        b(battery, "79%", 2411, 2446),
                        b(FIRST, "20:49", 2456, 2540),
                        b(LAST, "\u{EA8F}", 2540, 2570),
                    ];
                    let found = Icons {
                        button: z(2336, 2451),
                        network: Some(z(2341, 2371)),
                        sound: z(2376, 2406),
                        language: Some(z(2281, 2336)),
                    };
                    assert_eq!(icons(&all, 15, 5), Some(found));
                    // Without the bell the clock has a class that nobody asks for.
                    assert_eq!(icons(&all[..4], 15, 5), Some(found));
                }
            }
        }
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
