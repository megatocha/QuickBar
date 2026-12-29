# QuickBar

Quick settings for Windows 11 that open in place of the ones of Windows, from Win+A and from the network and sound icons at the clock. A sun with the brightness stands there in place of the network icon. The taskbar itself stays the way it is.

**English** · [Русский](README.ru.md)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/windows-en-dark.png">
  <img src="docs/windows-en-light.png" alt="The window, the player, the page with the sound and the schedule of the brightness">
</picture>

- **Player.** Lies on the blurred cover: track, artist, album, a line to seek, shuffle and repeat. Films and long recordings get jumps by 10 and 30 seconds instead. A click opens a page with a large cover, the genre, the speed, the volume of the program and the other players, which can be started and stopped from there. The link at the bottom brings the window of the program to the front. Only buttons that the program supports are shown.
- **Internet and Bluetooth.** The circle switches, the rest of the tile opens a list. Bluetooth shows the charge of the headphones, and a click in the list connects and disconnects them.
- **Round buttons.** Nine to choose from: do not disturb, night light, microphone, screenshot, dark theme, keep awake, project, screen off, the schedule of the brightness. They are dragged to reorder, their names can be hidden.
- **Sound.** The name of the device at the bottom opens a page with the output, the input and the volume of every program. A click on a device opens the list to choose another one.
- **Brightness.** Every monitor has a slider in the window. In place of the network icon stands a sun, with short rays below 50%. When the internet is gone, the icon of Windows comes back. At zero volume the speaker gets a cross, Windows itself shows pale waves there. Several monitors can move together and keep the difference between them.
- **Schedule.** A curve for the whole day, its points are dragged with the mouse. Brightness set by hand stays until the next point. After sleep every monitor gets its brightness back.
- **The wheel** over the sun changes the brightness, over the speaker the volume, and shows only the slider for a second. The right button opens the settings of the brightness or the page with the sound, the middle one over the speaker mutes.
- **Every percent.** Hold a slider and keep the mouse still: it opens a scale with a mark for every percent. The wheel over a slider moves it by 1%. Buttons − and + beside the sliders can be turned on in the settings.
- The player, a slider for the microphone, the color of the sliders and the step of the wheel over the icons are in the settings. So are Win+A, the sun and the icons: each can be given back to Windows.
- English, Russian and Ukrainian, light, dark and high-contrast themes, the keyboard.

External monitors are controlled over DDC/CI, which can be turned off in the menu of the monitor itself. Built-in screens of laptops are controlled through Windows.

## Installation

Download [QuickBar.exe](https://github.com/megatocha/QuickBar/releases/latest/download/QuickBar.exe), put it into any folder and run it. The exe is not signed, so Windows may show a blue window at the first start: "More info", then "Run anyway". QuickBar does not look for updates, new versions are on the [releases page](https://github.com/megatocha/QuickBar/releases).

## Numbers

The exe is 0.9 MB. In the background it takes 7 MB of its own memory and 0.05 s of processor time in 50 s. Measured on Windows 11 24H2 with one monitor.

## What it does not do

- Choosing a Wi-Fi network, a VPN and pairing a new device open the windows of Windows.
- Win+A does not reach QuickBar while a window of a program started as administrator is in front: Windows does not let the keys through. The window of Windows opens then. The same happens on purpose while something runs in full screen.
- Bluetooth Low Energy devices, most mice among them, are not in the list.

Do not disturb, night light and switching the output have no public interface in Windows. They work the way they do in other open programs, and an update of Windows may break them.

## Not tested yet

The live window: Win+A, clicks on the icons, connecting headphones, night light and do not disturb. Until now the reading of the system, the wheel over the icons, the pictures and the unit tests have been checked. There was also no Wi-Fi, no laptop, no second monitor, no HDR and no taskbar at another edge of the screen.

## Build

```powershell
./build.ps1
```

The script needs only [rustup](https://rustup.rs), the rest is downloaded. The result is `dist\QuickBar.exe`. To remove the program, turn off its start with Windows in the settings, close it and delete the exe and `%APPDATA%\QuickBar`.

The codes under which monitors keep the brightness come from [Twinkle Tray](https://github.com/xanderfrangos/twinkle-tray) by Xander Frangos, MIT license. There is no other connection with that program.
