<p align="center">
  <img src="docs/logo.png" width="140" alt="lumen logo">
</p>

<h1 align="center">lumen</h1>

<p align="center">
  <b>Lightweight RGB control for Windows.</b><br>
  2.9 MB of RAM in the background. Around 1,000 supported devices. No bloat.
</p>

<p align="center">
  <a href="../../releases/latest"><b>⬇ Download the latest version</b></a>
</p>

<p align="center">
  <img src="docs/preview.png" width="820" alt="lumen preview">
</p>

---

## Why lumen?

Most RGB apps are built on a full browser engine and use hundreds of megabytes of RAM just to keep your LEDs on.
lumen is a small native app written in Rust.

| | RAM (measured on my PC) |
|---|---|
| Typical RGB app | ~600 MB, all the time |
| lumen, window open | ~80 MB |
| **lumen, background** | **~2.9 MB** |

The window is a separate process: close it and its memory is freed. Your lights keep running from the tray.

## Features

<img src="docs/effects.gif" width="300" align="right" alt="effects">

- **Effects:** Stripe Wave, Theme Wave, Screen Ambience, Starlight, Comet, Rainbow, Breathing, Gradient, Static
- **Screen Ambience:** your LEDs follow the colors on your monitor
- **LED Studio:** stack effect layers with blend modes and build your own creations
- **17 color themes:** Neon Tokyo, Sakura, Aurora, Vaporwave, Kitsune and more
- **Fully customizable UI:** 5 skins, accent colors, corner radius, zoom, compact mode
- **16 languages:** English, Deutsch, 日本語, 简体中文, 繁體中文, 한국어, Русский, Українська, Türkçe, Español, Français, Italiano, Português (BR), Polski, Nederlands, Tiếng Việt
- **Plays nice with other apps:** add apps like your headset or keyboard software to the allow list, and lumen leaves their devices alone. No flickering, no fighting over the same LEDs.
- **Autostart** straight into the tray, without a window

<br clear="right">

## Supported hardware

lumen uses its own native drivers where possible and **OpenRGB** for everything else.

| Source | Devices |
|---|---|
| Native | Gigabyte RGB Fusion 2 mainboards (incl. ARGB headers), Windows Dynamic Lighting (LampArray) devices |
| Via OpenRGB | ~1,000 devices from ASUS, MSI, Gigabyte, Corsair, Razer, Logitech, HyperX, SteelSeries, NZXT, ASRock, Lian Li, Cooler Master and more: fans, RAM, GPUs, keyboards, mice, headsets |

The setup can install OpenRGB for you. For the full list, see the [OpenRGB supported devices](https://openrgb.org/devices.html).

Device not detected? Run `lumen-scan.exe` from the install folder and open an issue with the `scan-report.txt` it creates.

## Install

1. Download `lumen-setup-x.y.z.exe` from [Releases](../../releases/latest).
2. Run it. No admin rights needed. Optionally let it install OpenRGB and PawnIO.
3. Done. lumen starts and sits in your tray.

> **"Windows protected your PC"?**
> lumen is new and not code-signed yet, so SmartScreen shows a warning.
> Click **More info → Run anyway**. You can check the file against the SHA-256 checksum in the release notes.

**Requirements:** Windows 10 or 11 (64-bit). Nothing else: the runtime is built in.

**RAM and GPU lighting** need administrator rights (tray menu → *Restart as administrator*).

## Privacy

lumen runs fully offline. No account, no telemetry, no ads.

## Known limitations

- Native RAM lighting is still in progress. For now, RAM is handled through OpenRGB.
- Some smaller keyboard brands (e.g. Royal Kludge) are not supported yet.

## Feedback

Found a bug or want your device supported? [Open an issue](../../issues).

## Credits

- [OpenRGB](https://openrgb.org) for the huge device database
- [PawnIO](https://pawnio.eu) for safe low-level hardware access
