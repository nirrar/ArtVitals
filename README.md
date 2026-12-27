<div align="center">

# ArtVitals

### Know how your game and PC are doing - at a glance.

A lightweight in-game overlay for Windows: FPS and 1% lows, temperatures, load, clocks, power and fans.<br>
One portable exe. No installer, no injection, no other monitoring app in the background.

[![Release](https://img.shields.io/github/v/release/nirrar/ArtVitals?label=release&color=3b82f6)](https://github.com/nirrar/ArtVitals/releases/latest)
[![Windows 10/11](https://img.shields.io/badge/Windows-10%20%7C%2011-0ea5e9?logo=windows&logoColor=white)](#quick-start)
[![Rust](https://img.shields.io/badge/Rust-2024-f97316?logo=rust&logoColor=white)](https://www.rust-lang.org)
[![License: MPL-2.0](https://img.shields.io/badge/license-MPL--2.0-22c55e)](LICENSE)

**[⬇ Download](https://github.com/nirrar/ArtVitals/releases/latest)** ·
[Quick start](#quick-start) ·
[Supported hardware](#supported-hardware) ·
[FAQ](#faq)

<img src="docs/cards.png" alt="ArtVitals cards: CPU, GPU and FPS graphs, GPU temperature gauge, GPU clock, fans, and three compact strips" width="780">

</div>

## Why ArtVitals

- 🎮 **Knows your game.** Ready layouts for 32 esports titles switch on when the game starts.
- ✅ **One card, one answer.** *Status* says "All good" or names the problem: heat, stutter, full VRAM, hardware errors.
- 🖥️ **Drag, drop, done.** Place cards on a preview of your own screen. They line up by themselves, and `Ctrl+Z` undoes any change.
- 🔧 **Made for tuning.** Setups for GPU / CPU overclocking and undervolting and for RAM testing, with tips on what to watch.
- 📊 **Session reports.** Record a match and get an interactive HTML report with every frame.
- ⚖️ **Before and after.** Compare two recordings to see what your overclock or undervolt really gave you.
- 🚦 **What holds the GPU back.** Power, temperature or voltage - shown live (NVIDIA and Intel).
- 🪶 **Stays out of the way.** Clicks go straight through to the game, and nothing is injected into it.

## See it

| A layout for your game | A setup for the job |
|---|---|
| ![Counter-Strike 2 layout](docs/game-layout.png) | ![GPU overclocking setup](docs/setup.png) |
| CS2, VALORANT, LoL, Dota 2, Fortnite, Apex Legends and more. Missing yours? Start it and add a layout. | Pick a setup from the list and edit it freely. Your own layout stays untouched. |

**Record a session** with `Ctrl+Shift+F9`. The report is a single offline HTML file: average FPS, 1% / 0.1% lows, stutters,
temperatures, power and clocks. Drag across a chart to zoom in and every number is recalculated. CSV files are saved too.

![Session report](docs/report.png)

<sub>Screenshots show simulated data. Card placement follows each game's default interface and has not been checked in every
game - if a card covers something, just move it.</sub>

## Quick start

1. Download the ZIP from [Releases](https://github.com/nirrar/ArtVitals/releases/latest) and extract it anywhere.
2. Install [PawnIO](https://pawnio.eu) - the driver behind CPU temperature, CPU power and motherboard fans.
3. Run `art_vitals.exe` **as administrator** - Windows requires it for FPS and CPU sensors. A short guide shows you around.
4. Set your game to **borderless window**. Exclusive fullscreen hides every overlay window.

| Hotkey | Action |
|---|---|
| `Ctrl+Shift+H` | show / hide the overlay |
| `Ctrl+Shift+O` | open the settings window |
| `Ctrl+Shift+F9` | start / stop recording |
| *not set* | switch card layouts in game - pick your own in **General** |

All hotkeys can be changed. **General → Startup** starts ArtVitals with Windows, without a UAC prompt each time.
Interface in English and Polish.

ArtVitals works offline. The only network request is an optional daily check for a new version (off by default).

## Supported hardware

**NVIDIA, AMD and Intel** graphics · **Intel and AMD** processors · motherboard fans · NZXT and Corsair AIO coolers · disks · network

<details>
<summary><b>Full list of readings and sources</b></summary>

| Component | What is read | Source |
|---|---|---|
| **NVIDIA GPU** (GTX 10, RTX 20/30/40/50) | load, temperature, hotspot, memory temp (GDDR6X/GDDR7), clocks, power, voltage, fan % and RPM, VRAM | NVML + NVAPI from the driver |
| **AMD Radeon GPU** | load, temperature, hotspot, memory temp, clocks, power, voltage, fan % and RPM, VRAM | ADL from the driver |
| **Intel GPU** (Arc, integrated) | load, temperature, clocks, power, voltage, fan, VRAM (Arc) | IGCL from the driver |
| **Intel CPU** | load, clock, package temperature, package power, requested core voltage (VID) | PDH + PawnIO |
| **AMD CPU** (Ryzen, Threadripper; older FX/Phenom/APU - temperature only) | load, clock, Tctl/Tdie temperature, package power | PDH + PawnIO |
| **Motherboard fans** (Nuvoton NCT67xx/NCT668x, ITE IT86xx/IT87xx) | speed of every header, including an AIO pump plugged into the board | Super I/O via PawnIO |
| **USB AIO coolers** (NZXT Kraken X/Z/2023/Elite, Corsair Commander Core/ST) | pump, fans, liquid temperature | USB HID |
| **Game** | FPS, average FPS, 1% / 0.1% lows, frame time | ETW (like PresentMon) |
| **Hardware errors** | WHEA errors since ArtVitals started (CPU, RAM, PCIe) | Windows event log (no admin needed) |
| **Disks** | read / write MB/s, activity % - all disks or one selected | PDH (no admin needed) |
| **Network** | download / upload Mb/s - physical adapters only, all or one selected | IP Helper (no admin needed) |

</details>

> [!NOTE]
> Tested mainly on an Intel CPU with an RTX 40 card. Support for AMD, Intel Arc, RTX 20/30 and AIO coolers is ported from
> mature open-source projects. Something reads wrong? [Open an issue](https://github.com/nirrar/ArtVitals/issues) with your
> `overlay.log` and hardware model.

## FAQ

<details>
<summary><b>Is it safe with anti-cheat?</b></summary>

ArtVitals doesn't inject code, hook DirectX or read game memory. FPS comes from Windows system events (ETW, the same way
as Intel's PresentMon), and the overlay is an ordinary always-on-top window. CPU and motherboard readings use the signed
PawnIO driver. No anti-cheat vendor has reviewed or approved it, though.
</details>

<details>
<summary><b>I can't see the overlay in game.</b></summary>

Switch the game to **borderless window** mode.
</details>

<details>
<summary><b>FPS shows "—".</b></summary>

Run ArtVitals as administrator. FPS is measured only in games - programs that fill the whole monitor. If the game was in
the background, click into it.
</details>

<details>
<summary><b>CPU temperature or motherboard fans are missing.</b></summary>

Install [PawnIO](https://pawnio.eu) and run ArtVitals as administrator. The **Sensors** window shows what is missing and why.
</details>

<details>
<summary><b>The lows look wrong with DLSS / FSR Frame Generation.</b></summary>

Turn on **General → Frame generation**. Generated frames arrive in long/short pairs, and this evens them out.
</details>

<details>
<summary><b>Where are my settings and reports?</b></summary>

Next to `art_vitals.exe`: `config.toml`, `overlay.log` and the `recordings` folder. If that folder isn't writable, they are in
`%APPDATA%\ArtVitals`. To upgrade, replace `art_vitals.exe` and keep `config.toml`.
</details>

## Building from source

You need [Rust](https://rustup.rs) (stable) and Visual Studio Build Tools (MSVC).

```powershell
git clone https://github.com/nirrar/ArtVitals.git
cd ArtVitals
cargo build --release    # target\release\art_vitals.exe
cargo test
```

<details>
<summary><b>Architecture</b></summary>

| Module | Role |
|---|---|
| `src/main.rs` | startup: single instance lock, logger, overlay window (eframe, glow renderer) |
| `src/autostart.rs` | start with Windows as administrator (Task Scheduler task, UAC helper process) |
| `src/config.rs` | `config.toml` model, validation, migrations, portable config folder |
| `src/games.rs` | game layout templates (exe names, placement, cards) |
| `src/health.rs` | "is everything fine" rules for the Status card |
| `src/i18n.rs` | Polish/English strings (`tr`), Windows language detection |
| `src/metrics.rs` | metric catalog (names, units, ranges, thresholds, component) |
| `src/recording/` | session recording, CSV files, HTML report (`report.html` is the template) |
| `src/widgets.rs` | card rendering on the egui painter |
| `src/icons.rs` | Phosphor icons (font) |
| `src/sensors/` | sensor thread: PDH, PawnIO (Intel/AMD CPU), NVML + NVAPI / ADL / IGCL (GPU), ETW (FPS), RAM, disks (PDH), network (IP Helper) |
| `src/sensors/fans/` | motherboard fans (Super I/O) and AIO coolers (USB HID) |
| `src/overlay/app.rs` | app: overlay, saving, hotkeys, tray |
| `src/overlay/settings.rs` | settings window (card editor, sheets) |
| `src/overlay/canvas.rs` | screen preview: monitor, dragging, zoom |
| `src/overlay/panel.rs` | side panel: layouts, card list, group settings, setups |
| `src/overlay/groups.rs` | card groups at screen edges, compact preview mapping |
| `src/overlay/history.rs`, `guide.rs` | undo/redo, first-run guide |
| `src/overlay/screenshot.rs` | game screenshot as the preview background (file, clipboard) |
| `src/overlay/ui_kit.rs` | settings window controls |
| `src/overlay/win32.rs` | Windows window fixes (layered window, DWM frame, capture for blur) |

Developer notes (in Polish): [AI_CONTEXT.md](AI_CONTEXT.md).
</details>

What changed: [CHANGELOG.md](CHANGELOG.md) (in Polish) or [Releases](https://github.com/nirrar/ArtVitals/releases) (in English).

## License

[Mozilla Public License 2.0](LICENSE). Part of the **ArtCraft** family of projects, built with the help of AI.

<details>
<summary><b>Third-party assets and code</b></summary>

- [Phosphor](https://phosphoricons.com) icons (Bold) - MIT, `assets/Phosphor.LICENSE.txt`
- `IntelMSR.bin`, `AMDFamily17.bin`, `AMDFamily10.bin`, `AMDFamily0F.bin`, `LpcIO.bin` modules from
  [PawnIO.Modules](https://github.com/namazso/PawnIO.Modules) (release 0.2.12) - LGPL-2.1,
  `assets/<module>.LICENSE.txt`
- AMD CPU, NVAPI, AMD GPU (ADL), Intel GPU (IGCL), Super I/O fan (Nuvoton, ITE) and NZXT Kraken
  readings based on [LibreHardwareMonitor](https://github.com/LibreHardwareMonitor/LibreHardwareMonitor)
  (MPL-2.0); older AMD temperatures also follow the Linux `k10temp` driver
- Struct layouts from the [AMD Display Library SDK](https://github.com/GPUOpen-LibrariesAndSDKs/display-library) (MIT)
- Struct layouts and constants from the [Intel Graphics Control Library](https://github.com/intel/drivers.gpu.control-library)
  header `igcl_api.h` - Copyright (C) Intel Corporation, Intel Software License Agreement (use on Intel
  platforms only; the Intel GPU backend talks to `ControlLib.dll` on Intel GPUs only), `assets/IGCL.LICENSE.txt`
- ETW event identifiers based on [PresentMon](https://github.com/GameTechDev/PresentMon) (MIT)
- Corsair Commander Core protocol as described in the [liquidctl](https://github.com/liquidctl/liquidctl) documentation
- [hidapi](https://github.com/ruabmbua/hidapi-rs) crate (MIT, with the C hidapi library under the BSD/HIDAPI license)

</details>
