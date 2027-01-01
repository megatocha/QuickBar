# Changelog

The text under a version becomes the description of its release. What came before 0.4.0 is on the [releases page](https://github.com/megatocha/QuickBar/releases).

## 0.4.1

The settings are split into sections, so there is no long list to look through.

- **Window**: the round buttons and their names, the player, the slider of the microphone.
- **Sliders**: their color, buttons − and +, the step of the wheel.
- **Brightness** and **Keyboard language** are the same pages as before.
- **System**: Win+A, the icons at the clock, start with Windows, updates.

The language of QuickBar, its version and "Close QuickBar" stay on the first page of the settings.

GitHub builds this version and the next ones from the code, and signs where the file came from. The README tells how to check it.

The exe is not signed with a certificate, so Windows may warn at the first start.

## 0.4.0

QuickBar now works on laptops the way it does on desktops, and shows the charge of the battery.

- On a computer with a battery, clicks on the network and sound icons at the clock opened the window of Windows, and there was no sun. Now they open QuickBar.
- The charge stands at the bottom of the window, with a bolt when the laptop is plugged in and a plus while it saves energy. A click opens the power settings of Windows.
- Three new round buttons: energy saver, airplane mode and hotspot. Add them in the settings, on the page "Buttons".
- With a weak signal the Wi-Fi icon keeps its shape, and the missing arcs are pale.

The energy saver button needs Windows 11 24H2. On older versions, and whenever one of the three can't be switched, the page of Windows for it opens instead. The airplane mode and the hotspot have not been tried on a real laptop yet.

Versions 0.2.0 and later update themselves. The exe is not signed, so Windows may warn at the first start.
