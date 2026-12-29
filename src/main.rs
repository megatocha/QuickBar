#![windows_subsystem = "windows"]

use barkit::instance::Instance;
use barkit::{shell, update};
use quickbar::lang::{Lang, fill};
use quickbar::settings::Store;
use quickbar::{PROGRAM, app};
use windows::core::w;

fn main() {
    if let Some(code) = PROGRAM.asked() {
        std::process::exit(code);
    }
    let windows = shell::Windows::current();
    if !windows.suits() {
        let lang = Lang::system();
        let text = fill(lang.needs_windows_11_text, [("windows", &format!("Windows {windows}"))]);
        return shell::say(lang.needs_windows_11, &text);
    }
    // The second one makes the first show its window.
    let Some(instance) = Instance::new(w!("Local\\QuickBar"), app::HUB_CLASS, app::WM_OPEN) else { return };
    let store = Store::open();
    let lang = store.settings.lang();
    let updates = PROGRAM.possible().then(|| PROGRAM.download());
    match app::run(store, updates) {
        Ok(app::Exit::Quit) => {}
        Ok(app::Exit::Restart) => {
            // Otherwise the new version would take us for a program that is already running.
            drop(instance);
            update::restart();
        }
        Err(error) => shell::say(lang.failed, &format!("{error}\n\nWindows {windows}\n\n{}", lang.failed_text)),
    }
}
