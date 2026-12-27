# QuickBar for coding agents

Quick settings in place of the ones of Windows 11. Rust 2024 and the Windows API, one exe, no installer.
What it shares with BudsBar and TwinkleBar lives in [barkit](https://github.com/megatocha/barkit): the canvas, the themes, the taskbar, the animations.
It is taken from the folder `../barkit` until its commit "Draw pictures on the canvas" is pushed. Then replace both paths in `Cargo.toml` with the git dependency, the way TwinkleBar has it.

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
| `src/ui.rs` | Lays out and draws the pages, knows nothing about windows |
| `src/keys.rs` | Catches Win+A |
| `src/tray.rs` | Finds the network and sound icons on the taskbar |
| `src/audio.rs`, `src/exe.rs` | Volumes, devices, programs with their names and icons |
| `src/bluetooth.rs`, `src/radio.rs` | The adapter, paired devices, connecting; events of the adapter |
| `src/media.rs` | What plays now, its cover and color |
| `src/network.rs` | What the computer is connected to |
| `src/switches.rs` | Do not disturb, night light, theme, sleep |
| `src/settings.rs` | `%APPDATA%\QuickBar\QuickBar.ini` |
| `src/lang/` | Texts, one file per language |

## Rules

- **Stay light.** The exe is under 1 MB, no processor time while nothing changes. No new dependencies, no timers that poll, no redrawing of what hasn't changed. Changes in Windows are followed only while the window is open.
- **The interface never waits.** Every source is a thread that takes commands and posts `WM_NEWS`. The window opens with what was known before, shows a click at once and corrects itself when the answer comes.
- **The hook does nothing but look at the key.** While it thinks, the whole system waits.
- **Nothing opens over a full screen.** A test that opens the window or presses keys first checks that no game or film is in front.
- **Texts live only in `src/lang`.** A new line goes into every language file, and `every_language_fits` checks that they fit. The tone is formal and neutral.
- **Keep logic apart from Windows.** What can be tested without a window goes to a source, `settings.rs` or `ui.rs`, with a test next to it.
- **Look at what you changed.** After any change in the interface run `snapshot` and open the pictures: light, dark and high contrast. Then take the pictures in `docs/` again and commit them together with the change.
- No device names with people's names, Bluetooth addresses or paths with a user name in tests and pictures.
- Comments explain why, not what. English, short sentences. No `unwrap` on anything that comes from outside.
- A commit starts with a verb: `Add`, `Fix`, `Draw`.
- Versions are `major.minor.patch`: fixes change the last number, new features the middle one, the first one only with the owner's consent. Tags and releases only when the owner asks.

## What nobody has checked yet

The live window: Win+A, clicks on the icons, connecting headphones, night light and do not disturb. Until now only the reading of the system, the pictures and the unit tests have been checked. There was also no Wi-Fi, no laptop, no second monitor and no taskbar at another edge of the screen.
