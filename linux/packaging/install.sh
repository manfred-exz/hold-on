#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

SYSTEM_INSTALL=0
WITH_EVDEV=""
AUTOSTART=0
NO_START=0

usage() {
    cat <<'EOF'
HoldOn Linux Installer

Usage: ./install.sh [OPTIONS]

Options:
  --system       Install system-wide to /usr/local (requires root; auto-installs evdev udev rule)
  --with-evdev   Install udev uaccess rule (/etc/udev/rules.d/72-holdon-input.rules) for instant
                 hardware Play/Pause 500ms long-press (no logout required)
  --no-evdev     Skip evdev udev rule installation/prompt
  --autostart    Enable HoldOn autostart on desktop login (~/.config/autostart/holdon.desktop)
  --no-start     Do not launch HoldOn automatically after installing
  -h, --help     Show this help message
EOF
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --system)     SYSTEM_INSTALL=1 ;;
        --with-evdev) WITH_EVDEV="yes" ;;
        --no-evdev)   WITH_EVDEV="no" ;;
        --autostart)  AUTOSTART=1 ;;
        --no-start)   NO_START=1 ;;
        -h|--help)    usage; exit 0 ;;
        *)            echo "Unknown option: $1" >&2; usage; exit 1 ;;
    esac
    shift
done

BIN_SRC="$SCRIPT_DIR/bin/holdon"
DESKTOP_SRC="$SCRIPT_DIR/share/applications/holdon.desktop"
ICON_SRC="$SCRIPT_DIR/share/icons/hicolor/scalable/apps/holdon.svg"
UDEV_SRC="$SCRIPT_DIR/share/udev/72-holdon-input.rules"
UNINSTALL_SRC="$SCRIPT_DIR/uninstall.sh"

if [[ ! -f "$BIN_SRC" ]]; then
    echo "Error: binary not found at $BIN_SRC" >&2
    exit 1
fi

if [[ "$SYSTEM_INSTALL" -eq 1 ]]; then
    if [[ "$(id -u)" -ne 0 ]]; then
        echo "Error: --system requires root privileges (run with sudo)." >&2
        exit 1
    fi
    PREFIX="/usr/local"
    BIN_DIR="$PREFIX/bin"
    APP_DIR="$PREFIX/share/applications"
    ICON_DIR="$PREFIX/share/icons/hicolor/scalable/apps"
    META_DIR="$PREFIX/share/holdon"
else
    PREFIX="${XDG_DATA_HOME:-$HOME/.local/share}"
    BIN_DIR="$HOME/.local/bin"
    APP_DIR="$PREFIX/applications"
    ICON_DIR="$PREFIX/icons/hicolor/scalable/apps"
    META_DIR="$PREFIX/holdon"
fi

echo "==> Installing HoldOn to $BIN_DIR/holdon"
install -Dm755 "$BIN_SRC" "$BIN_DIR/holdon"
install -Dm644 "$ICON_SRC" "$ICON_DIR/holdon.svg"
install -Dm755 "$UNINSTALL_SRC" "$META_DIR/uninstall.sh"

mkdir -p "$APP_DIR"
sed "s|^Exec=holdon$|Exec=$BIN_DIR/holdon|" "$DESKTOP_SRC" > "$APP_DIR/holdon.desktop"
chmod 644 "$APP_DIR/holdon.desktop"

if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$APP_DIR" >/dev/null 2>&1 || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -f -t "$(dirname "$(dirname "$ICON_DIR")")" >/dev/null 2>&1 || true
fi

install_udev_rule() {
    echo "==> Installing udev uaccess rule (/etc/udev/rules.d/72-holdon-input.rules)..."
    local cmd="install -Dm644 '$UDEV_SRC' /etc/udev/rules.d/72-holdon-input.rules && udevadm control --reload-rules && udevadm trigger --subsystem-match=input --action=change && (udevadm trigger --name-match=uinput --action=change || true)"
    if [[ "$(id -u)" -eq 0 ]]; then
        sh -c "$cmd"
    elif command -v pkexec >/dev/null 2>&1 && [[ ! -t 0 ]]; then
        pkexec sh -c "$cmd"
    elif command -v sudo >/dev/null 2>&1; then
        sudo sh -c "$cmd"
    elif command -v pkexec >/dev/null 2>&1; then
        pkexec sh -c "$cmd"
    else
        echo "Warning: neither sudo nor pkexec found; skipping udev rule." >&2
        return 1
    fi
    echo "    udev rule active (no logout or reboot required)."
}

if [[ "$SYSTEM_INSTALL" -eq 1 && "$WITH_EVDEV" != "no" ]]; then
    install_udev_rule || true
elif [[ "$WITH_EVDEV" == "yes" ]]; then
    install_udev_rule || true
elif [[ -z "$WITH_EVDEV" && -t 0 ]]; then
    echo ""
    read -r -p "Enable hardware Play/Pause 500ms long-press now (installs udev uaccess rule, no logout needed)? [Y/n] " ans
    if [[ -z "$ans" || "$ans" =~ ^[Yy]$ ]]; then
        install_udev_rule || true
    fi
fi

if [[ "$AUTOSTART" -eq 1 && "$SYSTEM_INSTALL" -eq 0 ]]; then
    AUTOSTART_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/autostart"
    mkdir -p "$AUTOSTART_DIR"
    cp "$APP_DIR/holdon.desktop" "$AUTOSTART_DIR/holdon.desktop"
    echo "==> Enabled login autostart at $AUTOSTART_DIR/holdon.desktop"
fi

echo ""
echo "HoldOn installed successfully!"
echo "  Binary:    $BIN_DIR/holdon"
echo "  Launcher:  $APP_DIR/holdon.desktop"
echo "  Uninstall: $META_DIR/uninstall.sh"
if [[ "$SYSTEM_INSTALL" -eq 0 && ":$PATH:" != *":$BIN_DIR:"* ]]; then
    echo ""
    echo "Note: $BIN_DIR is not in your PATH yet. Add this to your shell profile (~/.bashrc or ~/.zshrc):"
    echo "  export PATH=\"\$HOME/.local/bin:\$PATH\""
fi

if [[ "$NO_START" -eq 0 && "$SYSTEM_INSTALL" -eq 0 && ( -n "${WAYLAND_DISPLAY:-}" || -n "${DISPLAY:-}" ) ]]; then
    echo "==> Starting HoldOn..."
    "$BIN_DIR/holdon" quit >/dev/null 2>&1 || true
    sleep 0.2
    nohup "$BIN_DIR/holdon" >/dev/null 2>&1 &
    disown || true
fi
