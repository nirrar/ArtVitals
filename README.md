<div align="center">

# ArtVitals

**A lightweight in-game hardware and frame-rate overlay for Windows.**
CPU · GPU · RAM · disk · network · FPS & 1% lows · fans & AIO

[![Release](https://img.shields.io/github/v/release/nirrar/ArtVitals?label=release&color=3b82f6)](https://github.com/nirrar/ArtVitals/releases/latest)
[![Windows 10/11](https://img.shields.io/badge/Windows-10%20%7C%2011-0ea5e9?logo=windows&logoColor=white)](#requirements)
[![Rust](https://img.shields.io/badge/Rust-2024-f97316?logo=rust&logoColor=white)](https://www.rust-lang.org)
[![License: MPL-2.0](https://img.shields.io/badge/license-MPL--2.0-22c55e)](LICENSE)

[Download](https://github.com/nirrar/ArtVitals/releases/latest) ·
[Features](#features) ·
[Supported hardware](#supported-hardware) ·
[FAQ](#faq) ·
[Building](#building-from-source)

<img src="docs/cards.png" alt="ArtVitals cards: CPU, GPU and FPS graphs, GPU temperature gauge, GPU clock, fans, and three compact strips" width="780">

</div>

---

ArtVitals draws translucent stat cards on top of your game. The overlay **never captures your
mouse or keyboard** and **never injects into the game process** - it is a plain transparent,
always-on-top window, so it stays out of your way and out of anti-cheat's way.
Everything is configured in a separate settings window, outside the game.

Sensors are built in - no need to keep MSI Afterburner, HWiNFO or LibreHardwareMonitor running.
The whole thing is **a single portable exe**, no installer.

## Features

| Feature | Details |
|---|---|
| **Cards** | line graph with history, gauge with rings, bar, big number, a fans card with spinning rotors, a compact one-line strip (any metrics mixed, own font size) and a **Status** card that says "All good" or names the problem |
| **Frame metrics** | FPS, average FPS, 1% low, 0.1% low and a frame-by-frame frame time graph - DirectX 9-12, Vulkan and OpenGL |
| **Game layouts** | ready layouts for 32 esports games (CS2, VALORANT, League of Legends, Dota 2, Fortnite, Apex Legends…) that switch on when the game starts; edit any of them or add your own game |
| **Ready setups** | game performance check, GPU / CPU overclocking and undervolting, RAM overclock testing - each with a tip on what to watch. Pick one from the **Layout** list and edit it freely; your own layout stays untouched |
| **Sensors** | load, temperatures (incl. GPU hotspot and memory junction), clocks, power draw, GPU and Intel CPU voltage, hardware errors (WHEA), VRAM, RAM, disk read/write and activity, network download/upload, fan speeds, AIO pump and liquid temperature |
| **Extra metrics** | add readings from the same component to any card: as a line on the graph, a separate mini graph or a plain value |
| **Look** | color thresholds (smooth fade to yellow and red), per-card accent and background color, opacity, text size boost up to +10 pt |
| **Settings window** | a preview of your monitor: drop a card at a corner or edge and it joins a self-arranging group; undo/redo, zoom, first-run guide; **use a game screenshot as the background** to place cards around your HUD |
| **Session recording** | record a gaming session and get an interactive HTML report (FPS, lows, every frame, stutters, temperatures, power) plus CSV files |
| **Global hotkeys** | show/hide the overlay and the settings window - record them or build them from modifiers |
| **Start with Windows** | as administrator via Task Scheduler - one switch, no UAC prompt at every logon |
| **Language** | English and Polish, picked automatically from the Windows display language |
| **Portable** | config and log live next to the exe (when the folder is writable) - carry it on a USB stick |

<div align="center">
<img src="docs/settings.png" alt="Settings window with the screen preview" width="880">
<br><sub>Settings window: a preview of your screen (your wallpaper or a game screenshot can be the background), layouts, new cards and the card list on the right.</sub>
</div>

### Game layouts

When a supported game starts, ArtVitals switches to that game's layout and returns to the main one when it closes.
The layouts are small on purpose: a status card, FPS with 1% low and frame time, and GPU / CPU load with temperatures,
placed to keep the default minimap, kill feed and ammo visible.

- Pick a game under **Card layout** to edit its layout, turn it off or restore the original.
- Game not on the list? Start it, open the settings window and choose **Add a layout for…**.
- Placement follows each game's default interface and has not been checked in every game - move the cards if they
  cover something.

### Compact strips

Any card can become a one-line strip: the main value with optional min/max, extra metrics from any
component, separators and a mini graph at the end. Font size, accent, background color and opacity
are set per strip, and **Fit width** sizes it to the content.

<div align="center">
<img src="docs/strips.png" alt="Three compact strips with custom backgrounds: FPS, CPU temperature, GPU power" width="640">
<br><br>
<img src="docs/strip-settings.png" alt="Compact strip options in the card editor" width="660">
</div>

### Session recording

Press **Ctrl+Shift+F9** in game to start recording and again to stop (or use the tray menu / settings window).
A `REC` badge shows the elapsed time. ArtVitals then saves a report.
Every session gets its own folder, `recordings\<game>-<date>_<time>`:

![Session report](docs/report.png)

| Hardware charts | Light theme, zoomed to the worst 10 seconds |
|---|---|
| ![Hardware charts](docs/report-hardware.png) | ![Light theme](docs/report-light.png) |

*The screenshots show generated sample data.*

- One HTML file that works offline: average FPS, 1% / 0.1% lows, every frame, stutters, frame time histogram,
  load, temperatures, power, clocks, memory, disk and network.
- Drag across a chart to zoom in - all numbers and charts are recalculated for that part of the session.
- CSV files next to it: metrics, every frame, and a shared `recordings\summary.csv` with one row per session.
- **General → Recording length** stops the recording after a fixed time, handy for comparing settings.

Playing with DLSS or FSR Frame Generation? Turn on **General → Frame generation**: generated frames arrive in
long/short pairs, which skews the lows. ArtVitals then evens them out and the report also shows FPS without them.

FPS and frame data need administrator rights, like on the cards.

## Supported hardware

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

> [!NOTE]
> AMD, Intel Arc, RTX 20/30 and AIO support is ported from mature open-source projects, but not
> every configuration has been verified on real hardware yet. If something reads wrong,
> [open an issue](https://github.com/nirrar/ArtVitals/issues) with your `overlay.log` and hardware model.

## Requirements

- **Windows 10 or 11** (64-bit).
- Games in **borderless window** mode - exclusive fullscreen hides every other window, including the overlay.
- The [**PawnIO**](https://pawnio.eu) driver - for CPU temperature/power and motherboard fans.
- **Run as administrator** - needed for PawnIO and frame metrics.
  Everything else works without it, and missing readings are explained in the **Sensors** window.

## Installation

1. Download `ArtVitals-<version>-portable.zip` from [Releases](https://github.com/nirrar/ArtVitals/releases/latest).
2. Extract it to any folder (e.g. `D:\Tools\ArtVitals`).
3. Run `art_vitals.exe` - ideally with **right click → Run as administrator**.
4. Optional: in **General → Startup** turn on **Start with Windows as administrator** - ArtVitals then
   starts at logon with full readings and no UAC prompt (it creates an `ArtVitals` task in Task Scheduler).

The settings window opens on first launch. Later, open it with the hotkey (default **Ctrl+Shift+O**)
or a left click on the tray icon. **Ctrl+Shift+H** shows and hides the overlay.

> [!TIP]
> To line cards up with your game's HUD: take a screenshot in game (**PrintScreen** or **Win+Shift+S**),
> then in the settings window pick **Background → Screenshot from clipboard**.

### Where settings are stored

| File | Location |
|---|---|
| `config.toml` | next to `art_vitals.exe`; if that folder isn't writable (e.g. Program Files) - `%APPDATA%\ArtVitals` |
| `overlay.log` | same folder as `config.toml` |
| session reports and CSV | `recordings` folder next to `config.toml` |
| preview background | `preview-background.*` next to `config.toml` |

`config.toml` can be edited by hand - the app reloads it as soon as you save.

## FAQ

<details>
<summary><b>Is it safe with anti-cheat?</b></summary>

ArtVitals doesn't inject code into games, doesn't hook DirectX and doesn't read game memory.
Frame metrics come from system ETW events (the same way Intel's PresentMon works), and the overlay
is an ordinary topmost window. CPU and motherboard readings go through the signed PawnIO driver
(also used by LibreHardwareMonitor and FanControl).
</details>

<details>
<summary><b>I can't see the overlay in game.</b></summary>

Switch the game to **borderless window** mode. In exclusive fullscreen Windows doesn't show any
window on top of the game.
</details>

<details>
<summary><b>FPS shows "—".</b></summary>

Frame metrics require running as administrator, and they are measured **in games only** - a program
whose window fills the whole monitor (fullscreen or borderless window). Browsers, chat apps and other
programs in regular windows are ignored. The game with the active window is measured - click into it
if it was in the background a moment ago.
</details>

<details>
<summary><b>CPU temperature or motherboard fans are missing.</b></summary>

Install [PawnIO](https://pawnio.eu) and run ArtVitals as administrator. The **Sensors** window
in the settings shows what is missing and why.
</details>

<details>
<summary><b>Which fan in the list is my pump?</b></summary>

Motherboards report headers as "Fan 1, 2, 3…". The fans card settings show the live speed of each
one (a pump usually spins at 2000-3000 RPM) - give it your own name, e.g. "AIO pump", and hide
unused headers.
</details>

## Building from source

You need [Rust](https://rustup.rs) (stable, 2024 edition) and Visual Studio Build Tools (MSVC).

```powershell
git clone https://github.com/nirrar/ArtVitals.git
cd ArtVitals
cargo build --release           # target\release\art_vitals.exe (no console window)
cargo build                     # debug build (with a console window)
cargo test                      # unit tests
cargo clippy --all-targets      # lint - must pass with no warnings
```

### Architecture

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

Developer notes (in Polish, also for AI assistants working on the code): [AI_CONTEXT.md](AI_CONTEXT.md).
Changelog: [CHANGELOG.md](CHANGELOG.md).

## Roadmap

- [x] Start with Windows (as administrator, via Task Scheduler)
- [x] More metrics: disks, network
- [x] Session recording with an HTML report and CSV files
- [x] Per-game card layouts
- [x] Version metadata in the exe

Part of the **ArtCraft** family of projects (alongside Artcord), built with the help of AI.

## License

ArtVitals is licensed under the [Mozilla Public License 2.0](LICENSE).

Third-party assets and code it builds on:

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
