<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="./assets/logo/lockup-dark.svg">
  <img src="./assets/logo/lockup-light.svg" alt="Credenza" height="88">
</picture>

**An open source couch frontend for games, movies, music, comics and photos on Linux**

[![CI](https://github.com/zen8labs/Credenza/actions/workflows/ci.yml/badge.svg)](https://github.com/zen8labs/Credenza/actions/workflows/ci.yml)
[![License: GPL v3](https://img.shields.io/badge/license-GPLv3-blue.svg)](./LICENSE)
![Platform: Linux x86-64](https://img.shields.io/badge/platform-Linux%20x86--64-lightgrey.svg)

[Demo video](https://youtu.be/51VVQfnSZNw) · [Installation](#installation) · [Documentation](https://github.com/zen8labs/Credenza/wiki) · [Report a bug](https://github.com/zen8labs/Credenza/issues) · [Tiếng Việt](./README_vi.md)

<a href="https://youtu.be/51VVQfnSZNw"><img src="./assets/demo.webp" alt="Credenza in 46 seconds: the library, games, music and the overlay"></a>

</div>

Credenza turns a Linux PC into a console for everything you own. It scans your folders into one library that you browse with a gamepad, and launches each item in a dedicated player: RetroArch and standalone emulators, mpv, and its own music player, comic reader and photo viewer.

If you use EmulationStation for games and Kodi for the rest, Credenza is one interface for both.

## Features

- **38 consoles, preconfigured.** Ships its own RetroArch with 28 cores. Flycast, PCSX2, PPSSPP, RPCS3 and xemu are downloaded and configured on first launch.
- **PC games.** Add any Linux executable next to your ROMs.
- **Reads the metadata you have.** Kodi `.nfo`, EmulationStation `gamelist.xml`, `ComicInfo.xml`, audio tags and `.lrc` lyrics. Optional scraping from TMDB, TVmaze, MusicBrainz, RAWG, Comic Vine and libretro.
- **Themes.** 13 built in. Written in [Slint](https://slint.dev), with live reload.
- **Decorated mode.** Games on a television with their box and original gamepad beside it, or on the handheld itself, with buttons that light up as you press them; ambient light around videos, a spinning record with synced lyrics.
- **In-game overlay.** Music controls and a web browser over anything that is running.
- **Capture.** Screenshots and H.264 recording from the gamepad, no OBS needed.
- **Scriptable.** A [command line](https://github.com/zen8labs/Credenza/wiki/Command-Line) to launch, query and configure everything.

<table>
  <tr>
    <td><img src="./wiki/images/consoles.webp" alt="Consoles on the home screen"></td>
    <td><img src="./wiki/images/game.webp" alt="A NES game in decorated mode"></td>
  </tr>
  <tr>
    <td><img src="./wiki/images/music.webp" alt="The music player with synced lyrics"></td>
    <td><img src="./wiki/images/comic.webp" alt="The comic reader"></td>
  </tr>
</table>

## Installation

> [!NOTE]
> Credenza is in early development. There are no stable [releases](https://github.com/zen8labs/Credenza/releases) yet, only a canary build of the latest `main`.

### Canary

For a PC with a Linux desktop. Requires `flatpak`.

```sh
curl -LO https://github.com/zen8labs/Credenza/releases/download/canary/credenza-canary-x86_64.flatpak
flatpak install --user --or-update credenza-canary-x86_64.flatpak
flatpak run io.github.magiskboy.Credenza
```

### From source

```sh
git clone https://github.com/zen8labs/Credenza.git && cd Credenza
```

#### Flatpak

For a PC with a Linux desktop. Requires `flatpak` and `make`.

```sh
make flatpak
flatpak install --user target/flatpak/credenza-*.flatpak
flatpak run io.github.magiskboy.Credenza
```

#### Bootable image

For a dedicated TV box: a minimal system made of Fedora packages that boots straight into Credenza, with atomic updates and rollback. Requires `podman`, `make` and [rustup](https://rustup.rs) to build; a UEFI machine with Intel or AMD graphics and a 16 GB drive to run.

```sh
make image    # target/image/credenza-<version>-x86_64.img.xz
```

Flash it with [balenaEtcher](https://etcher.balena.io) or Rufus. **This erases the target drive.** See the [image guide](https://github.com/zen8labs/Credenza/wiki/Bootable-Image).

### BIOS files

Some systems need a BIOS dumped from your own console. Drop it anywhere in your ROM folder and Credenza will find it. No games or BIOS files are included.

## Documentation

The [wiki](https://github.com/zen8labs/Credenza/wiki) has all guides.

| | |
|---|---|
| Getting started | [Quick start](https://github.com/zen8labs/Credenza/wiki/Quick-Start) · [Adding your content](https://github.com/zen8labs/Credenza/wiki/Adding-Your-Content) · [Controls](https://github.com/zen8labs/Credenza/wiki/Controls) |
| Games | [Supported systems](https://github.com/zen8labs/Credenza/wiki/Supported-Systems) · [BIOS files](https://github.com/zen8labs/Credenza/wiki/BIOS-Files) · [Emulators and settings](https://github.com/zen8labs/Credenza/wiki/Emulators-and-Settings) · [PC games](https://github.com/zen8labs/Credenza/wiki/PC-Games) |
| Media | [Video](https://github.com/zen8labs/Credenza/wiki/Video) · [Music](https://github.com/zen8labs/Credenza/wiki/Music) · [Comics](https://github.com/zen8labs/Credenza/wiki/Comics) · [Photos](https://github.com/zen8labs/Credenza/wiki/Photos) |
| Customizing | [Collections and metadata](https://github.com/zen8labs/Credenza/wiki/Collections-and-Metadata) · [Themes](https://github.com/zen8labs/Credenza/wiki/Themes) · [Making a theme](https://github.com/zen8labs/Credenza/wiki/Making-a-Theme) |
| Advanced | [Command line](https://github.com/zen8labs/Credenza/wiki/Command-Line) · [Bootable image](https://github.com/zen8labs/Credenza/wiki/Bootable-Image) |
| Help | [Troubleshooting](https://github.com/zen8labs/Credenza/wiki/Troubleshooting) · [FAQ](https://github.com/zen8labs/Credenza/wiki/FAQ) |

## Building from source

```sh
make retroarch    # once, about 300 MB of downloads
make run          # build and run in a window
make check        # lint and test
```

Dependencies and architecture are described in [DEVELOPMENT.md](./DEVELOPMENT.md); `make` lists all targets.

## Contributing

Bug reports and pull requests are welcome. Read [AGENT.md](./AGENT.md) first: it holds the design rules and conventions, for humans and coding agents alike.

## License

[GPL-3.0-only](./LICENSE). Bundled components keep their own licenses, and some libretro cores prohibit commercial use.

<sub>Screenshots show free content: open movies by the Blender Foundation (CC BY), Apotris by akouzoukos (GPL-3.0), "Cherry" by Josh Woodward (CC BY 4.0) and Pepper&Carrot by David Revoy (CC BY 4.0). Console names are trademarks of their owners, who are not affiliated with this project.</sub>
