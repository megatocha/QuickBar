//! Win+A opens this window and not the one of Windows, and the keys that change the language open our strip.
//!
//! Explorer keeps such combinations for itself and gives them to nobody, so the keys have to be caught before
//! Explorer sees them. The hook lives in a thread of its own that does nothing else: while such a hook thinks, the
//! whole system waits for the key. What to do with a key decides `Watch`, which knows nothing about Windows.

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::thread::JoinHandle;
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::HKEY_CURRENT_USER;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

static HUB: AtomicIsize = AtomicIsize::new(0);
static MESSAGE: AtomicIsize = AtomicIsize::new(0);
/// The strip with the languages was opened with the mouse, and any key closes it.
static LOOSE: AtomicBool = AtomicBool::new(false);
/// A key that means nothing to anybody.
const NOTHING: VIRTUAL_KEY = VIRTUAL_KEY(0xE8);
/// How the hook knows its own keys.
const OURS: usize = 0x5142_4B59;

thread_local! {
    static WATCH: RefCell<Watch> = RefCell::default();
}

/// What the hook tells the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    /// Win+A.
    Settings,
    /// The languages: the next one or the one before it. The first press opens the strip.
    Next,
    Back,
    /// The one with this number, from 1.
    Pick(u8),
    /// The key that held the strip open was let go.
    Done,
    Cancel,
}

impl Press {
    fn pack(self) -> usize {
        match self {
            Self::Settings => 0,
            Self::Next => 1,
            Self::Back => 2,
            Self::Done => 3,
            Self::Cancel => 4,
            Self::Pick(n) => 16 + n as usize,
        }
    }

    pub fn unpack(code: usize) -> Option<Self> {
        Some(match code {
            0 => Self::Settings,
            1 => Self::Next,
            2 => Self::Back,
            3 => Self::Done,
            4 => Self::Cancel,
            17..=25 => Self::Pick((code - 16) as u8),
            _ => return None,
        })
    }
}

/// What Windows itself changes the language with, next to Win+Space.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pair {
    AltShift,
    CtrlShift,
}

impl Pair {
    /// What is chosen in the settings of Windows. None if it is something else or turned off.
    pub fn current() -> Option<Self> {
        let chosen =
            barkit::shell::registry_text(HKEY_CURRENT_USER, w!(r"Keyboard Layout\Toggle"), w!("Language Hotkey"));
        match chosen.as_deref() {
            None | Some("" | "1") => Some(Self::AltShift),
            Some("2") => Some(Self::CtrlShift),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::AltShift => "Alt + Shift",
            Self::CtrlShift => "Ctrl + Shift",
        }
    }

    /// The left one: on many keyboards the right Alt is for letters.
    fn holder(self) -> VIRTUAL_KEY {
        match self {
            Self::AltShift => VK_LMENU,
            Self::CtrlShift => VK_LCONTROL,
        }
    }

    fn stranger(self) -> VIRTUAL_KEY {
        match self {
            Self::AltShift => VK_CONTROL,
            Self::CtrlShift => VK_MENU,
        }
    }
}

/// Which keys to catch.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Wanted {
    pub settings: bool,
    pub space: bool,
    pub pair: Option<Pair>,
    pub caps: bool,
}

/// Catches the keys until it is dropped.
pub struct Keys {
    pub wanted: Wanted,
    thread: u32,
    ended: Option<JoinHandle<()>>,
}

impl Keys {
    /// `message` is posted to `window`: what was pressed, see `Press::unpack`, and the key that holds the strip.
    pub fn new(window: HWND, message: u32, wanted: Wanted) -> Option<Self> {
        if wanted == Wanted::default() {
            return None;
        }
        HUB.store(window.0 as isize, Ordering::Relaxed);
        MESSAGE.store(message as isize, Ordering::Relaxed);
        let (answer, answered) = std::sync::mpsc::channel();
        let thread = std::thread::Builder::new().name("keys".into()).stack_size(256 * 1024);
        let ended = thread
            .spawn(move || unsafe {
                WATCH.set(Watch { wanted, ..Watch::default() });
                let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
                let module = GetModuleHandleW(None).ok().map(Into::into);
                let hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(on_key), module, 0);
                let _ = answer.send(hook.is_ok().then(|| GetCurrentThreadId()));
                let Ok(hook) = hook else { return };
                let mut msg = MSG::default();
                while GetMessageW(&mut msg, None, 0, 0).0 > 0 {}
                let _ = UnhookWindowsHookEx(hook);
            })
            .ok()?;
        answered.recv().ok().flatten().map(|thread| Self { wanted, thread, ended: Some(ended) })
    }
}

