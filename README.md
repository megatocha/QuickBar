# QuickBar

Quick settings for Windows 11 that open in place of the ones of Windows, from Win+A and from the network and sound icons at the clock, and the brightness of every monitor on the taskbar. The taskbar itself stays the way it is.

**English** · [Русский](README.ru.md)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/windows-en-dark.png">
  <img src="docs/windows-en-light.png" alt="The window, the page with the sound and the schedule of the brightness">
</picture>

- **Player.** Cover, track, buttons and a line to seek. If several programs play, a button switches between them. A click on the cover opens the program.
- **Internet and Bluetooth.** The circle switches, the rest of the tile opens a list. Bluetooth shows the charge of the headphones, and a click in the list connects and disconnects them.
- **Round buttons.** Nine to choose from: do not disturb, night light, microphone, screenshot, dark theme, keep awake, project, screen off, the schedule of the brightness. They are dragged to reorder, their names can be hidden.
- **Sound.** The name of the device at the bottom opens the outputs, the inputs and the volume of every program on one page.
- **Brightness.** Every monitor has a slider in the window, and its own taskbar has a widget: a sun with the percentage, only the sun or a small slider. The wheel over the widget changes the brightness, a click opens the window, the right button opens the settings of the brightness. Several monitors can move together and keep the difference between them.
- **Schedule.** A curve for the whole day, its points are dragged with the mouse. Brightness set by hand stays until the next point. After sleep every monitor gets its brightness back.
- **The wheel** over the icons at the clock changes the volume and shows only the slider for a second. The middle button mutes, the right one opens the page with the sound.
- The player, a slider for the microphone, the color of the sliders and the step of the wheel are in the settings. So are Win+A and the icons: each can be given back to Windows.
- The widget stands by the clock or on the left and makes room for the widgets of other programs. With the one of [BudsBar](https://github.com/megatocha/BudsBar) it changes places from the settings.
- English, Russian and Ukrainian, light, dark and high-contrast themes, the keyboard.

External monitors are controlled over DDC/CI, which can be turned off in the menu of the monitor itself. Built-in screens of laptops are controlled through Windows.

## Numbers

The exe is 0.9 MB. Without the brightness the program took 6 MB of its own memory in the background and 0.02 s of processor time in 50 s, measured on Windows 11 24H2. With the brightness it has not been measured yet.

## What it does not do

- Choosing a Wi-Fi network, a VPN and pairing a new device open the windows of Windows.
- Win+A does not reach QuickBar while a window of a program started as administrator is in front: Windows does not let the keys through. The window of Windows opens then. The same happens on purpose while something runs in full screen.
- Bluetooth Low Energy devices, most mice among them, are not in the list.

Do not disturb, night light and switching the output have no public interface in Windows. They work the way they do in other open programs, and an update of Windows may break them.

## Not tested yet

The live window: Win+A, clicks on the icons, connecting headphones, night light, do not disturb and the widget with the brightness. Until now only the reading of the system, the pictures and the unit tests have been checked. There was also no Wi-Fi, no laptop, no second monitor, no HDR and no taskbar at another edge of the screen.

## Build

```powershell
./build.ps1
```

The script needs only [rustup](https://rustup.rs), the rest is downloaded. The result is `dist\QuickBar.exe`. To remove the program, turn off its start with Windows in the settings, close it and delete the exe and `%APPDATA%\QuickBar`.

The codes under which monitors keep the brightness come from [Twinkle Tray](https://github.com/xanderfrangos/twinkle-tray) by Xander Frangos, MIT license. There is no other connection with that program.
