//! The languages of the keyboard: which there are, which is on, and how to change it.
//!
//! Windows changes the language when the window with the focus is asked to, and unless the settings of Windows say
//! otherwise, all the other windows follow. So the list lives in a thread, and the change itself takes no time.

use std::sync::mpsc::{Receiver, Sender, channel};
use windows::Win32::Foundation::{ERROR_SUCCESS, HWND, LPARAM, WPARAM};
use windows::Win32::Globalization::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Registry::*;
use windows::Win32::UI::Input::KeyboardAndMouse::GetKeyboardLayout;
use windows::Win32::UI::Shell::SHLoadIndirectString;
use windows::Win32::UI::TextServices::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PWSTR, Result, w};

/// How many of the last languages are remembered.
const RECENT: usize = 8;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Layout {
    /// What Windows calls it.
    pub handle: isize,
    /// Three letters, the same ones that stand on the taskbar.
    pub code: String,
    /// The language in its own words. Two layouts of one language are told apart by the country or the layout.
    pub name: String,
}

pub struct Layouts {
    ask: Sender<()>,
    answers: Receiver<Vec<Layout>>,
}

impl Layouts {
    pub fn new(notify: impl Fn() + Send + 'static) -> Self {
        let (ask, asked) = channel::<()>();
        let (answer, answers) = channel();
        let thread = std::thread::Builder::new().name("layouts".into()).stack_size(256 * 1024);
        let _ = thread.spawn(move || {
            let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
            let mut before = Vec::new();
            while asked.recv().is_ok() {
                asked.try_iter().for_each(drop);
                let Ok(list) = read() else { continue };
                if list != before {
                    before.clone_from(&list);
                    if answer.send(list).is_err() {
                        return;
                    }
                    notify();
                }
            }
        });
        Self { ask, answers }
    }

    /// Asks for the list. The answer comes only if it is a new one.
    pub fn look(&self) {
        let _ = self.ask.send(());
    }

    pub fn news(&self) -> Option<Vec<Layout>> {
        self.answers.try_iter().last()
    }
}

// ---------------------------------------------------------------- which one is next

/// The list and what has been used the last.
#[derive(Clone, Debug, Default)]
pub struct Choice {
    pub list: Vec<Layout>,
    /// The latest one first.
    recent: Vec<isize>,
}

impl Choice {
    pub fn new(recent: Vec<isize>) -> Self {
        Self { list: Vec::new(), recent }
    }

    pub fn recent(&self) -> &[isize] {
        &self.recent
    }

    pub fn place(&self, handle: isize) -> Option<usize> {
        self.list.iter().position(|l| l.handle == handle)
    }

    /// The place of the latest one.
    pub fn latest(&self) -> usize {
        self.recent.iter().find_map(|h| self.place(*h)).unwrap_or(0)
    }

    /// This one is in use now.
    pub fn used(&mut self, i: usize) {
        let Some(handle) = self.list.get(i).map(|l| l.handle) else { return };
        self.recent.retain(|h| *h != handle);
        self.recent.insert(0, handle);
        self.recent.truncate(RECENT);
    }

    /// The one before this one: most of the time a person goes back and forth between two.
    pub fn last(&self, now: usize) -> usize {
        let others = self.recent.iter().filter_map(|h| self.place(*h));
        others.into_iter().find(|i| *i != now).unwrap_or_else(|| self.beside(now, false))
    }

    /// The neighbor in the list, which has no ends.
    pub fn beside(&self, i: usize, back: bool) -> usize {
        let count = self.list.len().max(1);
        (i + if back { count - 1 } else { 1 }) % count
    }
}

// ---------------------------------------------------------------- the window with the focus

/// The window that gets the keys.
fn focused() -> HWND {
    let mut info = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
    let known = unsafe { GetGUIThreadInfo(0, &mut info) }.is_ok();
    match info.hwndFocus {
        window if known && !window.is_invalid() => window,
        _ => unsafe { GetForegroundWindow() },
    }
}

/// The language of the window with the focus, zero if there is no such window: without this check Windows would tell
/// the language of our own thread.
pub fn current() -> isize {
    match unsafe { GetWindowThreadProcessId(focused(), None) } {
        0 => 0,
        thread => unsafe { GetKeyboardLayout(thread) }.0 as isize,
    }
}

