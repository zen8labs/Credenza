There are two ways to run Credenza:

| | For | Status |
|---|---|---|
| **Flatpak** | A PC that already has a Linux desktop | [Canary build](#canary) available |
| **[Bootable image](Bootable-Image)** | A dedicated box under the TV, without a desktop | Build it yourself for now |

## Requirements

- Linux on x86-64. Windows, macOS and ARM are not supported.
- A desktop, for the Flatpak. Credenza is developed and tested on GNOME with Wayland; other desktops are expected to work, but are less tested.
- A graphics card with working OpenGL and Vulkan drivers. Nintendo 64 and PSP games need Vulkan.
- About 700 MB of downloads on the first start, for the emulators, their free BIOS files and the browser.
- A gamepad is recommended. Everything also works with a keyboard and mouse.

### Hardware

For games up to the PlayStation 1 and videos up to Full HD:

| | Minimum | Comfortable |
|---|---|---|
| **Processor** | 4 cores like the Intel Celeron J4125 (about 1,100 points for a single thread in PassMark) | Intel N100 or better |
| **Graphics** | Integrated, with OpenGL 3.3 and decoding of H.264 | Also decodes 10-bit HEVC and AV1 |
| **Memory** | 4 GB | 8 GB |
| **Drive** | 16 GB, plus your games and videos | SSD |

The minimum is an estimate: it was measured on a faster PC at 1080p and converted, not tried on such a processor.

- Turn on **Settings › Video › Hardware decoding** on a slow PC. It is off by default, and the processor then does all the work.
- Nintendo 64, Saturn, 3DO, Jaguar and newer consoles, and PC games, are not covered by this table and can need more.

## Flatpak

### Canary

The canary is built from every commit on `main` that passes all tests. Nobody has tried it by hand, so expect rough edges.

```sh
curl -LO https://github.com/zen8labs/Credenza/releases/download/canary/credenza-canary-x86_64.flatpak
flatpak install --user --or-update credenza-canary-x86_64.flatpak
flatpak run io.github.magiskboy.Credenza
```

Credenza is then in your application menu as well.

### Updating

Download and install the file again with the same commands. Your library, settings and saves are kept.

### Uninstalling

```sh
flatpak uninstall io.github.magiskboy.Credenza
```

Add `--delete-data` to also delete settings, saves, save states, BIOS files and installed emulators. Your own folders with games, videos, music, comics and photos are never touched.

## From source

```sh
git clone https://github.com/zen8labs/Credenza.git && cd Credenza
make flatpak
flatpak install --user target/flatpak/credenza-*.flatpak
```

This needs `flatpak` and `make`. To build and run without Flatpak, see [DEVELOPMENT.md](https://github.com/zen8labs/Credenza/blob/main/DEVELOPMENT.md).

## Where Credenza keeps its data

| Installed as | Data folder |
|---|---|
| Flatpak | `~/.var/app/io.github.magiskboy.Credenza/data/credenza/` |
| Anything else | `~/.local/share/credenza/` |

```
hub.db       settings, favorites, collections, progress, your own metadata
backups/     the last three copies of hub.db
artwork/     downloaded and chosen images
themes/      themes you installed
games/       saves/, states/ and bios/
emulators/   installed emulators, each with its own settings and saves
```

To move it, start Credenza with `--data-dir <folder>`, or set `CREDENZA_DATA_DIR`. The folder must exist, and the path must be absolute.

**Next:** [Quick Start](Quick-Start)
