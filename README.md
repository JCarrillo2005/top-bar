# TopBar

A Linux-style status bar (think polybar or waybar) for Windows 11. It sits at the top of
the screen as a real app bar, so maximized windows stop below it instead of covering it,
and full-screen apps still get the whole screen. It shows the clock, what is playing, and
CPU, RAM and GPU usage with temperatures. It idles at about 0.1% of one CPU core and ~30 MB of RAM.

```
 ●                         21:58  ⏸  One Beer · MF DOOM                CPU ▂ 4% 57°  RAM ▅ 47%  GPU ▁ 17% 50°
```

## Quick path

1. Build the installer: `.\installer\build.ps1` (writes `dist\TopBar-<version>-x64-setup.exe`).
2. Run it. It installs for your user only, with no admin prompt, and can start TopBar when you sign in.
3. The bar appears at the top. Right-click it for the menu, which has **Close TopBar**.

The installer is not signed, so SmartScreen warns on first run: **More info → Run anyway**.

## What it does

| Area | Behavior |
|------|----------|
| Screen space | Registers as a Win32 app bar: maximized windows stop below it. Immovable, hidden from Alt+Tab and the taskbar, never steals focus. Steps aside for full-screen apps. |
| Clock | `HH:MM` in the center. Hover shows the date. |
| Media | Title and artist of whatever Windows reports as playing (Spotify, browsers, players). Long titles scroll inside a fixed-width box. Hover shows previous/next, and ⏯ plays or pauses. **Double-click** brings the playing app to the front. With nothing playing, the box folds away and only the clock stays. |
| CPU / RAM / GPU | Usage with a small gauge, in yellow from 70% and red from 90%. Hover shows RAM and video memory in GB. GPU load is read like Task Manager does, so NVIDIA, AMD and Intel all work. Integrated GPUs show shared memory. **Double-click** opens Task Manager, on the start page chosen in its settings. |
| Temperatures | Next to the CPU and GPU usage, in yellow from 80° and red from 90°. No admin rights needed. They replace the gauge on narrow screens: under 1376 logical pixels with both temperatures, 1312 with only one. Without a sensor they are not shown. |
| Menu | Right-click anywhere: **Close TopBar**. |

Nothing in the bar moves when values change: every widget has a fixed width.

## Build from source

**Prerequisites**

- Rust (stable, MSVC toolchain): `winget install Rustlang.Rustup`
- Visual Studio 2022 (or Build Tools) with *MSVC x64/x86 build tools* and a *Windows 11 SDK*
- Inno Setup 6, only for the installer: `winget install JRSoftware.InnoSetup`

**Commands**

```powershell
cargo run -p topbar            # debug build, keeps a console for logs
cargo test --workspace         # unit tests (pure Rust, no window needed)
cargo clippy --workspace --all-targets
.\installer\build.ps1          # release build + installer in dist\
```

If the checkout path is very long, MSVC's linker can fail with `LNK1104`. Point
`CARGO_TARGET_DIR` at a short folder, for example `$env:CARGO_TARGET_DIR = "C:\tb-target"`.

## Architecture

Hexagonal: a pure core defines the ports, Windows adapters implement them, and the app wires
them to a [Slint](https://slint.dev) UI rendered on the CPU. The CPU renderer is lighter than
an OpenGL context for a bar this small.

| Path | Role |
|------|------|
| `crates/core` | Domain and ports: bar geometry and `ScreenReserver`, metrics and `MetricsProvider`, media and `MediaSource`. No platform code, fully unit tested. |
| `crates/windows-adapters` | Win32 and WinRT: app bar (`SHAppBarMessage`), CPU/RAM (`GetSystemTimes`, `GlobalMemoryStatusEx`), GPU (PDH counters + DXGI), temperatures (ACPI thermal zones, WDDM), opening Task Manager, media (GSMTC), and focusing the playing app's window. |
| `crates/app` | Composition root (`main.rs`) and presenters that turn readings into view models. |
| `ui/` | Slint components: the bar layout, the theme, and the clock, metric, media and marquee widgets. |
| `installer/` | Inno Setup script and build script. |

Dev tools under `examples/`:

| Command | Purpose |
|---------|---------|
| `cargo run --release -p topbar-windows --example metrics_cost` | CPU cost of reading metrics, without UI |
| `cargo run -p topbar-windows --example media_focus` | Prints the current media session and focuses its app |
| `cargo run --release -p topbar --example marquee_bench` | Renders a scrolling title to measure the marquee |
| `cargo run --release -p topbar --example metrics_preview -- <dir>` | Snapshots the metrics with and without temperatures at common widths |
| `cargo run --release -p topbar --example fold_preview -- <dir>` | Snapshots the media box folding |

## Known limitations

- Primary monitor only.
- The CPU temperature comes from the firmware's thermal zones, so it is an area of the board and
  not the CPU die: expect it to differ from tools that install a driver. Many PCs do not expose
  one. A zone is only shown once its value changes, because some firmware reports a fixed one.
- GPU temperature depends on the driver. Only tested on NVIDIA so far.
- Full-screen detection and runtime DPI changes are implemented but not tested yet.
- No app icon yet.
- The installer is unsigned.