impl Drop for Keys {
    fn drop(&mut self) {
        let _ = unsafe { PostThreadMessageW(self.thread, WM_QUIT, WPARAM(0), LPARAM(0)) };
        // Two hooks at once would tell everything twice.
        let _ = self.ended.take().map(JoinHandle::join);
    }
}

/// The strip is open and nothing holds it.
pub fn loose(open: bool) {
    LOOSE.store(open, Ordering::Relaxed);
}

unsafe extern "system" fn on_key(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        if code == HC_ACTION as i32 {
            let key = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
            if key.dwExtraInfo != OURS {
                let down = matches!(wparam.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
                // The borrow ends before the tap: the hook is called for that one from inside.
                let answer = WATCH.with_borrow_mut(|watch| {
                    watch.loose = LOOSE.load(Ordering::Relaxed);
                    watch.key(VIRTUAL_KEY(key.vkCode as u16), down, &Desk)
                });
                if answer.tap {
                    tap(NOTHING);
                }
                let window = HWND(HUB.load(Ordering::Relaxed) as _);
                for press in answer.tell.into_iter().flatten() {
                    let (what, holder) = (WPARAM(press.pack()), LPARAM(answer.holder.0 as isize));
                    let _ = PostMessageW(Some(window), MESSAGE.load(Ordering::Relaxed) as u32, what, holder);
                }
                if answer.take {
                    return LRESULT(1);
                }
            }
        }
        CallNextHookEx(None, code, wparam, lparam)
    }
}

/// What a key means depends on what is held and what is on the screen.
trait Around {
    fn held(&self, key: VIRTUAL_KEY) -> bool;
    /// A game may need the key more, and our window would push the game off the screen.
    fn free(&self) -> bool;
    /// The mouse was used since the last question.
    fn clicked(&self) -> bool;
}

struct Desk;

impl Around for Desk {
    fn held(&self, key: VIRTUAL_KEY) -> bool {
        unsafe { GetAsyncKeyState(key.0 as i32) < 0 }
    }

    fn free(&self) -> bool {
        !barkit::shell::fullscreen_app()
    }

