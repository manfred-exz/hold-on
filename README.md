# HoldOn

**Take back control of your hardware `Play/Pause` key on Windows & Linux.**

When you have Spotify, YouTube, and a video player open at the same time, your `Play/Pause` key is a gamble—it pauses the wrong tab, wakes up a background video, or gets hijacked by another app.

**HoldOn** is a lightweight system tray utility that turns `Play/Pause` into a predictable controller for all your media sessions.

<p align="center">
  <img src="docs/images/hero-midnight-vinyl.png" alt="HoldOn Media Picker (Midnight Vinyl theme)" width="620" />
</p>

## Download & Install

Choose [Linux v1.2.1](https://github.com/manfred-exz/hold-on/releases/tag/v1.2.1) or [Windows v1.0.0](https://github.com/manfred-exz/hold-on/releases/tag/v1.0.0).

### Windows (10 / 11, x64)
- Download `HoldOn-Setup-*-win-x64.exe` (installer) or `HoldOn-*-win-x64-portable.zip` (portable).
- Requires [.NET 9 Desktop Runtime](https://dotnet.microsoft.com/download/dotnet/9.0).

### Linux (Wayland & X11, x86_64)

Pick the format that fits your distribution (see [`linux/README.md`](linux/README.md) for the full Linux guide):

- **Standalone installer for glibc-based distributions**:
  ```bash
  chmod +x holdon-1.2.1-linux-x86_64.run
  ./holdon-1.2.1-linux-x86_64.run --with-evdev --autostart
  ```
- **Fedora / RHEL (`.rpm`)**:
  ```bash
  sudo dnf install ./holdon-1.2.1-1.x86_64.rpm
  ```
- **Ubuntu / Debian / Linux Mint / Pop!_OS (`.deb`)**:
  ```bash
  sudo apt install ./holdon_1.2.1_amd64.deb
  ```
- **Arch Linux (`PKGBUILD`)**:
  ```bash
  cd linux/packaging && makepkg -si
  ```

> **Note:** Native `.rpm` and `.deb` packages automatically install and activate the `uaccess` udev rule (`72-holdon-input.rules`), so hardware `Play/Pause` 500 ms long-press works immediately with **no logout or reboot required**. On GNOME, HoldOn also manages the conflicting system `Play/Pause` binding automatically and restores it on exit.

## How You Control & Switch Media

| Action | What it does |
| :--- | :--- |
| **Short tap `Play/Pause`** *(or `holdon tap` on Linux)* | Toggle your pinned session (or pause the active stream / resume the last one). |
| **Tap again within 2 s** | **Continuous-Tap**: jump straight to the next playable media source and pin it—no popup needed. |
| **Hold `Play/Pause` (~500 ms)** *(or `holdon picker` / middle-click tray on Linux)* | Open the floating **Media Picker**. Navigate with `↑` `↓` `←` `→` (`h`/`j`/`k`/`l`), mouse, or scroll wheel; press `Enter` or click to toggle & pin; `Esc` or click outside to dismiss. |
| **Click the tray icon** | Play/Pause, switch source, open the picker, inspect/clear the pinned target, or open **Settings** on Linux. |

## Everyday Media Annoyances, Solved

- **Single Active Playback** *(on by default)* — Playing a browser video while music is on? HoldOn automatically pauses other playing sessions so only one audio source plays at a time. Short-pressing `Play/Pause` then deterministically pauses the active stream or resumes the most recent one.
- **Continuous-Tap for Next Media Source** *(on by default)* — Don't want to open a picker just to switch between Spotify and YouTube? The first short tap acts immediately; each follow-up tap within 2 seconds plays and pins the next available media session.
- **Strict Session Pinning** — Pinning locks `Play/Pause` to that exact session instance. Once the pinned session closes, short taps fall back cleanly.
- **Prioritize Play/Pause Key** *(Windows)* — Automatically reclaims the media key hook on wake and every 2 seconds so greedy players or browsers can't hijack it.

## Tray Menu & Settings

On Linux v1.2.1, open **Tray → Settings → Ignored players** to exclude a player from all HoldOn controls. NectarLink phone media is ignored by default so phone and desktop playback stay independent.

Open **Settings → General** to change the picker theme, language, startup and media key behavior. Changes take effect immediately. See the [Linux guide](linux/README.md#settings-and-ignored-players) for keyboard navigation and source matching.

<p align="center">
  <img src="docs/images/linux-general.png" alt="Linux General settings" width="400" />
  <img src="docs/images/linux-ignored.png" alt="Ignored players with NectarLink phone media excluded" width="400" />
</p>

On Windows, use the tray menu below to change preferences.

<p align="center">
  <img src="docs/images/tray-menu.png" alt="HoldOn Windows tray menu" width="360" />
</p>

## 5 Switchable HUD Themes

Click **Theme** inside the picker (or **Tray → Theme** on Windows, or **Settings → General** / `Tab` on Linux) to switch styles live: **Midnight Vinyl** *(default)*, **Swiss Mono**, **Cover Flow**, **Hi-Fi VFD**, and **Split Stage**.

<p align="center">
  <img src="docs/images/themes-showcase.png" alt="HoldOn HUD Themes: Swiss Mono, Cover Flow, Hi-Fi VFD, Split Stage" width="760" />
</p>

## Repository Layout

| Directory | Platform | Stack |
| :--- | :--- | :--- |
| [`windows/`](windows/) | Windows 10 / 11 | .NET 9 · WinForms · SMTC · Win32 Hook |
| [`linux/`](linux/) | Linux (Wayland & X11) | Rust · MPRIS2 (D-Bus) · `winit`/`tiny-skia` · `ksni` · `evdev` |
| [`docs/`](docs/) | Shared | Screenshots & documentation assets |

## Build from Source

### Windows (`windows/`)

Requires Windows 10/11 and the [.NET 9 SDK](https://dotnet.microsoft.com/download/dotnet/9.0):

```powershell
cd windows
dotnet run                                           # Run directly
dotnet build -c Release                              # Build Release
dotnet publish -c Release -r win-x64 --self-contained false
```

### Linux (`linux/`)

Requires Rust (`cargo`, edition 2024). No GTK/Qt C development headers are needed:

```bash
cd linux
cargo build --release                                # Build standalone binary
./packaging/build-packages.sh                        # Build .run, .tar.gz, .deb, .rpm into dist/
```

## Platform Notes

- **Windows**: Lists any media session exposing play/pause controls via Windows SMTC (browsers, Spotify, VLC, Apple Music, etc.). Long-press detection requires a keyboard that sends both key-down and key-up events for `Play/Pause`.
- **Linux**: Controls any MPRIS2-compatible player (Spotify, Firefox, Chrome/Chromium, VLC, `mpv-mpris`, Gapless, Amberol, Rhythmbox, etc.). Stock GNOME Shell requires the *AppIndicator and KStatusNotifierItem Support* extension to show system tray icons. See [`linux/README.md`](linux/README.md) for troubleshooting and configuration details.
