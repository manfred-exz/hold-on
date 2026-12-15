# HoldOn for Linux

Native Rust port of **HoldOn** for Linux desktops (Wayland & X11), controlling media sessions via **MPRIS2 (D-Bus)**.

## Install

Download pre-built packages from [**GitHub Releases**](https://github.com/manfred-exz/hold-on/releases) or build them locally into `dist/` with `./packaging/build-packages.sh`.

### Option 1: Universal Single-File Installer (Any Linux Distro)

```bash
chmod +x holdon-1.1.0-linux-x86_64.run
./holdon-1.1.0-linux-x86_64.run
```

Useful installer flags:

| Flag | Description |
| :--- | :--- |
| `--with-evdev` | Install `/etc/udev/rules.d/72-holdon-input.rules` (`uaccess`) for instant 500 ms hardware `Play/Pause` long-press (no logout required) |
| `--no-evdev` | Skip `evdev` udev rule setup |
| `--autostart` | Enable login autostart (`~/.config/autostart/holdon.desktop`) |
| `--system` | Install system-wide to `/usr/local` (requires `sudo`; auto-installs udev rule) |
| `--no-start` | Install without launching HoldOn immediately |

### Option 2: Native Distribution Packages

- **Fedora / RHEL / openSUSE (`.rpm`)**:
  ```bash
  sudo dnf install ./holdon-1.1.0-1.x86_64.rpm
  # Upgrading from an older version:
  sudo dnf upgrade ./holdon-1.1.0-1.x86_64.rpm
  ```
- **Ubuntu / Debian / Linux Mint / Pop!_OS (`.deb`)**:
  ```bash
  sudo apt install ./holdon_1.1.0_amd64.deb
  ```
- **Arch Linux / Manjaro (`PKGBUILD`)**:
  ```bash
  cd linux/packaging && makepkg -si
  ```
- **Portable Tarball (`.tar.gz`)**:
  ```bash
  tar -xzf holdon-1.1.0-linux-x86_64.tar.gz
  cd holdon-1.1.0-linux-x86_64 && ./install.sh
  ```

Both `.rpm` and `.deb` packages automatically install and trigger `/usr/lib/udev/rules.d/72-holdon-input.rules`, so hardware `Play/Pause` long-press works right after installation without logging out.

## Using HoldOn

### System Tray

Launch **HoldOn** from your application menu (or run `holdon`). A vinyl icon appears in your system tray—its center turns warm gold with pause bars when a media target is pinned.

- **Left-click or right-click**: Open the control menu immediately (Play/Pause, Next Media Source, Open Media Picker, Clear Locked Target, 5 Themes, English / 简体中文, behavior toggles, one-click `evdev` setup, Start on Login, Exit).
- **Middle-click**: Open the floating Media Picker directly.

### Floating Media Picker Controls

| Input | Action |
| :--- | :--- |
| `↑` `↓` `←` `→` / `h` `j` `k` `l` / Scroll wheel | Move selection |
| `Enter` / `Space` / Click selected item | Toggle playback & pin session |
| Click unselected item | Highlight session |
| `Tab` / Click **Theme** badge | Cycle all 5 HUD themes live |
| `Esc` / Click outside window | Dismiss picker |

### Hardware `Play/Pause` Long-Press (`evdev`)

If you ran the standalone binary without installing `.rpm`/`.deb` or passing `--with-evdev`, enabling `evdev` takes one step (**no logout or reboot required**):

- **From the Tray Menu**: Click **`Setup evdev Permissions…` (`一键配置 evdev 权限…`)** and authenticate in the Polkit prompt.
- **Or from a terminal**:
  ```bash
  holdon setup-evdev
  ```

What this does:
1. Installs `/etc/udev/rules.d/72-holdon-input.rules` using systemd's `TAG+="uaccess"` rule (priority `72`, immediately before `73-seat-late.rules`) and runs `udevadm trigger` so your active desktop session gets instant read access to media-key `/dev/input/event*` devices (including `keyd virtual keyboard`) and `/dev/uinput`.
2. **GNOME automatic key management**: While `evdev` is active in passive mode, HoldOn automatically unbinds GNOME's conflicting `play` / `play-static` shortcuts so `Play/Pause` does not double-trigger, and automatically restores them (`gsettings reset`) whenever you disable `evdev`, switch to `uinput` grab mode, or quit HoldOn.
3. **KDE Plasma**: Uncheck *Play/Pause* under *System Settings → Shortcuts → Media Controller*, or enable **Exclusive Key Grab (uinput)** in the tray menu.

To remove the udev rule and restore GNOME defaults at any time:
```bash
holdon reset-evdev
```

## CLI & Desktop Shortcut Reference

Every daemon action is also exposed over D-Bus (`io.github.manfred_exz.HoldOn`) so you can bind custom desktop shortcuts or drive HoldOn from scripts:

```bash
holdon                   # Start daemon (flags: --no-tray, --no-evdev, --evdev-grab)
holdon tap               # Short-tap Play/Pause (repeat within 2s to switch source)
holdon picker            # Open the floating Media Picker HUD
holdon next              # Switch to and pin the next playable media source
holdon clear             # Clear pinned target
holdon theme [name]      # Switch or cycle theme:
                         #   midnight-vinyl | swiss-mono | cover-flow | hi-fi-vfd | split-stage
holdon status            # Print current daemon state as JSON
holdon setup-evdev       # Install udev uaccess rule & refresh running daemon
holdon reset-evdev       # Remove udev rule & restore GNOME default Play/Pause keys
holdon setup-help        # Print setup instructions
holdon quit              # Stop the running daemon cleanly
```

## Configuration Reference

Settings are stored in `~/.config/holdon/config.json` (created automatically when you toggle an option):

```json
{
  "picker_style": "MidnightVinyl",
  "language": "Auto",
  "single_playback": true,
  "double_tap_next_source": true,
  "playing_first": true,
  "evdev_enabled": true,
  "evdev_grab": false,
  "auto_manage_gnome_keys": true
}
```

| Field | Values | Default | Description |
| :--- | :--- | :--- | :--- |
| `picker_style` | `MidnightVinyl`, `SwissMono`, `CoverFlow`, `HiFiVfd`, `SplitStage` | `MidnightVinyl` | Active HUD theme |
| `language` | `Auto`, `English`, `Chinese` | `Auto` | UI language (`Auto` follows `LC_ALL`/`LANG`) |
| `single_playback` | `true` / `false` | `true` | Auto-pause other players when a new stream starts |
| `double_tap_next_source` | `true` / `false` | `true` | Switch to next playable source when tapped again within 2 s |
| `playing_first` | `true` / `false` | `true` | Sort playing sessions above paused ones in the picker |
| `evdev_enabled` | `true` / `false` | `true` | Listen to hardware `KEY_PLAYPAUSE` / `KEY_PLAYCD` for 500 ms hold |
| `evdev_grab` | `true` / `false` | `false` | Exclusively grab media-key devices and forward other keys via `/dev/uinput` |
| `auto_manage_gnome_keys` | `true` / `false` | `true` | Auto-unbind GNOME `play`/`play-static` while passive `evdev` is active and restore on exit |

Autostart entry path: `~/.config/autostart/holdon.desktop`.

## Uninstall

- **RPM**: `sudo dnf remove holdon`
- **DEB**: `sudo apt remove holdon`
- **Universal `.run` / `.tar.gz` user install**:
  ```bash
  ~/.local/share/holdon/uninstall.sh --remove-udev
  ```
- **Universal `--system` install**:
  ```bash
  sudo /usr/local/share/holdon/uninstall.sh --system --remove-udev
  ```

## Troubleshooting

- **Tray icon does not appear on GNOME**: Stock GNOME Shell hides StatusNotifierItem tray icons unless you install and enable the **AppIndicator and KStatusNotifierItem Support** extension.
- **Media Picker takes focus on Wayland**: Wayland compositors require keyboard focus for arrow keys/`Enter`/`Esc`; the picker closes and returns focus immediately after confirmation, `Esc`, or clicking outside.
- **Browsers show one session instead of individual tabs**: Linux Chromium/Firefox expose MPRIS2 per browser instance rather than per tab.
- **System `Play/Pause` stopped working after a forced kill (`kill -9`)**: Run `holdon reset-evdev` (or restart `holdon`) to restore GNOME's default media-key bindings.

## Build & Package from Source

Requires Rust (`cargo`, edition 2024). No GTK/Qt/libdbus/libevdev C `-devel` headers are required.

```bash
cd linux

# Run unit tests
cargo test

# Build optimized standalone binary (target/release/holdon)
cargo build --release

# Build .run, .tar.gz, .deb, and .rpm packages into ../dist/
./packaging/build-packages.sh
```
