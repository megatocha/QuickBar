//! Win+A opens this window and not the one of Windows.
//!
//! Explorer keeps the combination for itself and gives it to nobody, so the key has to be caught before Explorer
//! sees it. The hook lives in a thread of its own that does nothing else: while such a hook thinks, the whole system
//! waits for the key.

use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

static HUB: AtomicIsize = AtomicIsize::new(0);
static MESSAGE: AtomicIsize = AtomicIsize::new(0);
/// The key is down and has been taken: Explorer must not see it going up either.
static TAKEN: AtomicBool = AtomicBool::new(false);
/// A key that means nothing to anybody.
const NOTHING: VIRTUAL_KEY = VIRTUAL_KEY(0xE8);

/// Catches the keys until it is dropped.
pub struct Keys {
    thread: u32,
}

impl Keys {
    /// `message` is posted to `window` on every Win+A.
    pub fn new(window: HWND, message: u32) -> Option<Self> {
        HUB.store(window.0 as isize, Ordering::Relaxed);
        MESSAGE.store(message as isize, Ordering::Relaxed);
        let (answer, answered) = std::sync::mpsc::channel();
        let thread = std::thread::Builder::new().name("keys".into()).stack_size(256 * 1024);
        thread
            .spawn(move || unsafe {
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
        answered.recv().ok().flatten().map(|thread| Self { thread })
    }
}

impl Drop for Keys {
    fn drop(&mut self) {
        let _ = unsafe { PostThreadMessageW(self.thread, WM_QUIT, WPARAM(0), LPARAM(0)) };
    }
}

unsafe extern "system" fn on_key(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        if code == HC_ACTION as i32 {
            let key = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
            if key.vkCode == VK_A.0 as u32 {
                let down = matches!(wparam.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
                if !down {
                    if TAKEN.swap(false, Ordering::Relaxed) {
                        return LRESULT(1);
                    }
                } else if TAKEN.load(Ordering::Relaxed) {
                    // The key is held, that is not another press.
                    return LRESULT(1);
                } else if ours() {
                    TAKEN.store(true, Ordering::Relaxed);
                    // Win that goes up alone opens the Start menu, so somebody has to be there between.
                    tap(NOTHING);
                    let window = HWND(HUB.load(Ordering::Relaxed) as _);
                    let _ = PostMessageW(Some(window), MESSAGE.load(Ordering::Relaxed) as u32, WPARAM(0), LPARAM(0));
                    return LRESULT(1);
                }
            }
        }
        CallNextHookEx(None, code, wparam, lparam)
    }
}

/// Win and nothing else with it.
fn ours() -> bool {
    let held = |key: VIRTUAL_KEY| unsafe { GetAsyncKeyState(key.0 as i32) } < 0;
    let win = held(VK_LWIN) || held(VK_RWIN);
    // A game may need the key more, and our window would push the game off the screen.
    win && ![VK_CONTROL, VK_MENU, VK_SHIFT].into_iter().any(held) && !barkit::shell::fullscreen_app()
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
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: key, dwFlags: flags, ..Default::default() } },
    };
    unsafe { SendInput(&[input(KEYBD_EVENT_FLAGS(0)), input(KEYEVENTF_KEYUP)], size_of::<INPUT>() as i32) };
}