pub fn switch(handle: isize) {
    let window = focused();
    if window.is_invalid() {
        return;
    }
    let _ = unsafe { PostMessageW(Some(window), WM_INPUTLANGCHANGEREQUEST, WPARAM(0), LPARAM(handle)) };
}

// ---------------------------------------------------------------- names

/// What Windows tells about one of them.
#[derive(Clone, Debug, Default)]
struct Raw {
    handle: isize,
    language: String,
    country: String,
    layout: String,
}

fn read() -> Result<Vec<Layout>> {
    let mut all: Vec<Raw> = Vec::new();
    unsafe {
        let profiles: ITfInputProcessorProfileMgr =
            CoCreateInstance(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER)?;
        // In the order of the settings of Windows.
        let list = profiles.EnumProfiles(0)?;
        loop {
            let (mut next, mut count) = ([TF_INPUTPROCESSORPROFILE::default()], 0);
            if list.Next(&mut next, &mut count).is_err() || count == 0 {
                break;
            }
            let [p] = next;
            if p.dwFlags & TF_IPP_FLAG_ENABLED == 0 || p.catid != GUID_TFCAT_TIP_KEYBOARD {
                continue;
            }
            let language = p.langid as isize;
            // The ones for Chinese or Japanese have no layout of their own, there the language alone is enough.
            let handle = [p.hkl, p.hklSubstitute].into_iter().find(|h| !h.is_invalid());
            let handle = handle.map_or(language << 16 | language, |h| h.0 as isize);
            if all.iter().all(|l| l.handle != handle) {
                all.push(describe(handle));
            }
        }
    }
    Ok(named(&all))
}

fn describe(handle: isize) -> Raw {
    let language = handle as u32 & 0xFFFF;
    let mut tag = [0u16; 85];
    unsafe { LCIDToLocaleName(language, Some(&mut tag), LOCALE_ALLOW_NEUTRAL_NAMES) };
    let tell = |what| {
        let mut text = [0u16; 128];
        let length = unsafe { GetLocaleInfoEx(windows::core::PCWSTR(tag.as_ptr()), what, Some(&mut text)) };
        String::from_utf16_lossy(&text[..(length as usize).saturating_sub(1)])
    };
    Raw {
        handle,
        language: tell(LOCALE_SNATIVELANGUAGENAME),
        country: tell(LOCALE_SNATIVECOUNTRYNAME),
        layout: layout_name(handle).unwrap_or_default(),
    }
}

/// What the settings of Windows call the layout itself: "German", "United States-International".
fn layout_name(handle: isize) -> Option<String> {
    let high = handle as u32 >> 16;
    let root = r"SYSTEM\CurrentControlSet\Control\Keyboard Layouts";
    let text = |id: &str, value| {
        let key = HSTRING::from(format!(r"{root}\{id}"));
        barkit::shell::registry_text(HKEY_LOCAL_MACHINE, windows::core::PCWSTR(key.as_ptr()), value)
    };
    // Variants of a layout have numbers of their own, and only the registry knows whose they are.
    let id = if high & 0xF000 == 0xF000 {
        let number = format!("{:04x}", high & 0xFFF);
        layout_keys(root)
            .into_iter()
            .find(|id| text(id, w!("Layout Id")).is_some_and(|n| n.eq_ignore_ascii_case(&number)))?
    } else {
        format!("{high:08x}")
    };
    let shown = text(&id, w!("Layout Display Name")).and_then(|source| {
        let mut name = [0u16; 256];
        unsafe { SHLoadIndirectString(&HSTRING::from(source), &mut name, None) }.ok()?;
        let length = name.iter().position(|c| *c == 0)?;
        Some(String::from_utf16_lossy(&name[..length]))
    });
    shown.or_else(|| text(&id, w!("Layout Text")))
}

fn layout_keys(root: &str) -> Vec<String> {
    let mut all = Vec::new();
    let mut key = HKEY::default();
    unsafe {
        if RegOpenKeyExW(HKEY_LOCAL_MACHINE, &HSTRING::from(root), None, KEY_READ, &mut key) != ERROR_SUCCESS {
            return all;
        }
        loop {
            let (mut name, mut length) = ([0u16; 64], 64);
            let place = Some(PWSTR(name.as_mut_ptr()));
            if RegEnumKeyExW(key, all.len() as u32, place, &mut length, None, None, None, None) != ERROR_SUCCESS {
                break;
            }
            all.push(String::from_utf16_lossy(&name[..length as usize]));
        }
        let _ = RegCloseKey(key);
    }
    all
}

