# QuickBar for coding agents

Quick settings in place of the ones of Windows 11, and the brightness of every monitor. Rust 2024 and the Windows API, one exe, no installer.
What it shares with BudsBar lives in [barkit](https://github.com/megatocha/barkit): the canvas, the themes, the taskbar, the animations, updates, Bluetooth devices, the icons of sound devices, the pictures of headphones, the only instance, the settings file. What both programs need goes there and not into both.
It is taken from GitHub: after a change there push it and run `cargo update barkit barkit-res`.
The brightness was a program of its own, TwinkleBar. Its history up to the merge is in that repository, and so is the widget it had.

## Commands

```powershell
cargo fmt
cargo clippy --all-targets          # must print no warnings
cargo test --lib                    # a second or two
bash live.sh                        # reads the real devices, players and settings, changes nothing
cargo run --example snapshot -- <folder> [en|ru|uk]     # every state of the interface as PNG files
cargo run --example snapshot -- docs readme             # the pictures of both READMEs
cargo run --example icon            # assets\logo.png and assets\quickbar.ico
./build.ps1                         # tests and dist\QuickBar.exe
```

Visual Studio and the Windows SDK are not needed, `build.ps1` installs the toolchain.

## Where things are

| File | What it does |
| --- | --- |
| `src/app.rs` | Windows, the message loop, input, when to draw |
| `src/app/cover.rs` | The window over the network and sound icons: the sun, the wheel |
| `src/app/wipe.rs` | Takes the icons of Windows away under ours: effects of the compositor, live and in both themes |
| `src/app/fade.rs` | Melts one frame into another when names, icons or marks change |
| `src/app/strip.rs` | The strip with the languages of the keyboard: what the keys do, its own window |
| `src/app/badge.rs` | The window over the letters of the language at the clock |
| `src/app/light.rs` | The schedule at work, monitors that come and go |
| `src/ui.rs` | Lays out and draws the pages, knows nothing about windows |
| `src/ui/light.rs` | Draws the sun over the icon, the sliders and the pages of the brightness |
| `src/ui/strip.rs` | Draws the strip and the page with its settings |
| `src/hand.rs` | A mouse that holds a slider: taking it without a jump, the scale with every percent |
| `src/monitors.rs` | What is known about every monitor and what is wanted from it |
| `src/screens.rs`, `src/ddc.rs`, `src/panel.rs` | A thread for every monitor, DDC/CI, built-in screens |
| `src/schedule.rs` | The curve of the day |
| `src/keys.rs` | Catches Win+A, Win+Space, Alt+Shift and Caps Lock. `Watch` decides, and it is tested without a keyboard |
| `src/layouts.rs` | The languages of the keyboard, which one was before, changing them |
| `src/tray.rs` | Finds the network and sound icons and the letters of the language on the taskbar |
| `src/audio.rs`, `src/exe.rs` | Volumes, devices, programs with their names, icons and windows |
| `src/battery.rs` | The charge of a laptop |
| `src/bluetooth.rs` | The adapter, paired devices, connecting |
| `src/media.rs` | What plays now and what the other players have, the cover and the blurred background |
| `src/network.rs` | What the computer is connected to, the hotspot |
| `src/switches.rs` | Do not disturb, night light, theme, sleep, energy saver, airplane mode |
| `src/lib.rs` | `PROGRAM`: where updates come from. Only builds of `build.ps1` update themselves |
| `src/settings.rs` | `%APPDATA%\QuickBar\QuickBar.ini` |
| `src/lang/` | Texts, one file per language |

## Rules

- **Stay light.** The exe is under 1 MB, no processor time while nothing changes. No new dependencies, no timers that poll, no redrawing of what hasn't changed. Changes in Windows are followed only while the window is open.
- **The interface never waits.** Every source is a thread that takes commands and posts `WM_NEWS`. The window opens with what was known before, shows a click at once and corrects itself when the answer comes.
- **Only the brightness is written to monitors**: codes 0x10, 0x13 and 0x6B. Another code may break the settings of somebody's monitor.
- **The only requests to the network are updates**, in `update` of barkit, and with updates turned off there are none until somebody clicks the version in the settings. Both READMEs promise that.
- **An update must not be noticed.** The program restarts by itself only when nothing that lives in its memory is lost, see `try_restart`. A click on the version restarts at once, but not over "Keep awake" or a brightness set by hand: they need a second click.
- **The hook does nothing but look at the key.** While it thinks, the whole system waits.
- **The strip with the languages never takes the focus.** The language changes in the window that has it, and Windows hands it on to the rest. A click inside the taskbar does take it, so the badge gives it back at once. A press goes to the next language of the list, like in Windows: the owner is used to it. The languages never change places. A quick press shows the small strip, and it grows only while the keys are held.
- **The color of the taskbar is never measured.** It changes with every window that comes to the front, and a measured patch is always late. The compositor wipes the icons itself, see `wipe.rs`. If it can't, the icons of Windows stay and there is no sun.
- **Nothing opens over a full screen.** A test that opens the window or presses keys first checks that no game or film is in front.
- **Texts live only in `src/lang`.** A new line goes into every language file, and `every_language_fits` checks that they fit. The tone is formal and neutral.
- **Keep logic apart from Windows.** What can be tested without a window goes to a source, `settings.rs` or `ui.rs`, with a test next to it.
- **Look at what you changed.** After any change in the interface run `snapshot` and open the pictures: light, dark and high contrast. Then take the pictures in `docs/` again and commit them together with the change.
- No device names with people's names, Bluetooth addresses or paths with a user name in tests and pictures.
- Comments explain why, not what. English, short sentences. No `unwrap` on anything that comes from outside.
- A commit starts with a verb: `Add`, `Fix`, `Draw`.
- Versions are `major.minor.patch`: fixes change the last number, new features the middle one, the first one only with the owner's consent. Tags and releases only when the owner asks. GitHub builds and publishes: for a release put the version into `Cargo.toml` and its text into `CHANGELOG.md`, take the pictures, commit, push, rehearse, push the tag `v0.1.0`. The steps are in `docs/publishing.ru.md`. The file is always called `QuickBar.exe`, and it must answer `--version` with the exit code 0: installed programs look for that name and start the new exe this way before they take it. Before the tag scan the exe of the rehearsal with Defender and let it run for two minutes. After the release read what VirusTotal said in Actions and complain to Microsoft if its engine is wrong, see `docs/publishing.ru.md`.

## What nobody has checked yet

The live window: the lists of devices that open on the page with the sound, connecting headphones, night light, do not disturb, the airplane mode and the hotspot (the calls go through, but nobody has turned them on), the buttons of the player: shuffle, repeat, speed, jumps, switching between players and bringing the window of a program to the front. Until now the reading of the system, the wheel over the icons, the languages of the keyboard, the pictures and the unit tests have been checked. `wipe.rs` was checked in the running program on a light taskbar, and in the dark theme only on a sample window. The languages were not checked in old consoles, in programs from the Store and with input methods like the Chinese one. On a laptop with Wi-Fi Win+A, clicks on the icons, the sun and the charge work: with a battery the icons have other classes, see `tray.rs`. Whether the slider changes its built-in screen nobody has said. There was also no second monitor, no HDR and no taskbar at another edge of the screen.
