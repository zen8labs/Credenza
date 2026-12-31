#!/bin/bash
# A virtual machine to try Credenza in, with Fedora and no desktop. Nothing of it touches this machine:
# the disk is a file below target/vm, the network is that of QEMU, and nothing is shared.
#
#   vm.sh create              downloads Fedora, and installs what Credenza needs (some minutes)
#   vm.sh start | stop        turns it on or off
#   vm.sh ready               turns it on, and creates it before if that was never done to its end
#   vm.sh run <command>       runs it as the user of the machine, who is logged in at its first console
#   vm.sh root <command>      the same as root
#   vm.sh put <from> <to>     copies files or folders into it
#   vm.sh get <from> <to>     copies out of it
#   vm.sh sync <list> <from>  copies the files in this list from below a folder to the same place in the machine
#   vm.sh install [build]      copies the programs that build.sh made, and the RetroArch in target/, to ~/credenza
#   vm.sh console <command>   types it at the first console, where the user is logged in, and presses Enter
#   vm.sh shot <file.png> [head]   takes a picture of what its screen shows, or that of the "second" card
#   vm.sh plug <1 | 2 | 3> [size]  plugs one of its displays in, which prefers this size, such as 1920x1080
#   vm.sh pull <1 | 2 | 3>      pulls it out. At first there is only the first one
#   vm.sh key <keys>...       presses keys, by the names of QEMU, such as ret or ctrl-alt-f2
#   vm.sh type <text>         types small letters, digits and a few signs
#   vm.sh qmp <json>          asks QEMU itself
#   vm.sh keep                has "fresh" come back to how it is now
#   vm.sh fresh               forgets all that was done since "create" or "keep"
#
# VM_GPU has another graphics card than the usual one, which can only be drawn on by the processor.
# VM_SECOND=yes puts a second one into the machine as it starts, with a display that is plugged in and out as number 3.
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
# One machine and one build for all worktrees.
main=$(dirname "$(git -C "$root" rev-parse --path-format=absolute --git-common-dir)")
here=${VM_DIR:-$main/target/vm}
image=Fedora-Cloud-Base-Generic-44-1.7.x86_64.qcow2
sums=Fedora-Cloud-44-1.7-x86_64-CHECKSUM
from=https://dl.fedoraproject.org/pub/fedora/linux/releases/44/Cloud/x86_64/images
port=${VM_PORT:-22044}
usual='{"driver":"virtio-gpu-pci","id":"gpu","xres":1280,"yres":720,"max_outputs":2,"outputs":[{"name":"Desk"},{"name":"Television"}]}'
gpu=${VM_GPU:-$usual}
packages=(mesa-dri-drivers mesa-libEGL mesa-libgbm mesa-libGL mesa-libGLES libseat libinput fontconfig dejavu-sans-fonts google-noto-sans-fonts
    gstreamer1-plugins-base gstreamer1-plugins-good gstreamer1-plugin-libav gstreamer1-plugins-bad-free pipewire pipewire-pulseaudio pipewire-alsa
    pipewire-gstreamer pipewire-utils pulseaudio-utils wireplumber alsa-lib xorg-x11-server-Xwayland libXinerama libXi libXrandr libXcursor libX11-xcb libxkbcommon-x11 mpv labwc
    NetworkManager-wifi wpa_supplicant iw bluez hostapd dnsmasq kernel-modules kernel-modules-extra kernel-modules-internal rsync python3-evdev
    python3-dbusmock python3-gobject libdrm drm-utils polkit xkeyboard-config ffmpeg-free grim wtype usbutils pciutils psmisc
    --enablerepo=fedora-cisco-openh264 gstreamer1-plugin-openh264)

