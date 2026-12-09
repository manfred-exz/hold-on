# HoldOn

**Take back control of your hardware `Play/Pause` key on Windows.**

When you have Spotify, YouTube, and a video player open at the same time, Windows' `Play/Pause` key is a gamble—it pauses the wrong tab, wakes up a background video, or gets hijacked by another app.

**HoldOn** is a lightweight Windows system tray utility that turns `Play/Pause` into a predictable, focus-free controller for all your media sessions.

<p align="center">
  <img src="docs/images/hero-midnight-vinyl.png" alt="HoldOn Media Picker (Midnight Vinyl theme)" width="620" />
</p>

## How You Control & Switch Media

| Action | What it does |
| :--- | :--- |
| **Short tap `Play/Pause`** | Toggle your pinned session (or pause the active stream / resume the last one). |
| **Tap again within 2 s** | **Continuous-Tap**: jump straight to the next playable media source and pin it—no popup needed. |
| **Hold `Play/Pause` (~500 ms)** | Open the floating **Media Picker** without stealing focus from your foreground app. Navigate with `↑` `↓` `←` `→`, mouse, or scroll wheel; press `Enter` or click to toggle & pin; `Esc` or click outside to dismiss. |
| **Click the tray icon** | Inspect or clear the pinned target, open the picker, switch themes/language, or toggle behavior. |

## Everyday Media Annoyances, Solved

- **Single Active Playback** *(on by default)* — Playing a browser video while music is on? HoldOn automatically pauses other playing sessions so only one audio source plays at a time. Short-pressing `Play/Pause` then deterministically pauses the active stream or resumes the most recent one.
- **Continuous-Tap for Next Media Source** *(on by default)* — Don't want to open a picker just to switch between Spotify and YouTube? The first short tap acts immediately; each follow-up tap within 2 seconds plays and pins the next available media session.
- **Prioritize Play/Pause Key** *(on by default)* — Automatically reclaims the media key on wake and every 2 seconds so greedy players or browsers can't hijack it.
- **Strict Session Pinning** — Pinning locks `Play/Pause` to that exact session without jumping to other tabs from the same app. Once the pinned session closes, short taps fall back to default Windows behavior.

## Tray Menu & Settings

Click (left or right) the adaptive vinyl tray icon—whose center turns warm gold when a session is pinned—to toggle any behavior on the fly. HoldOn also supports **English / 简体中文** (follows Windows language by default) and **Start with Windows**.

<p align="center">
  <img src="docs/images/tray-menu.png" alt="HoldOn Tray Menu" width="360" />
</p>

## 5 Switchable HUD Themes

Click **Theme** inside the picker (or **Tray → Theme**) to switch styles live: **Midnight Vinyl** *(default)*, **Swiss Mono**, **Cover Flow**, **Hi-Fi VFD**, and **Split Stage**.

<p align="center">
  <img src="docs/images/themes-showcase.png" alt="HoldOn HUD Themes: Swiss Mono, Cover Flow, Hi-Fi VFD, Split Stage" width="760" />
</p>

## Build & Run

Requires Windows 10/11 and the [.NET 9 SDK](https://dotnet.microsoft.com/download/dotnet/9.0):

```powershell
# Run directly
dotnet run

# Build Release
dotnet build -c Release

# Publish standalone executable (x64, framework-dependent)
dotnet publish -c Release -r win-x64 --self-contained false
```

Outputs are placed under `bin\Debug\net9.0-windows10.0.19041.0\HoldOn.exe` (or `bin\Release\...`).

## Notes

- Lists any media session exposing play/pause controls via Windows SMTC (browsers, Spotify, VLC, Apple Music, etc.).
- Long-press detection requires a keyboard that sends both key-down and key-up events for `Play/Pause`.
