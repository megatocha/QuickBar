# QuickBar

Quick settings for Windows 11 that open in place of the ones of Windows: from Win+A and from the network and sound icons at the clock. The taskbar stays the way it is.

**English** · [Русский](README.ru.md)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/windows-en-dark.png">
  <img src="docs/windows-en-light.png" alt="The window, the page with the sound and the choice of buttons">
</picture>

- **Player.** Cover, track, buttons and a line to seek. If several programs play, a button switches between them. A click on the cover opens the program.
- **Internet and Bluetooth.** The circle switches, the rest of the tile opens a list. Bluetooth shows the charge of the headphones, and a click in the list connects and disconnects them.
- **Round buttons.** Eight to choose from: do not disturb, night light, microphone, screenshot, dark theme, keep awake, project, screen off. They are dragged to reorder, their names can be hidden.
- **Sound.** The name of the device at the bottom opens the outputs, the inputs and the volume of every program on one page.
- **The wheel** over the icons at the clock changes the volume and shows only the slider for a second. The middle button mutes, the right one opens the page with the sound.
- The player, a slider for the microphone, the color of the sliders and the step of the wheel are in the settings. So are Win+A and the icons: each can be given back to Windows.
- English, Russian and Ukrainian, light, dark and high-contrast themes, the keyboard.

## Numbers

The exe is 0.7 MB. In the background it takes 6 MB of its own memory and 0.02 s of processor time in 50 s. Measured on Windows 11 24H2.

## What it does not do

- Choosing a Wi-Fi network, a VPN and pairing a new device open the windows of Windows.
- There is no brightness, it is in [TwinkleBar](https://github.com/megatocha/TwinkleBar).
- Win+A does not reach QuickBar while a window of a program started as administrator is in front: Windows does not let the keys through. The window of Windows opens then. The same happens on purpose while something runs in full screen.
- Bluetooth Low Energy devices, most mice among them, are not in the list.

Do not disturb, night light and switching the output have no public interface in Windows. They work the way they do in other open programs, and an update of Windows may break them.

## Not tested yet

The live window: Win+A, clicks on the icons, connecting headphones, night light and do not disturb. Until now only the reading of the system, the pictures and the unit tests have been checked. There was also no Wi-Fi, no laptop, no second monitor and no taskbar at another edge of the screen.

## Build

```powershell
./build.ps1
```

The script needs only [rustup](https://rustup.rs) and [barkit](https://github.com/megatocha/barkit) in the folder next to this one. The result is `dist\QuickBar.exe`. To remove the program, turn off its start with Windows in the settings, close it and delete the exe and `%APPDATA%\QuickBar`.
