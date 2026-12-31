#!/bin/bash
# Tries Credenza at a console of this computer, on its real graphics card (ADR-0110). For whoever maintains it, not for
# agents. Nothing is installed: the programs, the data and the logs are in target/console.
#
#   console.sh prepare            puts everything there; needs podman. To be done on the desktop
#   console.sh [options ...]      starts Credenza. To be done at a console: Ctrl+Alt+F3, and log in there
#
# The display has to be plugged into the card that is to be tried; without a choice, one that is plugged in comes first.
# Ctrl+Alt+F2 leads back to the desktop, also while Credenza runs. If it hangs: "pkill hub-desktop" there.
set -euo pipefail
root=$(cd "$(dirname "$(readlink -f "$0")")/.." && pwd)
here=$root/target/console
programs=(hub-desktop hub-compositor music-player comic-reader photo-viewer file-explorer)

prepare() {
    "$root/scripts/vm/build.sh" build --release --locked "${programs[@]/#/-p}"
    mkdir -p "$here/credenza" "$here/lib"
    cp "${programs[@]/#/$root/target/vm/build/release/}" "$here/credenza/"
    cp -r "$root/crates/hub-display/ui" "$root/crates/hub-library/consoles" "$here/credenza/"
    ln -sfn "$root/target/retroarch" "$here/credenza/retroarch"
    # A desktop does not always have it.
    podman run --rm credenza-builder cat /usr/lib64/libseat.so.1 >"$here/lib/libseat.so.1"
    local missing
    missing=$(LD_LIBRARY_PATH=$here/lib ldd "${programs[@]/#/$here/credenza/}" "$root/target/retroarch/retroarch" | awk '/not found/ { print $1 }' | sort -u)
    if [ -n "$missing" ]; then echo "this computer has no" $missing >&2; exit 1; fi
    command -v mpv >/dev/null || echo "there is no mpv in the PATH, so no video can be tried"
    echo "ready. Now at a console: $(realpath --relative-to="$HOME" "$0" | sed 's,^,~/,')"
}

# What the computer is, for whoever reads the log.
describe() {
    date
    uname -r
    lspci -nnk | grep -A3 -E 'VGA|3D|Display' || true
    for port in /sys/class/drm/card*-*; do
        echo "$(basename "$port") $(cat "$port/status") $(basename "$(readlink -f "$port/../device/driver")")"
    done
    ls -l /dev/dri/by-path
    cat /proc/driver/nvidia/version 2>/dev/null || true
}

# Which graphics cards each program has open, whenever that changes.
watch_cards() {
    local pid now last=
    while sleep 3; do
        now=$(for pid in $(pgrep -u "$(id -u)" 'retroarch|mpv|hub-|pcsx2|rpcs3|PPSSPP|flycast|xemu' || true); do
            find "/proc/$pid/fd" -lname '/dev/dri/*' -printf "$(cat "/proc/$pid/comm" 2>/dev/null) %l\n" -o \
                -lname '/dev/nvidia[0-9]*' -printf "$(cat "/proc/$pid/comm" 2>/dev/null) %l\n" 2>/dev/null || true
        done | sort -u)
        if [ "$now" != "$last" ]; then printf '%(%T)T\n%s\n' -1 "$now"; fi
        last=$now
    done
}

run() {
    if [ -n "${WAYLAND_DISPLAY:-}${DISPLAY:-}" ]; then echo "this is a desktop: log in at a console, with Ctrl+Alt+F3" >&2; exit 1; fi
    [ -x "$here/credenza/hub-desktop" ] || { echo "\"console.sh prepare\" comes first" >&2; exit 1; }
    local logs watching began ended=0
    began=$(date +%s)
    logs=$here/logs/$(date +%m%d-%H%M%S)
    mkdir -p "$logs" "$here/data"
    describe >"$logs/computer" 2>&1
    watch_cards >"$logs/cards" 2>&1 &
    watching=$!
    CREDENZA_DATA_DIR=${CREDENZA_DATA_DIR:-$here/data} HUB_DESKTOP_NO_INSTALLS=1 LD_LIBRARY_PATH=$here/lib PATH=$here/credenza:$PATH \
        RUST_LOG=${RUST_LOG:-info} "$here/credenza/hub-desktop" "$@" >"$logs/credenza" 2>&1 || ended=$?
    kill "$watching"
    # systemd has what the compositor and the players say.
    journalctl --user --since "@$began" --no-pager >"$logs/programs" 2>&1 || true
    journalctl -k --since "@$began" --no-pager >"$logs/kernel" 2>&1 || true
    echo "Credenza ended with $ended. The logs are in $logs"
}

case ${1:-} in
prepare) prepare ;;
-h | --help) sed -n '2,/^set/p' "$0" | grep '^#' | cut -c3- ;;
*) run "$@" ;;
esac
