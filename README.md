<p align="center">
  <img src="docs/logo.png" width="130" alt="lumen">
</p>

<h1 align="center">lumen</h1>

<p align="center">Lightweight RGB control for Windows, written in Rust.</p>

<p align="center">
  <img src="docs/preview.png" width="820" alt="lumen screenshot">
</p>

---

I was using SignalRGB and it sat at around 600 MB of RAM all day just to keep my LEDs on, so I wrote my own. lumen is a small native app. The part that drives the LEDs runs in the background on about 3 MB of RAM (measured on my PC), and the window is a separate process that frees its memory again when you close it.

## Features

<img src="docs/effects.gif" width="280" align="right" alt="effects">

- Effects: Stripe Wave, Theme Wave, Screen Ambience, Starlight, Comet, Rainbow, Breathing, Gradient, Static
- Screen Ambience makes your LEDs follow what's on your monitor
- LED Studio: stack effect layers with blend modes and save your own effects
- 17 color themes, several UI skins, accent colors, zoom, compact mode
- 16 languages
- Allow list for other RGB software (iCUE, G HUB, NGENUITY, ...). While one of them is running, lumen leaves its devices alone, so nothing flickers.
- Starts with Windows straight into the tray

<br clear="right">

## Supported hardware

lumen has its own drivers for a few things and uses [OpenRGB](https://openrgb.org) for the rest.

- **Native:** Gigabyte RGB Fusion 2 boards (including the ARGB headers), Windows Dynamic Lighting / LampArray devices
- **Through OpenRGB:** roughly 1,000 devices from ASUS, MSI, Corsair, Razer, Logitech, HyperX, SteelSeries, NZXT, Lian Li and others. See the [OpenRGB device list](https://openrgb.org/devices.html).

The installer can set up OpenRGB for you. If your device doesn't show up, run `lumen-scan.exe` from the install folder and attach the `scan-report.txt` to an issue.

RAM and GPU lighting need admin rights (tray menu > Restart as administrator).

## Install

Download `lumen-setup-x.y.z.exe` from the [releases](../../releases/latest) and run it. No admin rights needed, and the Visual C++ runtime is built in.

The installer isn't code-signed yet, so SmartScreen will probably warn you. Click "More info" and then "Run anyway".

Requires Windows 10 or 11 (64-bit).

## Building

You need [Rust](https://rustup.rs) with the MSVC toolchain.

```
cargo build --release
```

`build-installer.bat` builds everything and creates the installer with Inno Setup 6.

The code is split up like this:

| | |
|---|---|
| `src/engine.rs` | main loop: config reload, device discovery, sending frames |
| `src/effects.rs` | all effects, no dependencies, has its own tests |
| `src/drivers/` | Gigabyte, LampArray, Corsair RAM (SMBus) and the OpenRGB client |
| `src/ui.rs` | the window (egui), runs as `lumen.exe --ui` |
| `src/tray.rs` | tray icon and menu |
| `i18n/` | translations, one `key = text` file per language |

## Known issues

- Native RAM lighting is still work in progress, RAM goes through OpenRGB for now.
- Some smaller keyboard brands (e.g. Royal Kludge) aren't supported yet.

## Privacy

lumen works completely offline. No account, no telemetry.

## Credits

- [OpenRGB](https://openrgb.org) for the device support and protocol docs
- [PawnIO](https://pawnio.eu) for safe SMBus access

## License

MIT, see [LICENSE](LICENSE).
