# HoldOn

HoldOn is a lightweight Windows system tray utility that lets you pin the hardware `Play/Pause` media key to a specific media session.

## Requirements & Build

Install the [.NET 9 SDK](https://dotnet.microsoft.com/download/dotnet/9.0) on Windows, then run or build from the project directory:

```powershell
# Run directly
dotnet run

# Build (Debug)
dotnet build

# Build (Release)
dotnet build -c Release

# Publish a standalone Release build (x64)
dotnet publish -c Release -r win-x64 --self-contained false
```

Build outputs are placed under `bin\Debug\net9.0-windows10.0.19041.0\HoldOn.exe` (or `bin\Release\...` for Release builds).

## Usage

1. Hold the `Play/Pause` key for ~500 ms (or click the tray icon → **Open Media Picker**) to open the media picker at the center of the active screen without stealing focus from your foreground app.
2. Navigate with `↑` / `↓`, `←` / `→`, mouse hover, or scroll wheel.
3. Click the **Theme** button in the bottom action bar of the popup to cycle between all 5 themes live.
4. Press `Enter` (or click the selected item) to toggle playback immediately and pin that session as the target for future short taps of `Play/Pause`.
5. Press `Esc`, click anywhere outside the popup, or switch to another window to dismiss it.

When no target is pinned—or after the pinned session closes—short-pressing `Play/Pause` falls back to default Windows behavior. HoldOn tracks only the specific session you pinned and does not automatically jump to another media tab or window from the same app.

**Prioritize Play/Pause Key** is on by default. HoldOn reclaims the key on wake and every two seconds. If a player takes the key first, wait two seconds and try again. Turn this option off in the tray menu to stop reclaiming the key; HoldOn still handles presses that reach it.

**Continuous-Tap for Next Media Source** is on by default. The first short press takes effect immediately. Each subsequent short press within two seconds of the previous one plays and pins the next playable Windows media session. If there is no alternative, the key still toggles playback. Turn the option off for ordinary taps only. Long presses still open the picker.

## Features

- **5 Switchable HUD Themes** (switch live via the popup **Theme** button or tray menu → **Theme**):
  - **Midnight Vinyl (C)** — Obsidian backdrop, dynamic ambient glow sampled from album art, peeking vinyl disc detail, champagne-gold badges, and animated equalizer bars (default).
  - **Swiss Mono (D)** — Ultra-clean high-contrast monochrome layout with crisp typographic hierarchy and breathing status indicator.
  - **Cover Flow (E)** — Horizontal album-art dock with spotlight detail bar and horizontal scrolling.
  - **Hi-Fi VFD (F)** — 1980s Japanese Hi-Fi vacuum fluorescent display with metallic bezel, scanlines, cyan/amber telemetry, and animated 6-segment LED VU meters.
  - **Split Stage (H)** — Two-column layout pairing a large album-art preview stage with a compact session rail.
- **Single Active Playback (enabled by default)**: Automatically pauses other playing media sessions whenever a new app starts playing, keeping only one active playback stream at a time. Short-pressing `Play/Pause` then deterministically pauses the currently playing session or resumes the most recently active one. Can be toggled in the tray menu (**Single Active Playback**).
- **Midnight Vinyl Tray Icon & Menu**: Automatically adapts to Windows dark/light taskbars and highlights the vinyl center in warm gold whenever a target session is pinned. Left-click or right-click the tray icon to inspect or clear the pinned target, open the picker, switch themes or language, or toggle **Single Active Playback**, **Playing Media First**, and **Start with Windows**.
- **Bilingual Support**: Automatically follows the Windows display language (`English` / `简体中文`) and can be switched manually anytime from the tray menu (**Language**).
- **SMTC Metadata & Thumbnails**: Loads album art thumbnails via Windows System Media Transport Controls (SMTC) and formats process/app IDs into readable app names.

## Notes

- The picker lists only media sessions that expose play or pause commands through Windows SMTC.
- Long-press detection requires the keyboard to report both key-down and key-up events for the `Play/Pause` media key.
