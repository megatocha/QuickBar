<p align="center"><img src="assets/logo.png" width="96" alt=""></p>

<h1 align="center">QuickBar <a href="https://github.com/megatocha"><picture><source media="(prefers-color-scheme: dark)" srcset=".github/leafen/title-dark.svg"><img align="right" src=".github/leafen/title-light.svg" width="20%" alt="leafen.eu" title="leafen.eu"></picture></a><picture><img align="left" src=".github/leafen/gap.svg" width="20%" alt=""></picture></h1>

<p align="center">Quick settings for Windows 11 in place of the ones of Windows: sound, brightness, player, Bluetooth, keyboard languages.</p>

<p align="center">
  <a href="https://github.com/megatocha/QuickBar/releases/latest"><picture><source media="(prefers-color-scheme: dark)" srcset="https://img.shields.io/github/v/release/megatocha/QuickBar?label=version&style=for-the-badge&color=1b6fa8&labelColor=262b33&logo=github&logoColor=white"><img src="https://img.shields.io/github/v/release/megatocha/QuickBar?label=version&style=for-the-badge&color=1b6fa8&labelColor=e6e9ed&logo=github&logoColor=1f2328" height="28" alt="Latest version"></picture></a>
  <a href="LICENSE"><picture><source media="(prefers-color-scheme: dark)" srcset="https://img.shields.io/badge/license-MIT-1b6fa8?style=for-the-badge&color=1b6fa8&labelColor=262b33&logo=opensourceinitiative&logoColor=white"><img src="https://img.shields.io/badge/license-MIT-1b6fa8?style=for-the-badge&color=1b6fa8&labelColor=e6e9ed&logo=opensourceinitiative&logoColor=1f2328" height="28" alt="MIT license"></picture></a>
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="https://skillicons.dev/icons?i=rust%2Cwindows%2Cpowershell&theme=dark">
    <img src="https://skillicons.dev/icons?i=rust,windows,powershell&theme=light" height="40" alt="Built with Rust, the Windows API and PowerShell">
  </picture>
</p>

<p align="center"><b>English</b> · <a href="README.ru.md">Русский</a></p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/en/hero-dark.png">
    <img src="docs/images/en/hero-light.png" width="360" alt="The window of QuickBar: the player, internet and Bluetooth, round buttons, the sliders of the brightness and the volume">
  </picture>
</p>

<h3 align="center"><a href="https://github.com/megatocha/QuickBar/releases/latest/download/QuickBar.exe">Download QuickBar.exe</a></h3>

<table align="center">
  <tr>
    <td align="center" width="25%"><h3>0.9 MB</h3>one file,<br>nothing to install</td>
    <td align="center" width="25%"><h3>9 MB</h3>of memory<br>in the background</td>
    <td align="center" width="25%"><h3>0.1%</h3>of one core<br>in the background</td>
    <td align="center" width="25%"><h3>0</h3>accounts, ads<br>and telemetry</td>
  </tr>
</table>