say() { python3 "$root/scripts/vm/qmp.py" "$here/qmp" "$@"; }
remote() {
    local user=$1
    shift
    ssh -q -i "$here/key" -p "$port" -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o ConnectTimeout=3 "$user@127.0.0.1" "$@"
}
runs() { [ -f "$here/pid" ] && kill -0 "$(cat "$here/pid")" 2>/dev/null; }
wait_for() {
    for _ in $(seq 90); do
        if remote tester true 2>/dev/null; then return; fi
        sleep 1
    done
    echo "the machine does not answer; see $here/console" >&2
    exit 1
}
start() {
    if runs; then return; fi
    local second=()
    if [ -n "${VM_SECOND:-}" ]; then
        # On a bus of its own, as in a slot.
        second=(-device pcie-root-port,id=slot1,chassis=1
            -device '{"driver":"virtio-gpu-pci","id":"second","bus":"slot1","xres":1600,"yres":900,"outputs":[{"name":"Beamer"}]}'
            -vnc unix:"$here/display3",display=second)
    fi
    qemu-system-x86_64 -name credenza-test -machine q35,accel=kvm -cpu host -smp "${VM_CPUS:-6}" -m "${VM_MEMORY:-6G}" \
        -drive file="$here/disk.qcow2",if=virtio -drive file="$here/seed.iso",if=virtio,format=raw,readonly=on \
        -nic user,model=virtio-net-pci,hostfwd=tcp:127.0.0.1:"$port"-:22 \
        -vga none -device "$gpu" -display "${VM_DISPLAY:-none}" \
        -vnc unix:"$here/display1",display=gpu,head=0 -vnc unix:"$here/display2",display=gpu,head=1 "${second[@]}" \
        -device virtio-keyboard-pci -device virtio-mouse-pci \
        -device qemu-xhci,id=usb \
        -audiodev none,id=nothing -device ich9-intel-hda -device hda-duplex,audiodev=nothing \
        -serial file:"$here/console" -qmp unix:"$here/qmp",server=on,wait=off -pidfile "$here/pid" -daemonize
    wait_for
    # Else it cannot be pulled out: QEMU only hears of what is new.
    plug 1 1280 720
    if [ -n "${VM_SECOND:-}" ]; then plug 3 1600 900; fi
}
plug() { python3 "$root/scripts/vm/plug.py" "$here/display$1" "$2" "$3"; }
stop() {
    if ! runs; then return; fi
    say '{"execute":"system_powerdown"}' >/dev/null || true
    for _ in $(seq 20); do
        if ! runs; then return; fi
        sleep 1
    done
    say '{"execute":"quit"}' >/dev/null || true
}
create() {
    mkdir -p "$here"
    cd "$here"
    [ -f $sums ] || curl -fsSLO $from/$sums
    [ -f $image ] || curl -fSLO $from/$image
    sha256sum --ignore-missing -c $sums
    [ -f key ] || ssh-keygen -q -t ed25519 -N '' -C credenza-test -f key
    mkdir -p seed
    echo 'instance-id: credenza-test' >seed/meta-data
    cat >seed/user-data <<DATA
#cloud-config
hostname: credenza-test
disable_root: false
users:
  - name: tester
    groups: [wheel, video, render, input]
    sudo: ALL=(ALL) NOPASSWD:ALL
    ssh_authorized_keys: ["$(cat key.pub)"]
  - name: root
    ssh_authorized_keys: ["$(cat key.pub)"]
write_files:
  - path: /etc/systemd/system/getty@tty1.service.d/login.conf
    content: |
      [Service]
      ExecStart=
      ExecStart=-/sbin/agetty --autologin tester --noclear %I linux
DATA
    xorriso -as mkisofs -quiet -V cidata -J -r -o seed.iso seed
    qemu-img create -q -f qcow2 -b $image -F qcow2 disk.qcow2 30G
    start
    remote root "cloud-init status --wait >/dev/null; dnf -y -q upgrade --setopt=install_weak_deps=False; dnf -y -q install --setopt=install_weak_deps=False ${packages[*]}"
    # As a login would find it: sound starts when it is asked for.
    remote tester 'systemctl --user preset-all' 2>/dev/null
    keep
}
ready() {
    if runs; then return; fi
    qemu-img snapshot -l "$here/disk.qcow2" 2>/dev/null | grep -qw created || (create)
    start
}
keep() {
    stop
    qemu-img snapshot -d created "$here/disk.qcow2" 2>/dev/null || true
    qemu-img snapshot -c created "$here/disk.qcow2"
}
copy() { rsync -a -e "ssh -q -i $here/key -p $port -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null" "$@"; }
install() {
    remote tester mkdir -p credenza
    (cd "${1:-$here/build}/release" && copy hub-desktop hub-compositor music-player comic-reader photo-viewer file-explorer tester@127.0.0.1:credenza/)
    copy "$root/crates/hub-display/ui" "$root/crates/hub-library/consoles" tester@127.0.0.1:credenza/
    if [ -d "$main/target/retroarch" ]; then copy "$main/target/retroarch" tester@127.0.0.1:credenza/; fi
}
case ${1:-} in
create | start | stop | ready | keep) "$1" ;;
install) install "${2:-}" ;;
run) shift; remote tester "$@" ;;
root) shift; remote root "$@" ;;
put) copy "${@:2:$#-2}" tester@127.0.0.1:"${!#}" ;;
sync) copy --files-from="$2" "$3" root@127.0.0.1:"$3" ;;
get) copy tester@127.0.0.1:"$2" "$3" ;;
console)
    # Long lines take long to type, so they are in a file.
    printf '%s\n' "${*:2}" | remote tester 'cat >c'
    say type '. ./c'
    say key ret
    ;;
shot) say shot "$(realpath -m "$2")" "${3:-0}" ;;
plug) size=${3:-1280x720}; plug "$2" "${size%x*}" "${size#*x}" ;;
pull) plug "$2" 0 0 ;;
key) shift; say key "$@" ;;
type) shift; say type "$@" ;;
qmp) say "$2" ;;
fresh) stop; qemu-img snapshot -a created "$here/disk.qcow2" ;;
*) sed -n '2,/^set/p' "$0" | grep '^#' | cut -c3-; exit 1 ;;
esac
