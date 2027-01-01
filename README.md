# soundcore Buds for rustyfiles

Battery levels and noise control for the **soundcore P41i**, in the [rustyfiles](https://github.com/gelenmedya/rustyfiles) Dock or on the Windows taskbar.

![Controls](docs/controls.png) ![Settings](docs/settings.png)

## What it does

- Shows the battery of the left earbud, right earbud and case. The earbuds report it in steps of 20%.
- Switches between ANC (High, Mid, Low, Adaptive), Transparent and Off.
- Turns Game Mode, Movie Mode and Touch Tone on and off.
- Follows the rustyfiles theme, accent, font, text size and language while it runs.
- Connects only when Windows already reports the earbuds as connected, so it does not pull them away from a phone.

Left-click the widget for the controls and right-click it for quick options. The gear icon opens the settings.

## Supported earbuds

Only the soundcore P41i (model 3937) is supported. It was tested on firmware 01.37, on Windows 11 x64. Not tested: ARM64, and the charging indicator.

## Privacy and removal

- No network requests. It talks to the paired earbuds over local Bluetooth (RFCOMM) only.
- Settings are in `%APPDATA%\soundcorebuds\settings.toml` and stay there after removal.
- Starting with Windows is off until you turn it on. `soundcorebuds.exe --uninstall` removes that entry and stops a running copy.

## Install

Download the ZIP for your processor from [Releases](https://github.com/H1LL/soundcorebuds/releases), extract it and run `soundcorebuds.exe`.

## Build

Needs stable Rust on Windows.

```powershell
cargo test
cargo build --release
```

To install your own build beside the other add-ons, copy `target\release\soundcorebuds.exe` into `dist` and run `.\install.ps1`. `.\install.ps1 -Remove` removes it.

## Credits

Based on [CMF Buds](https://github.com/D1verlin/cmfbuds) by D1verlin (MIT). [OpenSCQ30](https://github.com/Oppzippy/OpenSCQ30) was the reference for the soundcore protocol; none of its code is used here.

This is an unofficial project. It is not affiliated with Anker or soundcore.

## Licence

MIT, see [LICENSE](LICENSE).