<sub>Measured on Windows 11 24H2 with one monitor: private memory of the process, and 0.05 s of processor time in 50 s. How it stays small is described [below](#why-it-is-small).</sub>

## What it does

It opens from Win+A and from the network and sound icons at the clock. The taskbar itself stays the way it is, only a sun with the brightness stands in place of the network icon.

- **Player.** Lies on the blurred cover: track, artist, album, a line to seek, shuffle and repeat. Films and long recordings get jumps by 10 and 30 seconds instead. A click opens a page with a large cover, the speed, the volume of the program and the other players, which can be started and stopped from there. Only buttons that the program supports are shown.
- **Internet and Bluetooth.** The circle switches, the rest of the tile opens a list. Bluetooth shows the charge of the headphones, and a click in the list connects and disconnects them.
- **Round buttons.** Twelve to choose from: do not disturb, night light, microphone, screenshot, dark theme, keep awake, project, screen off, the schedule of the brightness, energy saver, airplane mode, hotspot. They are dragged to reorder, their names can be hidden.
- **Sound.** The name of the device at the bottom opens a page with the output, the input and the volume of every program. A click on a device opens the list to choose another one. Popular headphones are drawn the way they look, from Galaxy Buds to WH-1000XM5.
- **Battery.** On a laptop its charge stands at the bottom, with a sign when it is plugged in or saves energy. A click opens the power settings of Windows.
- **Brightness.** Every monitor has a slider. Several monitors can move together and keep the difference between them.
- **Schedule.** A curve for the whole day, its points are dragged with the mouse. Brightness set by hand stays until the next point. After sleep every monitor gets its brightness back.
- English, Russian and Ukrainian, light, dark and high-contrast themes, the keyboard.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/en/windows-dark.png">
    <img src="docs/images/en/windows-light.png" alt="The page of the player, the page with the sound and the schedule of the brightness">
  </picture>
</p>

### The wheel and every percent

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/en/wheel-dark.png">
    <img src="docs/images/en/wheel-light.png" alt="The sliders that the wheel shows for the brightness and the volume, and a slider that has opened a scale">
  </picture>
</p>

- The wheel over the sun changes the brightness, over the speaker the volume, and shows only the slider for a second.
- The right button opens the settings of the brightness or the page with the sound, the middle one over the speaker mutes.
- Hold a slider and keep the mouse still: it opens a scale with a mark for every percent. The wheel over a slider moves it by 1%.
- The sun has short rays below 50%. When the internet is gone, the icon of Windows comes back. At zero volume the speaker gets a cross, Windows itself shows pale waves there.

### Keyboard languages

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/en/languages-dark.png">
    <img src="docs/images/en/languages-light.png" width="728" alt="The small strip of a quick press and the large one with names, German is chosen">
  </picture>
</p>

Win+Space and Alt+Shift open a strip in place of the list of Windows. Every language always stands at the same place.

- Every press goes to the next language, with Shift to the one before. A quick press shows only a small capsule with the letters.
- Hold the keys, and it grows into buttons with names. Press again, its number by order, an arrow or click a language. Esc cancels. Nothing changes until the keys are let go.
- Caps Lock can change the language too, turn it on in the settings. Capital letters are Shift+Caps Lock then.
- A click on the letters of the language at the clock opens the same strip, the right button opens its settings.

Win+A, the sun, the icons and each of the keys for the languages can be given back to Windows in the settings. The player, the slider of the microphone, buttons − and + beside the sliders, their color and the step of the wheel are there too.

## Which monitors work

| Screen | How | What may be in the way |
| --- | --- | --- |
| External monitor | DDC/CI, commands over the video cable | DDC/CI can be turned off in the menu of the monitor itself |
| Built-in screen of a laptop | Windows | Not tested yet |

Only the brightness is written to a monitor, nothing else in its settings is touched.

## Not tested yet

The program is young. The reading of the system, the wheel over the icons, changing the language, the pictures and the unit tests have been checked. Win+A, clicks on the icons and the charge work on a laptop with Wi-Fi. The rest of the live window has not been checked: connecting headphones, night light, do not disturb, airplane mode and the hotspot. There was also no second monitor, no HDR and no taskbar at another edge of the screen. If something is wrong, [tell about it](https://github.com/megatocha/QuickBar/issues/new).

## Install

1. Download [QuickBar.exe](https://github.com/megatocha/QuickBar/releases/latest/download/QuickBar.exe) and put it into any folder.
2. Run it. The sun appears at the clock, and Win+A opens QuickBar.
3. Turn on "Start with Windows" in the settings, section "System", if you want it to start by itself.

It needs Windows 11 on a 64-bit x86 processor.

New versions install themselves: QuickBar looks for them on GitHub every four hours and restarts when its window is closed and nothing runs in full screen. This can be turned off in the settings, section "System". A click on the version at the top of the settings looks for a new one at once, installs it and restarts. Version 0.1.0 could not do it yet: close it and replace the exe with the one from the [releases page](https://github.com/megatocha/QuickBar/releases).

To remove it, turn off "Start with Windows", press "Close QuickBar" in the settings and delete the exe together with the folder `%APPDATA%\QuickBar`.

### Is it safe

The exe has no code signing certificate, so Windows may show "Windows protected your PC": press "More info" and "Run anyway".

- The SHA-256 is in the description of every release. Compare it with `Get-FileHash QuickBar.exe`
- The code is all here, and `./build.ps1` builds the program from it.
- Every release after 0.4.0 is built by GitHub from the code in this repository, not by my computer. The [log of each build](https://github.com/megatocha/QuickBar/actions/workflows/release.yml) is open.
- You can build the same file yourself, byte for byte: get the code of the release, run `./build.ps1` and compare the SHA-256. The version of Rust has to be the one in the description of the release. Version 0.4.0 was built on my computer, and [GitHub got the same file](https://github.com/megatocha/QuickBar/actions/runs/53019338054).
- GitHub signs where the releases after 0.4.0 came from. Check it with [GitHub CLI](https://cli.github.com): `gh attestation verify QuickBar.exe --repo megatocha/QuickBar`
- Some antiviruses may call it a trojan by mistake: the exe is small, new and not signed. Microsoft names such guesses of its machine learning with `!ml` at the end, for example `Wacatac.B!ml`. From version 0.4.0 on every release goes through VirusTotal, and what it said is in the log of [the release](https://github.com/megatocha/QuickBar/actions/workflows/release.yml), for 0.4.0 of [a separate check](https://github.com/megatocha/QuickBar/actions/workflows/virustotal.yml). If Defender has removed the file, this is the likely reason.
- To catch Win+A and the keys for the languages, the program gets every key press from Windows, looks only for these combinations and keeps nothing: [src/keys.rs](src/keys.rs). With all of them turned off in the settings it doesn't get them.
- It doesn't ask for administrator rights. It goes to the network only for updates: it asks GitHub for the latest release and checks the SHA-256 of what it has downloaded. With "Update automatically" turned off there are no requests until you click the version in the settings.

## What it does not do

- Choosing a Wi-Fi network, a VPN and pairing a new device open the windows of Windows.
- Win+A, Win+Space and Alt+Shift do not reach QuickBar while a window of a program started as administrator is in front: Windows does not let the keys through. Windows itself answers to them then. The same happens on purpose while something runs in full screen.
- Bluetooth Low Energy devices, most mice among them, are not in the list.

Do not disturb, night light and switching the output have no public interface in Windows. They work the way they do in other open programs, and an update of Windows may break them.

## Why it is small

- No Electron, no browser, no .NET. It is Rust and the Windows API.
- It draws by itself, with [barkit](https://github.com/megatocha/barkit), a library shared with [BudsBar](https://github.com/megatocha/BudsBar).
- It sleeps until something happens. Changes in Windows are followed only while the window is open, and only what has changed is drawn again.

## Build

You need [rustup](https://rustup.rs) and nothing else: no Visual Studio, no Windows SDK. The script installs the toolchain, runs the tests and puts the program into `dist`.

    ./build.ps1

[AGENTS.md](AGENTS.md) tells where things are and which rules the code follows.

## License <a href="https://github.com/megatocha"><picture><source media="(prefers-color-scheme: dark)" srcset=".github/leafen/line-dark.svg"><img align="right" src=".github/leafen/line-light.svg" height="38" alt="leafen.eu" title="leafen.eu"></picture></a>

[MIT](LICENSE). The codes under which monitors keep the brightness come from [Twinkle Tray](https://github.com/xanderfrangos/twinkle-tray) by Xander Frangos, MIT license. There is no other connection with that program.