/// Gives everybody a name of its own, the shortest one that does.
fn named(all: &[Raw]) -> Vec<Layout> {
    let name = |raw: &Raw| {
        let twins: Vec<_> = all.iter().filter(|r| r.language == raw.language).collect();
        let lonely = |what: fn(&Raw) -> &str| {
            !what(raw).is_empty() && twins.iter().filter(|r| what(r) == what(raw)).count() == 1
        };
        if twins.len() < 2 && !raw.language.is_empty() {
            capital(&raw.language)
        } else if lonely(|r| &r.country) {
            raw.country.clone()
        } else if !raw.layout.is_empty() {
            raw.layout.clone()
        } else {
            capital(&raw.language)
        }
    };
    let code = |raw: &Raw| {
        let whole = if raw.language.is_empty() { &raw.layout } else { &raw.language };
        whole.chars().take(3).collect::<String>().to_uppercase()
    };
    all.iter().map(|raw| Layout { handle: raw.handle, code: code(raw), name: name(raw) }).collect()
}

/// Many languages write their own names with a small letter.
fn capital(name: &str) -> String {
    let mut letters = name.chars();
    letters.next().map_or(String::new(), |first| first.to_uppercase().chain(letters).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn choice(recent: &[isize]) -> Choice {
        let list = (1..=4).map(|handle| Layout { handle, ..Layout::default() }).collect();
        Choice { list, recent: recent.to_vec() }
    }

    #[test]
    fn a_short_press_goes_back_and_forth() {
        let mut c = choice(&[]);
        // Nothing is known yet: the next one in the list.
        c.used(0);
        assert_eq!(c.last(0), 1);
        c.used(3);
        assert_eq!(c.last(3), 0);
        c.used(0);
        assert_eq!((c.last(0), c.recent()), (3, &[1, 4][..]));
        // A language that was removed from Windows is not offered.
        assert_eq!(choice(&[9, 2, 3]).last(1), 2);
        assert_eq!(choice(&[9, 2, 3]).latest(), 1);
        assert_eq!(choice(&[]).latest(), 0);
    }

    #[test]
    fn the_list_has_no_ends() {
        let c = choice(&[]);
        assert_eq!((c.beside(3, false), c.beside(0, true), c.beside(1, false)), (0, 3, 2));
        assert_eq!(Choice::default().beside(0, true), 0);
    }

    #[test]
    fn names_differ() {
        let raw = |handle, language: &str, country: &str, layout: &str| Raw {
            handle,
            language: language.into(),
            country: country.into(),
            layout: layout.into(),
        };
        let names = |all: &[Raw]| named(all).into_iter().map(|l| (l.code, l.name)).collect::<Vec<_>>();
        let pair = |code: &str, name: &str| (code.to_owned(), name.to_owned());
        let russian = raw(1, "русский", "Россия", "Russian");
        let us = raw(2, "English", "United States", "US");
        let uk = raw(3, "English", "United Kingdom", "United Kingdom");
        let dvorak = raw(4, "English", "United States", "Dvorak");
        assert_eq!(names(&[russian, us.clone()]), [pair("РУС", "Русский"), pair("ENG", "English")]);
        assert_eq!(names(&[us.clone(), uk.clone()])[1], pair("ENG", "United Kingdom"));
        let three = names(&[us, uk, dvorak]);
        assert_eq!(three.iter().map(|n| &*n.1).collect::<Vec<_>>(), ["US", "United Kingdom", "Dvorak"]);
    }

    #[test]
    #[ignore = "asks the real Windows"]
    fn live() {
        let (tell, told) = channel();
        let layouts = Layouts::new(move || {
            let _ = tell.send(());
        });
        let time = std::time::Instant::now();
        layouts.look();
        told.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
        let time = time.elapsed();
        for layout in layouts.news().unwrap() {
            println!("{layout:x?}, {:?}", layout_name(layout.handle));
        }
        println!("{:x} is on, asked in {time:?}", current());
    }
}
