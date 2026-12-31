#!/bin/bash
# Makes the packages of Credenza and a repository with them, target/rpm/repo, for the machine that is Credenza:
#   build.sh
# Needs podman. The programs are built by scripts/vm/build.sh, and RetroArch in target/retroarch. In the environment:
#   CREDENZA_SIGNING_KEY    a file with the secret key to sign them with. Without it they are signed with one that is
#                           made for this computer, and only good for trials
#   CREDENZA_NUMBER         tells packages of the same version apart, 1 if it is not there
#   CREDENZA_PACKAGES_AT    the address where the packages will be, if that is not beside what lists them
set -euo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/../.." && pwd)
main=$(dirname "$(git -C "$root" rev-parse --path-format=absolute --git-common-dir)")
work=$root/target/rpm
version=$(sed -nE '/^\[workspace.package\]/,/^\[/s/^version = "(.*)"$/\1/p' "$root/Cargo.toml")

"$root/scripts/vm/build.sh" build --release --locked -p hub-desktop -p hub-compositor -p music-player -p comic-reader -p photo-viewer -p file-explorer
programs=$main/target/vm/build/release
# Only what has changed is built again.
podman run --rm --security-opt label=disable -v "$root:$root" -w "$root" credenza-builder vendor/retroarch/build.sh

rm -rf "$work/tree" "$work/repo"
to=$work/tree/usr/lib/credenza
mkdir -p "$to" "$work/repo" "$work/tree/usr/bin" "$work/tree/usr/share/licenses/credenza" "$work/tree/etc/pki/rpm-gpg"
install -t "$to" "$programs"/{hub-desktop,hub-compositor,music-player,comic-reader,photo-viewer,file-explorer}
strip "$to"/*
cp -r "$root/crates/hub-display/ui" "$root/crates/hub-library/consoles" "$root/target/retroarch" "$to/"
ln -s ../lib/credenza/hub-desktop "$work/tree/usr/bin/credenza"
cp "$root/LICENSE" "$here"/licenses/* "$work/tree/usr/share/licenses/credenza/"
cp -r "$here/machine/." "$work/tree/"
{
    (cd "$here/machine" && find . -type f -printf '/%P\n')
    echo /etc/pki/rpm-gpg/RPM-GPG-KEY-credenza
} | sed 's,^/etc/,%config &,' >"$work/machine.files"

# It has a version of its own, so that nobody downloads it again for a new Credenza.
retroarch_version=$(sed -nE 's/^retroarch=.* # ([0-9.]+)$/\1/p' "$root/vendor/retroarch/build.sh")
retroarch_release=$(cd "$root" && TZ=UTC git log -1 --format=%cd --date=format-local:%Y%m%d%H%M -- vendor/retroarch crates/hub-core/src/system.rs)

if [ -n "${CREDENZA_SIGNING_KEY:-}" ]; then key=$(realpath "$CREDENZA_SIGNING_KEY"); else key=$work/trial.key; fi
podman build -q -t credenza-image-builder "$root/packaging/image" >/dev/null
podman run --rm --security-opt label=disable -v "$root:$root" -v "$(dirname "$key"):/key" -w "$work" \
    -e KEY="/key/$(basename "$key")" -e HERE="$here" -e AT="${CREDENZA_PACKAGES_AT:-}" credenza-image-builder \
    bash -euo pipefail -c '
    export GNUPGHOME=/root/gnupg
    install -d -m 700 "$GNUPGHOME"
    if [ ! -e "$KEY" ]; then
        gpg -q --batch --passphrase "" --quick-generate-key "Credenza, only for trials" ed25519 sign never
        (umask 077 && gpg -q --batch --armor --export-secret-keys >"$KEY")
    fi
    gpg -q --batch --import "$KEY"
    id=$(gpg --list-secret-keys --with-colons | sed -n "s/^fpr:*\([0-9A-F]*\):$/\1/p" | head -1)
    gpg --armor --export "$id" >tree/etc/pki/rpm-gpg/RPM-GPG-KEY-credenza
    rpmbuild -bb --quiet --define "_topdir /tmp/rpm" --define "_rpmdir $PWD/repo" --define "_build_name_fmt %%{NAME}-%%{VERSION}-%%{RELEASE}.%%{ARCH}.rpm" \
        --define "_binary_payload w10T0.zstdio" --define "tree $PWD/tree" --define "machine $PWD/machine.files" "$@" "$HERE/credenza.spec"
    rpmsign --define "_openpgp_sign_id $id" --addsign repo/*.rpm >/dev/null
    createrepo_c -q ${AT:+--baseurl "$AT"} repo
    gpg -q --batch --yes --armor --detach-sign -u "$id" repo/repodata/repomd.xml
    cp tree/etc/pki/rpm-gpg/RPM-GPG-KEY-credenza repo/
' build --define "newest $version" --define "number ${CREDENZA_NUMBER:-1}" --define "retroarch $retroarch_version-$retroarch_release" \
    --define "retroarch_version $retroarch_version" --define "retroarch_release $retroarch_release"
du -m "$work/repo"/*.rpm
