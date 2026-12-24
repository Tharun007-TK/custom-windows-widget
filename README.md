# Mac Widget

A macOS-style bento desktop widget for Windows, written in Rust (egui/eframe + sysinfo).

<p align="center">
  <img src="docs/screenshots/widget.png" alt="Mac Widget on the desktop: clock, calendar, CPU, memory and disk rings, telemetry, thermal strip and pixel art cards" width="360">
  &nbsp;&nbsp;
  <img src="docs/screenshots/pixel-art.gif" alt="Pixel art card cycling through art with dust, rain, shrink and spiral animations" width="400">
</p>

| Card | Shows |
|---|---|
| Clock | Time with a 60-tick edge dial; the current second is lit orange |
| Calendar | Weekday, month and a mini month grid with today circled |
| CPU / Memory / Disk | Ring gauges: CPU % and clock speed, RAM used/total, system drive used/total. A ring turns red above 90% |
| Telemetry | Download/upload rate, uptime, process count, and a 60-second CPU (green) and RAM (blue) history |
| Thermal strip | Real CPU package temperature, one heat cell per logical core, and a 60-second heat timeline |
| Pixel art | One pixel art at a time in random order, each with a random entrance and exit animation |

When it opens, the cards slide in one by one and then each card's pixel-art icon builds itself
pixel by pixel. Right-click → **Replay animation** to see it again.

![Startup animation: cards fade and slide in, then each card's pixel icon builds](docs/screenshots/intro.png)

## Run it

It's installed and starts automatically at login. To open it yourself:

- **Start menu:** search for **Mac Widget**
- or run `%LOCALAPPDATA%\Programs\MacWidget\MacWidget.exe`

Using it:

- **Move:** drag anywhere on the widget. The position is remembered.
- **Right-click:** *Next pixel art*, *Open pixel art folder*, *Replay animation*, *Size* (Compact 70% / Small 80% / Regular 100%), *Lock position*, *Quit widget*.
- **Size** scales every card together and keeps the widget's top-right corner in place. The choice and position are remembered.
- It sits below normal windows and has no taskbar button, and stays visible during **Win+D / Show desktop**
  and **Aero Peek**.

## Pixel art card

- Every art shows once before any repeats (shuffled), never the same one twice in a row.
- Entrances (random, never the same twice in a row): rain, spiral, scanline, dissolve, assemble,
  ripple, zip, glitch. Exits: explode, fall, shrink, dust.
- **Hover:** pixels near the cursor scatter away and glow. **Click:** the art bursts outward from
  the click point and the next one comes in.
- **Your own art:** drop PNG, GIF, JPG, BMP or WebP files into `C:\Projectx\Widget\pixels`. They
  appear within about 10 seconds, no restart needed. Upscaled pixel art is reduced back to its
  real pixel grid; larger images are reduced to 32 cells on the long side. A solid background
  colour (all four corners the same) is treated as transparent.
- To save CPU, the animation pauses while another window fully covers the widget.

## CPU temperature

Windows has no normal way for apps to read real CPU temperature. On this laptop the built-in ACPI
sensor reports a fixed 25 °C. The widget gets the real value from **LibreHardwareMonitor** (LHM),
which reads the CPU's own sensor through its driver:

- LHM starts hidden in the tray at login, through the scheduled task *MacWidget LibreHardwareMonitor*
  (runs with admin rights, so there's no UAC prompt at each login).
- The widget reads `http://127.0.0.1:8085/data.json` every 2 seconds. Windows Firewall blocks that
  port from other machines.
- If LHM isn't running, the thermal card says **start LibreHardwareMonitor** and colours the strip
  by CPU load instead.

## Build / reinstall after changes

```powershell
.\build.ps1      # release build -> target\release\mac-widget.exe
.\install.ps1    # copy to %LOCALAPPDATA%\Programs\MacWidget, Start Menu, start at login, LHM setup
```

Set `$env:MACWIDGET_SKIP_LHM = "1"` before `install.ps1` to skip the admin LHM step on reinstalls.

Toolchain: Rust `stable-x86_64-pc-windows-gnu` and WinLibs MinGW-w64, which `build.ps1` puts on PATH.

## Uninstall

`.\uninstall.ps1` removes the widget, its Start Menu shortcut, its login entry and the LHM logon task.
LibreHardwareMonitor itself stays installed: `winget uninstall LibreHardwareMonitor.LibreHardwareMonitor`.

## Customise

- Layout sizes, colours and intro timing: constants at the top of `src/ui.rs`
- Pixel icons: the 9×9 grids in `src/icons.rs` (`#` main colour, `o` accent, `.` empty)
- Built-in pixel art: `builtin()` in `src/pixelart.rs`; timings at the top of `src/gallery.rs`
- Set the environment variable `MACWIDGET_NO_PIN=1` to turn off desktop pinning if it ever misbehaves
- Set `MACWIDGET_ALWAYS_ANIMATE=1` to keep the pixel art animating while the widget is covered (used to record the screenshots)
- Temperature colour range (30–95 °C): `COOL_C` / `HOT_C` in `src/metrics.rs`
- 24-hour clock: change `"%-I:%M"` to `"%H:%M"` in `clock_card`
