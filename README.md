# Mac Widget

A macOS-style bento desktop widget for Windows, written in Rust (egui/eframe + sysinfo).
Every component is its own tile: move it, resize it, hide it, or add more.

<p align="center">
  <img src="docs/screenshots/widget.png" alt="Mac Widget tiles on the desktop: clock, calendar, CPU, memory and disk rings, telemetry, thermal strip and pixel art" width="360">
  &nbsp;&nbsp;
  <img src="docs/screenshots/pixel-art.gif" alt="Pixel art tile cycling through art with dust, rain, shrink and spiral animations" width="400">
</p>

## Install

1. Download **`MacWidget-vX.Y.Z.exe`** from the [latest release](https://github.com/Tharun007-TK/custom-windows-widget/releases/latest).
2. Run it and click **Install & start**. It installs for your account only (no admin) to
   `%LOCALAPPDATA%\Programs\MacWidget`, adds a Start Menu entry and starts at sign-in.

Windows SmartScreen may warn that the app is unrecognised because the exe isn't code-signed:
click **More info → Run anyway**. To update, run a newer release exe the same way. Your layout and
pixel art are kept. **Run without installing** in the setup window starts the widget straight
from the download.

Silent install: `MacWidget-vX.Y.Z.exe --install`

## Components

| Tile | Shows |
|---|---|
| Clock | Time with a 60-tick edge dial; the current second is lit orange. 12- or 24-hour, light or dark face |
| Calendar | Weekday, month and a mini month grid with today circled |
| CPU · Memory · Disk | One tile with three ring gauges: CPU % and clock speed, RAM used/total, system drive used/total. A ring turns red above 90% |
| Telemetry | Download/upload rate, uptime, process count, and a 60-second CPU (green) and RAM (blue) history |
| Thermal strip | Real CPU package temperature (°C or °F), one heat cell per logical core, and a 60-second heat timeline |
| Pixel art | One pixel art at a time in random order, each with a random entrance and exit animation |

### Library

More components to add from Customize → **Library** (each with a live preview) or right-click →
**Add component**:

| Tile | Shows |
|---|---|
| Analog clock | Round face with hour, minute and an orange second hand |
| Flip clock | Big flip-card hours and minutes that flip over each minute |
| Calendar (day) | Tear-off page: month, today's date, weekday, day and week of the year |
| Calendar (week) | Monday–Sunday strip with today circled and the ISO week number |
| Coin & dice | Click to flip a coin or roll a die (switch with the chips); keeps a tally. Right-click → *Reset the tally* |
| Photo frame | A picture of your choice filling the tile. Click the empty frame, or right-click → *Change photo…* |
| To-do list | Click *Add a task*, type, press Enter. Click a task to tick it, × to delete, scroll for more. Right-click → *Clear completed* |
| Notes | A sticky note: click and type. Esc or click elsewhere when done |
| GPU monitor | GPU load (busiest engine, as in Task Manager), video or shared memory, and the GPU temperature when LibreHardwareMonitor has one, else a 60-second load graph. Only offered when a GPU is found |

To-dos and notes are saved a second after you stop typing.

<p align="center">
  <img src="docs/screenshots/library.png" alt="Library tiles: analog clock, flip clock, day page, week strip, coin toss, photo frame, to-do list, notes and GPU monitor" width="720">
</p>

When it opens, the tiles slide in one by one and then each tile's pixel icon builds itself pixel by
pixel. Right-click → **Replay animation** to see it again.

![Startup animation: cards fade and slide in, then each card's pixel icon builds](docs/screenshots/intro.png)

## Arrange and resize

- **Move a tile:** drag it from anywhere inside the card. Drop it near another tile and it snaps flush beside, above or below it,
  or lines up with its edges. Positions are remembered.
- **Resize a tile:** drag any of its four corners (the cursor turns into a resize arrow there); the
  opposite corner stays put. 50%–200%. Or right-click → **Size**, or use the sliders in Customize.
- **Add tiles:** right-click → **Add component**. You can add the same component more than once,
  e.g. a second pixel-art tile or a big clock somewhere else.
- **Hide a tile:** right-click → **Hide …** (bring it back in Customize).
- **Arrange as bento grid:** right-click, or the button in Customize, lays the shown tiles out again
  in the top-right corner, in the order of the Customize list.
- **Lock positions & sizes** stops accidental drags.

Tiles sit below normal windows, have no taskbar button, and stay visible during **Win+D / Show desktop**
and **Aero Peek**.

## Customize

Right-click any tile → **Customize…**, or start **Mac Widget** from the Start Menu while it's running.

![Customize window: component list with visibility, size, order and remove controls](docs/screenshots/customize.png)

- **Library:** pre-made components with live previews and **Add to desktop**.
- **Components:** show/hide, size, drag ☰ (or the arrows) to reorder, remove, add, *Arrange as bento grid*, *Set all sizes*.
- **Appearance:** card opacity (glass look), light/dark clock face, 12/24-hour, °C/°F, opening animation,
  snapping, lock.
- **Pixel art:** how long each art shows, whether to include the built-in art, and **Upload images…**
  to turn any picture into pixel art (below).
- **General:** start at sign-in, CPU temperature setup, version, uninstall.

Changes apply to the tiles within a second.

## Pixel art

- **Upload images…** in Customize → Pixel art: pick PNG, JPG, GIF, BMP or WebP files. Each gets a live
  preview as pixel art. Set its name and **Detail** (8–48 pixels on the long side), choose whether to
  remove a plain background, then **Add to gallery**. Hover a thumbnail and click × to delete it.
- **Shape:** **Fill the board** (the default) cuts the picture to the pixel-art tile's wide board so it
  uses all of it. Or keep the picture's own shape, or make it **Landscape**, **Portrait** or **Square**,
  either by turning the picture or by cropping the middle.
- Pictures always cover the whole board; sprites with a transparent background sit in the middle. Phone photos keep the orientation they were taken in.
- **Draw your own:** a pixel editor with pen, eraser, fill and colour picker, mirror drawing, undo,
  an 18-colour palette plus any colour, and a grid from 4×4 to 48×48. Right-click erases. Click one of
  your arts in the gallery to edit it again.
- Or drop image files into the pixel art folder (*Open folder* in the same page). They appear within
  about 10 seconds. Upscaled pixel art is reduced back to its real pixel grid.
- Every art shows once before any repeats, never the same one twice in a row.
- Entrances (random, never the same twice in a row): rain, spiral, scanline, dissolve, assemble,
  ripple, zip, glitch. Exits: explode, fall, shrink, dust.
- **Hover:** pixels near the cursor scatter away and glow. **Click:** the art bursts outward from
  the click point and the next one comes in.
- To save CPU, the animation pauses while another window fully covers the tile.

## CPU temperature

Windows has no normal way for apps to read real CPU temperature; many laptops' ACPI sensor reports a
fixed value. The widget gets the real value from **LibreHardwareMonitor** (LHM):

1. Install [LibreHardwareMonitor](https://github.com/LibreHardwareMonitor/LibreHardwareMonitor/releases)
   (or `winget install LibreHardwareMonitor.LibreHardwareMonitor`).
2. Customize → General → **Set up LibreHardwareMonitor autostart** (one admin prompt). LHM then
   starts hidden in the tray at sign-in through the scheduled task *MacWidget LibreHardwareMonitor*,
   with its web server on `127.0.0.1:8085`.

The widget reads `http://127.0.0.1:8085/data.json` every 2 seconds. Without LHM the thermal tile
says **start LibreHardwareMonitor** and colours the strip by CPU load instead.

## Uninstall

Customize → General → **Uninstall Mac Widget…** removes the app, its Start Menu entry and its
sign-in entry. Your layout (`%APPDATA%\MacWidget`) and pixel art are kept. The LHM logon task, if
you set it up, is removed by `uninstall.ps1` (admin). LibreHardwareMonitor itself stays installed.

## Build from source

```powershell
.\build.ps1      # release build -> target\release\mac-widget.exe
.\install.ps1    # install that build (same as the setup window) + LHM autostart
cargo test       # snapping and image-import tests
```

Set `$env:MACWIDGET_SKIP_LHM = "1"` before `install.ps1` to skip the admin LHM step on reinstalls.
Toolchain: Rust `stable-x86_64-pc-windows-gnu` and WinLibs MinGW-w64, which `build.ps1` puts on PATH.

Command line: `--widget` (run the tiles), `--settings [components|appearance|pixels|general]`,
`--setup`, `--install`.

Developer switches:

- `MACWIDGET_PORTABLE=1`: run the tiles from any copy of the exe instead of showing setup
- `MACWIDGET_NO_PIN=1`: turn off desktop pinning if it ever misbehaves
- `MACWIDGET_ALWAYS_ANIMATE=1`: keep the pixel art animating while covered (used to record the screenshots)

Where things are: card drawing in `src/ui.rs` (design sizes in `card_size`), tiles, dragging,
snapping and resizing in `src/widget.rs`, the Customize window in `src/settings.rs`, the layout file
in `src/config.rs`, pixel icons in `src/icons.rs`, built-in art in `src/pixelart.rs`, and art
animation timings in `src/gallery.rs`.
