#!/bin/bash
# Plays one thing in the machine, and says how that went:
#   trial.sh <nested | direct> <fullscreen | decorated> <file in the machine> [seconds] [record]
# Pictures of it, the log and what was recorded are in target/vm/trials.
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
main=$(dirname "$(git -C "$root" rev-parse --path-format=absolute --git-common-dir)")
vm=$root/scripts/vm/vm.sh
how=$1 mode=$2 file=$3 seconds=${4:-9} records=${5:-}
name=$how-$mode-$(basename "${file%.*}" | tr -c 'a-zA-Z0-9\n' '_')
out=$main/target/vm/trials
mkdir -p "$out"
hub() { "$vm" run ". inside/env.sh; hub-desktop ${*@Q}" 2>/dev/null; }
case $file in
*/Games/*) hub config set games.mode "$mode" ;;
*/Videos/*) hub config set video.mode "$mode" ;;
*/Music/*) hub config set music.mode "$mode" ;;
*/Comics/*) hub config set comics.mode "$mode" ;;
*/[Pp]hotos/*) hub config set photos.mode "$mode" ;;
esac
nav=
[ -z "$records" ] || nav="HUB_DESKTOP_NAV=wait:500,capture:video,wait:$(((seconds + 5) * 1000)),capture:video"
"$vm" run 'rm -rf hub.log Videos/Credenza; date +%s >since'
"$vm" console "$nav inside/$how.sh"
for _ in $(seq 40); do
    if "$vm" run 'grep -q "opening the main window" hub.log 2>/dev/null'; then break; fi
    sleep 0.5
done
sleep 3
"$vm" shot "$out/$name-hub.png"
hub play "$file" || echo "not played"
sleep "$seconds"
"$vm" shot "$out/$name.png"
"$vm" run 'uptime | sed "s/.*load/load/"; pkill -x "retroarch|mpv|music-player|comic-reader|photo-viewer" || echo "no player ran"'
sleep 2
"$vm" shot "$out/$name-after.png"
if [ -n "$records" ]; then
    for _ in $(seq 30); do
        if "$vm" run 'grep -q "video saved" hub.log'; then break; fi
        sleep 0.5
    done
    "$vm" get Videos/Credenza/ "$out/$name-recorded/"
fi
hub quit || echo "Hub does not end"
sleep 1.5
"$vm" shot "$out/$name-end.png"
"$vm" get hub.log "$out/$name.log"
# What runs as a unit of systemd writes there.
"$vm" run 'journalctl --user --since "@$(cat since)" -o cat --no-pager' >>"$out/$name.log"
"$vm" run 'pgrep -l "hub-|retroarch|mpv|labwc" || true'
sed 's/\x1b\[[0-9;]*m//g' "$out/$name.log" | grep -oE "(the player is over|frames of the screen|video saved|WARN|ERROR|panicked).*" | grep -v "hub_desktop::awake" | cut -c1-220 || true
