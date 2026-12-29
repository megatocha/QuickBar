#![windows_subsystem = "windows"]

use barkit::shell;
use quickbar::app;
use quickbar::lang::{Lang, fill};
use quickbar::settings::Store;
use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError, LPARAM, WPARAM};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow, FindWindowW, PostMessageW};
use windows::core::w;

fn main() {
    let windows = shell::Windows::current();
    if !windows.suits() {
        let lang = Lang::system();
        let text = fill(lang.needs_windows_11_text, [("windows", &format!("Windows {windows}"))]);
        return shell::say(lang.needs_windows_11, &text);
    }
    let _instance = unsafe {
        let instance = CreateMutexW(None, false, w!("Local\\QuickBar"));
        if GetLastError() == ERROR_ALREADY_EXISTS {
            // Already running: let it show its window.
            let _ = AllowSetForegroundWindow(ASFW_ANY);
            if let Ok(hub) = FindWindowW(app::HUB_CLASS, None) {
                let _ = PostMessageW(Some(hub), app::WM_OPEN, WPARAM(0), LPARAM(0));
            }
            return;
        }
        instance
    };
    let store = Store::open();
    let lang = store.settings.lang();
    if let Err(error) = app::run(store) {
        shell::say(lang.failed, &format!("{error}\n\nWindows {windows}\n\n{}", lang.failed_text));
    }
}