    fn clicked(&self) -> bool {
        // Both have to be asked, the question itself forgets the old clicks.
        [VK_LBUTTON, VK_RBUTTON].map(|b| unsafe { GetAsyncKeyState(b.0 as i32) } != 0).contains(&true)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Answer {
    /// Nobody else sees the key.
    take: bool,
    /// Puts a key that means nothing before this one.
    tap: bool,
    tell: [Option<Press>; 2],
    holder: VIRTUAL_KEY,
}

#[derive(Default)]
struct Watch {
    wanted: Wanted,
    /// Keys that went down and were taken: nobody may see them going up either.
    taken: Vec<VIRTUAL_KEY>,
    /// Alt and Shift are down, and nothing else has happened since.
    armed: bool,
    /// The strip is open while this key is held.
    holder: Option<VIRTUAL_KEY>,
    loose: bool,
}

impl Watch {
    fn key(&mut self, key: VIRTUAL_KEY, down: bool, around: &impl Around) -> Answer {
        if down { self.down(key, around) } else { self.up(key, around) }
    }

    fn down(&mut self, key: VIRTUAL_KEY, around: &impl Around) -> Answer {
        let held = |key| around.held(key);
        // The key is held, that is not another press.
        if self.taken.contains(&key) {
            return Answer { take: true, ..Answer::default() };
        }
        if held(key) {
            return Answer::default();
        }
        let shift = matches!(key, VK_LSHIFT | VK_RSHIFT | VK_SHIFT);
        let win = [VK_LWIN, VK_RWIN].into_iter().find(|k| held(*k));
        let (ctrl, alt) = (held(VK_CONTROL), held(VK_MENU));

        if let Some(pair) = self.wanted.pair.filter(|p| shift || key == p.holder()) {
            let both = if shift { held(pair.holder()) } else { held(VK_SHIFT) };
            self.armed = both && win.is_none() && !held(pair.stranger());
            if self.armed {
                around.clicked();
            }
            return Answer::default();
        }
        self.armed = false;
        if shift || matches!(key, VK_LWIN | VK_RWIN | VK_LMENU | VK_RMENU | VK_LCONTROL | VK_RCONTROL) {
            return Answer::default();
        }

        let space = if held(VK_SHIFT) { Press::Back } else { Press::Next };
        if let Some(holder) = self.holder {
            let press = match key {
                VK_SPACE => space,
                VK_RIGHT | VK_DOWN => Press::Next,
                VK_LEFT | VK_UP => Press::Back,
                VK_ESCAPE => Press::Cancel,
                _ if (VK_1.0..=VK_9.0).contains(&key.0) => Press::Pick((key.0 - VK_0.0) as u8),
                _ if (VK_NUMPAD1.0..=VK_NUMPAD9.0).contains(&key.0) => Press::Pick((key.0 - VK_NUMPAD0.0) as u8),
                // Fast fingers press the next letter before they let go of Caps Lock.
                _ if holder == VK_CAPITAL => {
                    self.holder = None;
                    return Answer { tell: [Some(Press::Done), None], holder, ..Answer::default() };
                }
                _ => return Answer::default(),
            };
            if press == Press::Cancel {
                self.holder = None;
            }
            return self.take(key, press, holder);
        }
        match (key, win) {
            (VK_ESCAPE, _) if self.loose => self.take(key, Press::Cancel, key),
            (VK_A, Some(win)) if self.wanted.settings && !ctrl && !alt && !held(VK_SHIFT) && around.free() => {
                // Win that goes up alone opens the Start menu, so somebody has to be there between.
                Answer { tap: true, ..self.take(key, Press::Settings, win) }
            }
            (VK_SPACE, Some(win)) if self.wanted.space && !ctrl && !alt && around.free() => {
                self.holder = Some(win);
                Answer { tap: true, ..self.take(key, space, win) }
            }
            // With Shift it is still the old Caps Lock.
            (VK_CAPITAL, None) if self.wanted.caps && !ctrl && !alt && !held(VK_SHIFT) && around.free() => {
                self.holder = Some(key);
                self.take(key, Press::Next, key)
            }
            // Somebody has gone back to typing.
            _ if self.loose => Answer { tell: [Some(Press::Cancel), None], ..Answer::default() },
            _ => Answer::default(),
        }
    }

    fn up(&mut self, key: VIRTUAL_KEY, around: &impl Around) -> Answer {
        let before = self.taken.len();
        self.taken.retain(|k| *k != key);
        let mut answer = Answer { take: self.taken.len() < before, holder: key, ..Answer::default() };
        let ends = |p: &Pair| key == p.holder() || matches!(key, VK_LSHIFT | VK_RSHIFT | VK_SHIFT);
        if let Some(pair) = self.wanted.pair.filter(|p| self.armed && ends(p)) {
            self.armed = false;
            // Windows changes the language when one of the two goes up and nothing was pressed between.
            answer.tap = around.free();
            if answer.tap && !around.clicked() {
                self.holder = Some(pair.holder());
                (answer.tell[0], answer.holder) = (Some(Press::Next), pair.holder());
            }
        }
        if self.holder == Some(key) {
            self.holder = None;
            answer.tell[1] = Some(Press::Done);
        }
        answer
    }

    fn take(&mut self, key: VIRTUAL_KEY, press: Press, holder: VIRTUAL_KEY) -> Answer {
        self.taken.push(key);
        Answer { take: true, tap: false, tell: [Some(press), None], holder }
    }
}

/// Whether a key is down now.
pub fn held(key: VIRTUAL_KEY) -> bool {
    Desk.held(key)
}

/// Windows lets a window come to the front only from the program that got the last input. A mouse that moves by
/// nothing is such an input.
pub fn come_forward(window: HWND) {
    let nothing = INPUT { r#type: INPUT_MOUSE, ..Default::default() };
    unsafe {
        SendInput(&[nothing], size_of::<INPUT>() as i32);
        let _ = SetForegroundWindow(window);
    }
}

fn tap(key: VIRTUAL_KEY) {
    let input = |flags| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: key, dwFlags: flags, dwExtraInfo: OURS, ..Default::default() } },
    };
    unsafe { SendInput(&[input(KEYBD_EVENT_FLAGS(0)), input(KEYEVENTF_KEYUP)], size_of::<INPUT>() as i32) };
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// A keyboard: everything that reaches the programs is down.
    #[derive(Default)]
    struct Board {
        watch: Watch,
        down: Vec<VIRTUAL_KEY>,
        game: bool,
        clicked: Cell<bool>,
    }

