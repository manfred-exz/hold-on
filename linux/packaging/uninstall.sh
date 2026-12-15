#!/usr/bin/env bash
set -euo pipefail

REMOVE_UDEV=0
SYSTEM_REMOVE=0

for arg in "$@"; do
    case "$arg" in
        --remove-udev) REMOVE_UDEV=1 ;;
        --system)      SYSTEM_REMOVE=1 ;;
        -h|--help)
            echo "Usage: ./uninstall.sh [--system] [--remove-udev]"
            exit 0
            ;;
    esac
done

echo "==> Stopping HoldOn if running..."
if command -v holdon >/dev/null 2>&1; then
    holdon quit >/dev/null 2>&1 || true
elif [[ -x "$HOME/.local/bin/holdon" ]]; then
    "$HOME/.local/bin/holdon" quit >/dev/null 2>&1 || true
fi

# Restore GNOME default Play/Pause keys just in case
if command -v gsettings >/dev/null 2>&1; then
    gsettings reset org.gnome.settings-daemon.plugins.media-keys play >/dev/null 2>&1 || true
    gsettings reset org.gnome.settings-daemon.plugins.media-keys play-static >/dev/null 2>&1 || true
fi

if [[ "$SYSTEM_REMOVE" -eq 1 || "$(id -u)" -eq 0 ]]; then
    rm -f /usr/local/bin/holdon \
          /usr/local/share/applications/holdon.desktop \
          /usr/local/share/icons/hicolor/scalable/apps/holdon.svg
    rm -rf /usr/local/share/holdon
    if [[ "$REMOVE_UDEV" -eq 1 || -f /etc/udev/rules.d/72-holdon-input.rules ]]; then
        rm -f /etc/udev/rules.d/72-holdon-input.rules
        udevadm control --reload-rules >/dev/null 2>&1 || true
        udevadm trigger --subsystem-match=input --action=change >/dev/null 2>&1 || true
    fi
else
    DATA_HOME="${XDG_DATA_HOME:-$HOME/.local/share}"
    CFG_HOME="${XDG_CONFIG_HOME:-$HOME/.config}"
    rm -f "$HOME/.local/bin/holdon" \
          "$DATA_HOME/applications/holdon.desktop" \
          "$DATA_HOME/icons/hicolor/scalable/apps/holdon.svg" \
          "$CFG_HOME/autostart/holdon.desktop"
    rm -rf "$DATA_HOME/holdon"
    if [[ "$REMOVE_UDEV" -eq 1 && -f /etc/udev/rules.d/72-holdon-input.rules ]]; then
        if command -v sudo >/dev/null 2>&1; then
            sudo rm -f /etc/udev/rules.d/72-holdon-input.rules
            sudo udevadm control --reload-rules || true
            sudo udevadm trigger --subsystem-match=input --action=change || true
        elif command -v pkexec >/dev/null 2>&1; then
            pkexec sh -c 'rm -f /etc/udev/rules.d/72-holdon-input.rules && udevadm control --reload-rules && udevadm trigger --subsystem-match=input --action=change'
        fi
    fi
fi

echo "HoldOn has been uninstalled."
