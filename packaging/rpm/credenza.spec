# Credenza as packages of Fedora, for the machine that is Credenza (ADR-0103). build.sh has built all of it before,
# and says where it is, and what is `newest`.
Name:           credenza
Version:        %{newest}
Release:        %{number}%{?dist}
Summary:        A launcher for games, films, music, comics and photos
License:        GPL-3.0-only
URL:            https://github.com/zen8labs/Credenza
ExclusiveArch:  x86_64

# The libraries come by themselves. These are what it starts, or talks to.
Requires:       credenza-retroarch = %{retroarch}
Requires:       mpv
Requires:       fontconfig
Requires:       google-noto-sans-fonts
# Signs that the interface uses, and names in Chinese, Japanese and Korean
Requires:       dejavu-sans-fonts
Requires:       google-noto-sans-cjk-vf-fonts
Requires:       pipewire
Requires:       pipewire-alsa
Requires:       pipewire-pulseaudio
Requires:       wireplumber
Requires:       NetworkManager-wifi
Requires:       bluez
Requires:       udisks2
# Music, and videos of the screen
Requires:       gstreamer1-plugins-base
Requires:       gstreamer1-plugins-good
Requires:       gstreamer1-plugins-bad-free
Requires:       gstreamer1-plugin-libav

%global debug_package %{nil}
%global __os_install_post %{nil}
# Nobody else is to use the libraries in there.
%global __provides_exclude_from ^/usr/lib/credenza/.*$

%description
Credenza shows games, films, music, comics and photos on one screen, and starts what plays them.

%package retroarch
Summary:        RetroArch with the cores that Credenza uses
Version:        %{retroarch_version}
Release:        %{retroarch_release}
License:        GPL-3.0-or-later AND GPL-2.0-or-later AND GPL-2.0-only AND MPL-2.0 AND MIT

%description retroarch
Of its own, as it is large and seldom changes. Each core has a license of its own, which its file in info says.

%package machine
Summary:        A machine that starts into Credenza
Version:        %{newest}
Release:        %{number}%{?dist}
Requires:       credenza = %{newest}-%{number}%{?dist}
Requires:       btrfs-progs
Requires:       dnf5
Requires:       dracut
Requires:       grub2-tools-minimal
Requires:       policycoreutils
Requires:       polkit
Requires:       procps-ng
Requires:       zram-generator

%description machine
Has the first console start Credenza, and updates all of the system when Credenza asks for it. Not for a machine that
is anything else.

# What the system calls itself, also when the package that has another name for it is updated.
%triggerin machine -- generic-release-common
ln -sf ../usr/lib/credenza/os-release /etc/os-release

%install
cp -a %{tree}/. %{buildroot}/

%files
%license /usr/share/licenses/credenza
/usr/bin/credenza
%dir /usr/lib/credenza
/usr/lib/credenza/hub-desktop
/usr/lib/credenza/hub-compositor
/usr/lib/credenza/music-player
/usr/lib/credenza/comic-reader
/usr/lib/credenza/photo-viewer
/usr/lib/credenza/file-explorer
/usr/lib/credenza/ui
/usr/lib/credenza/consoles

%files retroarch
/usr/lib/credenza/retroarch

%files machine -f %{machine}