    struct Now<'a>(&'a Board, &'a [VIRTUAL_KEY]);

    impl Around for Now<'_> {
        fn held(&self, key: VIRTUAL_KEY) -> bool {
            let either: &[VIRTUAL_KEY] = match key {
                VK_SHIFT => &[VK_LSHIFT, VK_RSHIFT],
                VK_CONTROL => &[VK_LCONTROL, VK_RCONTROL],
                VK_MENU => &[VK_LMENU, VK_RMENU],
                _ => &[key],
            };
            either.iter().any(|k| self.1.contains(k))
        }

        fn free(&self) -> bool {
            !self.0.game
        }

        fn clicked(&self) -> bool {
            self.0.clicked.take()
        }
    }

    impl Board {
        fn new(wanted: Wanted) -> Self {
            Self { watch: Watch { wanted, ..Watch::default() }, ..Self::default() }
        }

        fn all() -> Self {
            Self::new(Wanted { settings: true, space: true, pair: Some(Pair::AltShift), caps: true })
        }

        fn turn(&mut self, key: VIRTUAL_KEY, down: bool) -> Answer {
            let mut watch = std::mem::take(&mut self.watch);
            let answer = watch.key(key, down, &Now(self, &self.down));
            self.watch = watch;
            self.down.retain(|k| *k != key);
            if down && !answer.take {
                self.down.push(key);
            }
            answer
        }

        /// Presses and lets go, `+` and `-` before a key. Tells everything the window hears.
        fn play(&mut self, keys: &[(char, VIRTUAL_KEY)]) -> Vec<Press> {
            keys.iter().flat_map(|(way, key)| self.turn(*key, *way == '+').tell).flatten().collect()
        }
    }

    const SPACE_TAP: [(char, VIRTUAL_KEY); 2] = [('+', VK_SPACE), ('-', VK_SPACE)];

    #[test]
    fn win_and_space_hold_the_strip() {
        let mut b = Board::all();
        b.play(&[('+', VK_LWIN)]);
        let first = b.turn(VK_SPACE, true);
        assert!(first.take && first.tap, "the Start menu must not open");
        assert_eq!((first.tell[0], first.holder), (Some(Press::Next), VK_LWIN));
        // Held, it doesn't run through the list.
        assert_eq!(b.turn(VK_SPACE, true), Answer { take: true, ..Answer::default() });
        assert!(b.turn(VK_SPACE, false).take);
        assert_eq!(b.play(&SPACE_TAP), [Press::Next]);
        assert_eq!(b.play(&[('+', VK_LSHIFT)]), []);
        assert_eq!(b.play(&SPACE_TAP), [Press::Back]);
        assert_eq!(
            b.play(&[('-', VK_LSHIFT), ('+', VK_3), ('-', VK_3), ('+', VK_LEFT)]),
            [Press::Pick(3), Press::Back]
        );
        let last = b.turn(VK_LWIN, false);
        assert_eq!((last.take, last.tell[1]), (false, Some(Press::Done)));
        // Without the strip the same keys belong to Windows.
        b.play(&[('-', VK_LEFT), ('+', VK_LWIN)]);
        assert_eq!(b.turn(VK_3, true), Answer::default());
    }

    #[test]
    fn escape_changes_nothing() {
        let mut b = Board::all();
        b.play(&[('+', VK_LWIN)]);
        b.play(&SPACE_TAP);
        assert_eq!(b.play(&[('+', VK_ESCAPE), ('-', VK_ESCAPE), ('-', VK_LWIN)]), [Press::Cancel]);
    }

    #[test]
    fn alt_and_shift_work_when_they_go_up() {
        let mut b = Board::all();
        assert_eq!(b.play(&[('+', VK_LMENU), ('+', VK_LSHIFT)]), []);
        let up = b.turn(VK_LSHIFT, false);
        assert_eq!((up.tell, up.tap, up.take), ([Some(Press::Next), None], true, false));
        assert_eq!(b.play(&[('+', VK_LSHIFT), ('-', VK_LSHIFT)]), [Press::Next]);
        assert_eq!(b.play(&[('-', VK_LMENU)]), [Press::Done]);
        // The other way round: Shift first, and Alt goes up first.
        let keys = [('+', VK_RSHIFT), ('+', VK_LMENU), ('-', VK_LMENU), ('-', VK_RSHIFT)];
        assert_eq!(b.play(&keys), [Press::Next, Press::Done]);
    }

    #[test]
    fn other_combinations_with_alt_and_shift_stay() {
        let mut b = Board::all();
        let format = [('+', VK_LMENU), ('+', VK_LSHIFT), ('+', VK_F), ('-', VK_F), ('+', VK_LSHIFT)];
        assert_eq!(b.play(&format), []);
        assert_eq!(b.play(&[('-', VK_LSHIFT), ('-', VK_LMENU)]), []);
        // Ctrl too, and the right Alt, which comes with a Ctrl of its own.
        for more in [VK_LCONTROL, VK_LWIN] {
            let keys = [('+', more), ('+', VK_LMENU), ('+', VK_LSHIFT), ('-', VK_LSHIFT), ('-', VK_LMENU), ('-', more)];
            assert_eq!(b.play(&keys), []);
        }
        // Editors select columns with Alt, Shift and the mouse: nobody wants another language after that.
        b.play(&[('+', VK_LMENU), ('+', VK_LSHIFT)]);
        b.clicked.set(true);
        let up = b.turn(VK_LSHIFT, false);
        assert_eq!((up.tell, up.tap), ([None; 2], true));
        assert_eq!(b.play(&[('-', VK_LMENU)]), []);
    }

    #[test]
    fn caps_lock_is_one_key() {
        let mut b = Board::all();
        let down = b.turn(VK_CAPITAL, true);
        assert_eq!((down.take, down.tell[0]), (true, Some(Press::Next)));
        assert_eq!(b.turn(VK_CAPITAL, true), Answer { take: true, ..Answer::default() });
        assert_eq!(b.play(&SPACE_TAP), [Press::Next]);
        let up = b.turn(VK_CAPITAL, false);
        assert_eq!((up.take, up.tell[1]), (true, Some(Press::Done)));
        // The next letter comes before Caps Lock goes up.
        assert_eq!(b.play(&[('+', VK_CAPITAL)]), [Press::Next]);
        let letter = b.turn(VK_K, true);
        assert_eq!((letter.take, letter.tell[0]), (false, Some(Press::Done)));
        let up = b.turn(VK_CAPITAL, false);
        assert_eq!((up.take, up.tell), (true, [None; 2]));
        b.play(&[('-', VK_K), ('+', VK_LSHIFT)]);
        assert_eq!(b.turn(VK_CAPITAL, true), Answer::default());
    }

    #[test]
    fn games_and_settings_keep_their_keys() {
        let mut b = Board { game: true, ..Board::all() };
        let keys = [('+', VK_LMENU), ('+', VK_LSHIFT), ('-', VK_LSHIFT), ('-', VK_LMENU), ('+', VK_CAPITAL)];
        assert_eq!(
            keys.map(|(way, key)| b.turn(key, way == '+')).map(|a| (a.take, a.tap, a.tell)),
            [(false, false, [None; 2]); 5]
        );
        b.play(&[('-', VK_CAPITAL), ('+', VK_LWIN)]);
        assert_eq!(b.turn(VK_SPACE, true), Answer::default());
        let mut b = Board::new(Wanted { settings: true, ..Wanted::default() });
        b.play(&[('+', VK_LWIN)]);
        assert_eq!(b.play(&SPACE_TAP), []);
        assert_eq!(b.play(&[('+', VK_A), ('-', VK_A), ('-', VK_LWIN)]), [Press::Settings]);
    }

    #[test]
    fn typing_closes_a_strip_that_nothing_holds() {
        let mut b = Board::all();
        b.watch.loose = true;
        let letter = b.turn(VK_K, true);
        assert_eq!((letter.take, letter.tell[0]), (false, Some(Press::Cancel)));
        let escape = b.turn(VK_ESCAPE, true);
        assert_eq!((escape.take, escape.tell[0]), (true, Some(Press::Cancel)));
    }

    #[test]
    fn messages_arrive_whole() {
        for press in
            [Press::Settings, Press::Next, Press::Back, Press::Done, Press::Cancel, Press::Pick(1), Press::Pick(9)]
        {
            assert_eq!(Press::unpack(press.pack()), Some(press));
        }
        assert_eq!(Press::unpack(7), None);
    }
}
