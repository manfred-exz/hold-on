#!/usr/bin/env bash
# Run after cargo build --release. Requires Xvfb, xdotool and dbus-run-session.
set -euo pipefail
cd "$(dirname "$0")/.."
export bin="$PWD/target/release/holdon"
unset WAYLAND_DISPLAY
export XDG_SESSION_TYPE=x11
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

for percent in 100 125 150 200; do
    export XDG_CONFIG_HOME="$work/$percent"
    export WINIT_X11_SCALE_FACTOR="$(LC_ALL=C awk "BEGIN {print $percent / 100}")"
    echo "Testing settings at $percent%"
    xvfb-run -a -s "-screen 0 1600x1300x24" dbus-run-session -- bash -se -- "$percent" <<'SESSION'
"$bin" --no-evdev --no-tray &
pid=$!
trap 'kill "$pid" 2>/dev/null || true' EXIT
for attempt in {1..50}; do
    if "$bin" status >/dev/null 2>&1; then break; fi
    sleep .1
done
"$bin" settings
id=$(timeout 5 xdotool search --sync --onlyvisible --name HoldOn | head -1)
sleep .4
scale=$1
click() {
    xdotool mousemove --window "$id" "$(($1 * scale / 100))" "$(($2 * scale / 100))" click 1
    sleep .2
}
# General: click the switch at the right edge of the single playback row.
click 490 254
"$bin" status | grep -F '"single_playback": false'
# Ignored players: unignore NectarLink, then restore it with the keyboard.
click 450 36
click 490 166
"$bin" status | grep -F '"blacklist": []'
xdotool windowfocus "$id"
sleep .2
xdotool key Tab
sleep .15
xdotool key Right
sleep .15
xdotool key Down
sleep .15
xdotool key Return
sleep .25
"$bin" status | grep -F '"nectarlink"'
"$bin" quit
wait "$pid"
SESSION
done
