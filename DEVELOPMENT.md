# DEVELOPMENT.md

Setup, architecture and decisions of Credenza, which the code and this guide call **Hub** (ADR-0070).
Rules and invariants are in [`AGENT.md`](./AGENT.md); how Credenza is used is in [`wiki/`](./wiki).

It says what holds and why, in short; measurements and what was tried for each decision are left out.

## 1. Prerequisites

- **Rust**, latest stable, with `rustfmt` and `clippy`; a C/C++ toolchain, `cmake` and `pkg-config`.
- The headers of Wayland and xkbcommon, for the `hub-compositor`; and those of `libseat`, `libinput`, `gbm` and `libudev`, without which it is built
  for desktops alone, with `--no-default-features`.
- **libpulse**, for the sound of the system; its headers are used if they are there.
- **libheif** 1.17 or later with its headers, for the `photo-viewer`. Fedora: `libheif-devel`.
- **GStreamer** with its headers (tried with 1.28). Fedora: `gstreamer1-devel gstreamer1-plugins-base-devel`
  to build, `gstreamer1-plugins-good gstreamer1-plugin-libav` to run.
- **mpv** in `PATH`, built with `sdl2-gamepad`, which is off by default.
- **RetroArch**: Hub's own, never an installed one. Building it also needs `make`, `git`, `curl`, `bsdtar`, and the
  headers of Wayland, X11, EGL, KMS, Vulkan, ALSA, udev, xkbcommon and FreeType. Tried on Fedora only.
- At runtime: systemd and D-Bus (there is a fallback without systemd), and `gio` for the `file-explorer`.

## 2. Getting started

```sh
make retroarch    # into target/retroarch; downloads about 300 MB the first time
make run          # builds Hub and its five programs, and opens Hub in a window
make check        # before committing: format, clippy and all tests
```

`make` alone lists all commands. `make build` has the `hub-compositor` for desktops alone; clippy runs in a container, where the libraries for the rest are.
There is no `make clean`: `target/` also has the drives of the virtual machines, RetroArch and the images.

### Content

Hub scans the Music and Videos folders, `~/ROMs`, `~/roms`, `~/Emulation/roms`, `~/RetroPie/roms`, `~/Comics`,
`~/Documents/Comics` and RetroArch's playlists. Folders chosen in *Settings › Library* replace those of that type.
ROMs go in one folder per console, by its EmulationStation or No-Intro name (`hub-core/src/system.rs`).
`scripts/sample-library.py` builds a large library to try things on in `.media-test/`, which is started with
`.media-test/run.sh`. Its artwork is other people's: never commit or publish it.

### Data folder

`~/.local/share/credenza/`, or an existing absolute path in `CREDENZA_DATA_DIR` or `--data-dir`. One Hub at a time.

```
hub.db       # SQLite: settings, favorites, collections, progress, the user's metadata, answers of services
artwork/     # fetched images; own/ chosen by the user, comics/ covers, captures/ pictures of videos
themes/      # installed themes; packed ones are unpacked to unpacked/
games/       # saves/, states/, bios/
emulators/   # those Hub installed, each with all it keeps
backups/     # the last three copies of hub.db: daily, and before its schema changes
```

BIOS files, in `games/bios/`, for whoever puts them there by hand (ADR-0048):

| Console | Files |
|---|---|
| ColecoVision | `colecovision.rom` |
| Intellivision | `exec.bin` and `grom.bin` |
| Famicom Disk System | `disksys.rom` |
| Sega CD | `bios_CD_U.bin`, `bios_CD_E.bin` or `bios_CD_J.bin`, by region |
| Saturn | `mpr-17933.bin`, or `sega_101.bin` for Japan |
| PC Engine CD | `syscard3.pce` |
| Neo Geo | `fbneo/neogeo.zip` |
| 3DO | `panafz1.bin`, `panafz10.bin` or `goldstar.bin` |
| PlayStation | `scph5501.bin`, `scph5502.bin` or `scph5500.bin`, not needed |
| PlayStation 2 | any in `pcsx2/bios/` |
| Dreamcast | `dc/dc_boot.bin`, not needed |
| Xbox | `xbox/mcpx_1.0.bin`, `xbox/bios.bin`; `xbox/xbox_hdd.qcow2` is downloaded |

### Buttons

| | Keyboard | Gamepad (as on an Xbox) |
|---|---|---|
| Move | Arrows | D-pad or left stick |
| Open, go back | Enter, Esc | A, B |
| Switch tabs | PgUp, PgDn | LB, RB |
| Previous or next section | `[`, `]` | LT, RT |
| Filter, favorite | F, S | Y, X |
| Search, menu | `/`, M | Start, Select |
| End what is being played | | Select and Start, twice |
| Overlay over what is played | Shift+Tab, if it is on | Guide |

While a gamepad is connected, the keyboard and the mouse do nothing in Hub (ADR-0033).
`HUB_DESKTOP_INPUT=keyboard` has it ignore gamepads, `=gamepad` the other two.

### Languages

Texts are in `hub-core/src/language/`, one file per language. To add one, copy `en.rs` and add it to `Language` in
`mod.rs`; the compiler names what is missing. A new text is a field of `Texts`; one for a `.slint` file also goes in
`ui/texts.slint` and `src/window/texts.rs` of `hub-display`.

### Trying things without a person

```sh
SLINT_BACKEND=winit-software HUB_DESKTOP_NAV=next-tab,confirm \
  HUB_DESKTOP_SNAPSHOT=/tmp/hub.rgba cargo run -p hub-desktop
magick -size "$(cat /tmp/hub.rgba.dims)" -depth 8 RGBA:/tmp/hub.rgba hub.png
```

- `HUB_DESKTOP_NAV` plays navigation, ten steps a second, and real gamepads are not read then. `parse_nav` in `trial.rs`
  has all steps, such as `wait:500`, `type:text`, `device:gamepad` and `mouse:left:X:Y`.
- `HUB_DESKTOP_SNAPSHOT` writes a frame and quits; `HUB_DESKTOP_SNAPSHOT_BOOT` writes the boot screen and goes on.
- `HUB_DESKTOP_SUPERVISOR=processes` starts players without systemd, as in a Flatpak.
- `HUB_DESKTOP_NO_INSTALLS=1` keeps a new data folder from downloading all emulators (ADR-0078), some 500 MB,
  and the browser (ADR-0083), 210 MB, and from asking what a new machine needs (ADR-0099).
  To try that as well, keep the data folder out of `/tmp`, where RPCS3 refuses its firmware.
- `CREDENZA_COMPOSITOR=off` has the desktop show Hub and all players instead of the `hub-compositor` (ADR-0091). Then there are no pictures or videos of
  the screen. By hand: `hub-compositor --windowed --folder /run/user/$UID/try`, and a program with `WAYLAND_DISPLAY=/run/user/$UID/try/player`;
  `cargo run -p hub-recorder --example record -- /run/user/$UID/try/hub <folder> <seconds>` records it.
- `HUB_RECORDER_ENCODER="videoconvert ! openh264enc"` records with that, where no graphics card encodes, as in a virtual machine.
- `CREDENZA_SHADERS=0` has Slint draw the backdrops, to compare them with the shaders.
- For a handoff without RetroArch, put a script called `retroarch` in a folder `retroarch` beside Hub's program, with an
  empty file for the core in `cores` there. For `mpv`, put a script first in `PATH`.
- The first-party programs have variables like these, for which no gamepad is read either:

  | Variable | |
  |---|---|
  | `COMIC_READER_NAV`, `PHOTO_VIEWER_NAV`, `MUSIC_PLAYER_NAV`, `FILE_EXPLORER_NAV` | What to press, such as `right,menu,down,confirm`; also `back`, `key:Left`, `click:X:Y`, `wheel:-1` and `wait:500` |
  | `…_SNAPSHOT` | A file to write the screen to at the end: raw RGBA, with the size in a file beside it. Needs `SLINT_BACKEND=winit-software`, which has no visuals |
  | `…_SIZE` | The size of the window with `--windowed`, such as `1920x1080` |
  | `MUSIC_PLAYER_MINUTE` | How many milliseconds a minute takes for the sleep timer and for visuals that change |
  | `MUSIC_PLAYER_SINK` | A GStreamer element to play to, such as `fakesink sync=true`, to hear nothing |

  The music-player also takes `toggle`, and `down:Left` with `up:Left` to hold a key; the file-explorer `page-up`, `page-down`, `first`, `last`, `erase`,
  `done`, and `shot:FILE` for a snapshot in between.

### The wiki

`wiki/` is the source of the [GitHub wiki](https://github.com/zen8labs/Credenza/wiki), which `.github/workflows/wiki.yml` replaces with it on each push to `main`: what is
edited on the web is lost. A page is one file, its title the name of the file, and other pages are linked by that name without `.md`.

- It is for users: English, tasks first, *Credenza* and never *Hub*, no ADRs, and the labels as they are in `language/en.rs`.
- Pictures are in `wiki/images/`, of free content only, which `Home.md` credits.
- `scripts/check-wiki.py` finds broken links, headings and pictures. A test in `system.rs` compares the table of consoles with the code, and says what it should be.
- `wiki/Making-a-Theme.md` is part of the program too: `credenza theme new` writes what is between its `reference` markers for AI agents.
- A test in `theme/ui.rs` compiles the themes of `wiki/Example-Themes.md`: `##` is a theme, `###` a file of it, followed by its code block.

### In a virtual machine

`scripts/vm` tries Credenza where no trial can touch the machine of whoever works on it: Fedora without a desktop, in QEMU with KVM. Everything of it is in
`target/vm`. It takes `podman`, `qemu`, `xorriso` and some 10 GB.

```sh
scripts/vm/vm.sh ready                       # creates it the first time; "vm.sh" alone says what else there is
scripts/vm/build.sh build --release          # cargo in a container that has the libraries of the machine
scripts/vm/vm.sh install                     # what was built, to ~/credenza there
scripts/vm/test.sh                           # all tests, built in the container and run in the machine; "make vm-test" does it all
scripts/vm/trial.sh direct decorated <file in the machine> 9 record
```

A trial starts Hub at the console, plays the file, and leaves pictures, the log and the video in `target/vm/trials`. `nested` in place of `direct` has a small
compositor stand in for a desktop. `inside/wifi.sh` and `inside/bluetooth.sh` there make networks and radios that only the kernel has, and `inside/devices.py` a gamepad and a mouse. `vm.sh plug 2 1920x1080` and `vm.sh pull 2` do so with the second display, and with the first by `1`. The data folder there is `~/data`, and `scripts/vm/inside/setup.sh` says where the content is.

### Gamepads that are not there

`pad-test` pretends to plug gamepads in, so that the kernel's own drivers take them, presses every button and checks that Hub sees the same (ADR-0107). It needs no
screen, and works at a console, on a desktop and in the virtual machine:

```sh
scripts/vm/build.sh build --release -p hub-input --features pad-test
scripts/vm/vm.sh put target/vm/build/release/pad-test .
scripts/vm/vm.sh run ./pad-test run --yes --all       # or some of those that "pad-test list" shows
scripts/vm/vm.sh run ./pad-test ids --yes 045e        # each in the table of the driver xpad, here those of one maker
scripts/vm/vm.sh run './pad-test hold --yes xbox-360'  # for Hub or a game: presses the words it reads, such as "down south"
```

It is run as the user who plays, and asks for root by itself. On a real machine every program that is open sees these gamepads.

### A real graphics card

`scripts/console.sh prepare` puts what is built in `target/console`, with data of its own, and `scripts/console.sh` starts it at a console of this computer
(ADR-0110). It is for whoever maintains Credenza, not for agents. The display has to be plugged into the card that is to be tried. The logs say what each program has open.

### The image

The image (ADR-0098) has a machine of its own. `make vm` makes both and opens a window with it; step by step:

```sh
packaging/rpm/build.sh                       # target/rpm/repo, which the image is made of and is updated from
packaging/image/build.sh --quick             # target/image/credenza.raw
scripts/vm/image.sh new && scripts/vm/image.sh start && scripts/vm/image.sh wait
scripts/vm/image.sh root journalctl -b       # "image.sh" alone says what else there is
```

There is no graphics card in it, so the processor draws. That tells nothing about speed, except of two trials next to each other, and nothing about drivers.

## 3. Repository layout

| Crate | What it is |
|---|---|
| `hub-traits` | Ports: what the core needs of a platform, and the vocabulary for input |
| `hub-core` | Pure domain: library, consoles, queries, navigation, view state, settings, texts |
| `hub-library` | Scanners and readers of metadata on disk, through the `FileSystem` port |
| `hub-metadata` | Online metadata, through ports; off by default |
| `hub-store` | The database: schema and all SQL |
| `hub-input` | Gamepads (SDL3), and which device is in use |
| `hub-audio` | Sounds of the interface and background music, and the sound of the system: devices, volume, microphones |
| `hub-netmgr` | Networks, Bluetooth and drives, by NetworkManager, BlueZ and UDisks |
| `hub-supervisor` | Starts players and follows them to their end; the only one that starts them |
| `hub-pipe` | Messages between Hub and its own programs |
| `hub-recorder` | Pictures and videos of the screen of Hub (from the `hub-compositor`, GStreamer) |
| `hub-colors` | The colors of a cover, for what is around it or moves with it |
| `hub-picture` | Pictures in the size they are shown at, and how they move: for the `comic-reader` and the `photo-viewer` |
| `hub-shader` | GLSL and OpenGL: backdrops, and the visuals of the `music-player` |
| `hub-compositor` | The program that has the screen of Hub and of all that it opens (ADR-0091). Knows nothing of Hub but `hub-pipe` |
| `hub-players` | A module for each player: launch plan, reports, control, BIOS files |
| `hub-installer` | Installs emulators and gets them BIOS files, on threads of its own |
| `hub-browser` | All about the browser that comes with Hub: finding, installing, updating, opening, removing |
| `hub-display` | Windows, themes, images, and the `.slint` files in `ui/` |
| `hub-desktop` | The binary and host: opens the parts, passes events, decides who has the devices |
| `music-player`, `comic-reader`, `photo-viewer`, `file-explorer` | Programs of their own, which know nothing of `hub-core` |

**A crate needs a reason** (ADR-0044): it keeps a heavy or platform library in one place, it is a program or shared by
several, or the compiler has to enforce the direction of a dependency. Otherwise it is a module.

**Dependencies point toward `hub-core`** (ADR-0013), which depends only on `hub-traits`. `hub-library`, `hub-metadata`,
`hub-store`, `hub-players`, `hub-netmgr` and `hub-display` may use both, and not each other. `hub-input`, `hub-audio` and `hub-supervisor`
need only `hub-traits`; `hub-shader`, `hub-colors`, `hub-picture`, `hub-recorder` and `hub-pipe` nothing of Hub. `hub-display` uses `hub-shader` and `hub-colors`,
`hub-players` uses `hub-pipe`, `hub-installer` uses `hub-players`, and
`hub-browser` uses `hub-installer`. Only `hub-desktop` knows every crate.

## 4. Architecture

Hub is a launcher: it browses a library and hands off to a player, which is always a process of its own.

```
item → settings that count → LaunchPlan (pure) → supervisor starts it → its end → Hub takes the devices back
```

- **Host**: a small state machine, `browsing ⇄ playing`, with background music as a flag of its own. The parts do not call
  each other.
- **Handoff**: Hub lets go of input and sound, and its window stays behind the player with a question that can stop it.
  Only music goes on while browsing or reading; a game or video pauses it.
- **What players say**: mpv over JSON-IPC, Hub's own programs over `hub-pipe`, games nothing.
- **Library**: scanned at every start on one thread, without a cache. Metadata has three layers: the user's, then what is on
  disk, then what services answered. Content folders are never written to, except by the `file-explorer`.
- **Settings of players**: item, then collection, then type; the closest counts.
- **Interface**: one Slint window. The shell is Hub's and fixed; each content type has a theme for its pages, compiled at
  runtime together with the shell against a versioned contract (`ui/contract.slint`). A broken theme falls back to the
  built-in one. See [`wiki/Making-a-Theme.md`](./wiki/Making-a-Theme.md).

## 5. Dependency & version policy

- No direct `wgpu` and no compositor. Slint is pinned to `~1.19`; read its changelog before upgrading.
- Nothing links libmpv or libretro: players are found and started at runtime.
- A new dependency needs a reason. `Cargo.lock` is committed.
- The gamepad database is updated by hand: `gamecontrollerdb.txt` into `crates/hub-input/data/`.
- Versions and checksums of RetroArch, cores and shaders are in `vendor/retroarch/build.sh`.
- Those of the emulators are in `crates/hub-players/src/emulator/known.rs`, and of BIOS files in
  `src/bios/mod.rs` there (ADR-0081). To move on, take the version, address, SHA-256 and size from the release
  (`gh api repos/<owner>/<repository>/releases/latest`), have a new data folder install it, and play a game: the controls,
  how 3D is drawn and leaving with Select and Start are what a new version breaks.

## 6. Testing

Unit tests are next to the code; queries, launch plans and other deterministic logic must have them. Real media and
external programs stay out of git. Nothing in `cargo test` runs the Lua scripts for mpv: try those in mpv itself.

GitHub Actions (`.github/workflows/`) formats, lints, tests and builds the Flatpak for every pull request and commit on
`main`; the Flatpak is among the artifacts of the run for 14 days.

What passes on `main` also becomes the prerelease [`canary`](https://github.com/zen8labs/Credenza/releases/tag/canary), in
place of the one before, with the tag moved to that commit. There is no image of it: its packages would need a list of
their own, as machines update from that of the stable releases.

### Releasing

1. Set the version in `Cargo.toml` (`workspace.package`), have `cargo build` write it to `Cargo.lock`, and add a
   `<release>` to `packaging/flatpak/io.github.magiskboy.Credenza.metainfo.xml`. Commit that to `main`.
2. `git tag v1.2.3 && git push origin v1.2.3`. The same checks run again, and then the release is on GitHub with the
   Flatpak. A tag that is not the version in the source is refused.

The image (ADR-0098) and the packages that it updates itself with (ADR-0103) are only made if the repository has the key
that signs them. This takes, once:

1. A key of its own, kept in a safe place too: a machine only takes updates that are signed with the one that its image was
   made with, so nobody could update any more without it.
   ```sh
   gpg --batch --passphrase '' --quick-generate-key "Credenza packages" ed25519 sign never
   gpg --armor --export-secret-keys "Credenza packages"      # the secret CREDENZA_SIGNING_KEY of the repository
   ```
2. *Settings › Pages › Source: GitHub Actions*, for the list of the packages. Its address is in
   `packaging/rpm/machine/etc/yum.repos.d/credenza.repo`, and machines that are out there look for it there.

*Not tried:* this part of the workflow has never run.

## 7. Architecture Decision Records (ADRs)

What holds today, with later amendments worked in. When a decision changes, change its entry here, name the ADR that
changed it, and add a new number for a new decision. Numbers are never used again, as the code refers to them.

### Superseded

| ADR | What it was | By |
|---|---|---|
| 0001, 0002, 0003, 0010, 0011 | A wgpu compositor that presents everything, with clocks and lifecycles for activities | 0012 |
| 0004, 0005 | libmpv and libretro cores inside Hub | 0012 |
| 0008 | Lua for extensions, WASM later: only proposed, never built | – |
| 0020 | Settings kept in files (its two columns stay) | 0029, 0047 |
| 0034 | The number for the sounds of Hub (`hub-audio`), whose entry was never written | – |
| 0042 | Each player makes its own screenshots | 0064 |

### Foundation

- **0006 — Slint, with skins loaded at runtime** by `slint_interpreter`. Slint presents the window itself.
- **0007 — Organizing content is customizing the interface**: a view is a query, a layout and a theme, all of it data.
- **0009 — English only in source.** The `mindset` skill and the language files are exempt.
- **0012 — A launcher with external players.** *Why:* RetroArch and mpv solve the hard part, with isolation
  for free. *Cost:* nothing of Hub can be drawn into a player. Around one and over it, it can, since the
  `hub-compositor` shows them (ADR-0088, ADR-0091). Without a desktop Hub is the session of the machine too (ADR-0092).
- **0013 — Ports and adapters**: the core knows no platform.
- **0014 — All four types hand off.** Music and comics are first-party programs. Music alone may play in the background.
- **0043 — Released as one Flatpak for Bazzite with GNOME**, with mpv and RetroArch in it. Windows is paused; macOS, SteamOS
  and the Steam Gaming Mode are not supported. GPL-3.0-only. Snes9x, Genesis Plus GX and FBNeo forbid commercial use, so it cannot
  be sold. The Flatpak is for a desktop: without one (ADR-0092), there is an image (ADR-0098).
- **0044 — A host, and crates only for a reason** (section 3). A concrete type for each player, not a common trait.
- **0070 — The product is Credenza, and Hub its name in the code.** What a user sees, types or writes against says
  Credenza; what only developers meet says Hub.

### Library and data

- **0017 — The library is a flat list, scanned at every start.** An item's id is a hash of its type and path, so a moved file loses
  what is kept for it. Links to folders are not followed.
- **0018 — Metadata from disk first, then opt-in services**: libretro, MusicBrainz and Cover Art Archive, TVmaze, TMDB, Comic Vine.
  Each source only fills what is missing. One paced thread per service, answers kept at most 180 days, keys never logged. Artwork
  is interface; what is inside content is not. *Open before a release:* TMDB's logo is owed.
- **0024 — Ratings** are averages with votes and source; for games from RAWG. *Open before a release:* its link and terms.
  Neither RAWG, TMDB nor Comic Vine was tried with a real key.
- **0029 — One data folder with one SQLite database.** One thread has the one connection. Rollback journal, not WAL, for network
  folders. The schema grows by steps; a newer database is refused. A named folder that is missing is an error, as a disk may not
  be mounted.
- **0031 — The user's metadata lies over what was found**, in rows of its own, so nothing overwrites it and any field can be put
  back. Empty is a value. A collection is kept under the name its items give it, whatever it is called. What can be entered about
  one is what files can say (ADR-0086).
- **0049 — Collections can be favorites**, without their items being so. Each tab has a card for its favorites.
- **0057 — Playlists are in the database**, not in files. `.m3u` files are shown and cannot be changed. A track is in one once.
- **0066 — One idea of a collection for all content**: found, automatic, or the user's own, which is picked *or* a filter, never
  both. Collections can be in others as links, without circles. A picked one is gone with the last thing in it.
- **0086 — Files say what a collection is.** An `info.xml` and images in the folder of a console, show, artist, album, series or
  of all movies, or beside a playlist (`wiki/Collections-and-Metadata.md`), count over what its items give it, and under what the user
  enters (ADR-0031). *Why:* a library that is copied brings its look along, and Hub never writes there. Which folder is about
  what follows from what is in it; only movies need the name *Movies* or an `info.xml`. A title from a file is a name like one
  from the user, so layouts, favorites and edits stay with the collection. Consoles and movies are only shown by theirs:
  emulators, BIOS files and buttons keep to the console. Year and publisher are for consoles alone, as the items of any other say
  it. The user's own collections have no folder, and so no files.
- **0087 — What comes with Hub about consoles is files too**, in `crates/hub-library/consoles`, one folder each with an `info.xml`,
  a `cover.jpg` and a `fanart.jpg` as a user could have them (ADR-0086), and beside Hub in the Flatpak. They count over what the games give a
  console, and under the user's files, value by value. *Why:* one format and one reader; the images of whichever game came first said
  nothing about the console, and its texts got in the way of ours. They are our own, drawn from the gamepads of ADR-0065 by
  `cargo run -p hub-desktop --example console-images`: no logos, photos or names of others. A new `System` needs all three, which a
  test checks. The name stays in the code. The descriptions are English, as those of services are.
- **0071 — `Progress` in `hub-core` alone knows how far the user is and what comes next**, for all types. One shelf, *Continue*.
  Starting over is said to the player, as each keeps its own position. Tabs stay as they were left; going back leads to Home,
  and only there out of Hub.

### Interface

- **0016, 0019 — Themes are folders or `.zip` packages**, compiled together with the shell, which has the compiler check
  them. Archives are unpacked with guards against paths that lead out. An edited theme opens a new window in place of the old one.
- **0021 — Themes own the look of their pages**, and can suggest view types. Bundled ones are drawn from scratch, without
  files or logos of others.
- **0022 — A theme for each content type, all in one window**: the compiler sees the files once for each type, in folders that
  exist only for it. A window per theme would flicker.
- **0023 — A boot screen** while themes compile and the library is scanned. The network is never waited for.
- **0025 — Everything works with a gamepad alone**, with a keyboard on the screen. A search is a query. No help texts on the
  screen.
- **0026 — Languages are Rust files**, so the compiler finds missing texts. Nothing stored or compared uses a translated text.
- **0027 — `hub-desktop theme new | check | preview | pack`** make themes, with a guide for AI agents that is partly cut from
  `wiki/Making-a-Theme.md`.
- **0028 — One interface for 1280x720, scaled as a whole** with Slint's scale factor in place of the system's.
- **0032 — Backdrops are drawn by shaders below the Slint scene**, in one pass. Each bundled one also exists as `backdrop.slint` for
  where that is not possible: change both, and compare. Themes cannot bring shaders.
- **0037 — The tabs are Hub's own, of glass**, the same over every theme.
- **0045 — The shell takes nothing from a theme** but a hue for its glass. A theme's `[fields]` marked `configurable` can be changed
  in Settings; the database keeps only what was changed. Contract version 7.
- **0047 — Settings by task** (Interface, Sound, Gamepads, Library), then by content type.
- **0062 — The shell has one palette** (`ui/palette.slint`), real controls, and menus as a sheet over the page. The light block is focus,
  the accent is what is on, red is for deleting and errors. Text is 16 pixels or larger.
- **0068 — Dates, clock and time zone are set in Hub**, and change only what Hub shows.
- **0069 — `credenza` is also a command**, which asks the running Hub over D-Bus, or opens the database if there is none. A new
  setting needs a name in `config.rs`. Keys go in and never come out. See [`wiki/Command-Line.md`](./wiki/Command-Line.md).

- **0077 — A button, a sign and a name mean one thing in all programs of Credenza.** Select opens the menu everywhere, over a video its
  settings, and always when it is let go, as held it is for captures. Start searches in Hub and pauses what plays; X deletes and Start
  is done while text is written. What a button does in Hub it does elsewhere, or nothing. The sign for playing is what pressing does,
  and a bar ends with the time that is left. A setting is called the same in Hub and in its player.
- **0085 — One of several values is chosen from a list at its row**, in the settings and in menus, rather than stepped through, which
  showed only one at a time and applied each on the way. It is a page of its own to the core (`Page::is_choice`), and only drawn over the
  one below. Levels and colors, which show all there is, are still changed with left and right. *Not yet:* the filter panel, the menus
  of our players and the settings over a video, which step.

### Devices

- **0033 — `hub-input`, on SDL3 with the community database**, as `gilrs` does not know many clones. Buttons go by their place. One
  combo at a time, a gamepad first; one with a guessed layout counts from its first press. The user can assign buttons.
- **0107 — `pad-test` tries gamepads without having them**: a program of `hub-input` behind the feature `pad-test`, so that nothing of it is in what users get.
  - *Below the driver, not above:* those with a cable are at a USB port of the kernel's `vhci-hcd`, those of Bluetooth come through `uhid`. What `uinput` makes has no driver, and that is where the first errors were.
  - *It reads with `Input`*, as Hub does while browsing and while a player has the gamepads, and says whether SDL did so by the driver or without it.
  - *Only the part that pretends is root.* As root all else would work too, even where the user may not read a gamepad.
  - *What the gamepads say comes from the source of the drivers*, not from real ones. So it finds what Hub, SDL and the image do wrong, but not what a maker does differently. It says nothing about radios, pairing, batteries or delays.
  - *Every driver that a common gamepad has is there once*, and for `xpad` its whole table, as the numbers decide which mapping Hub takes. `pad-test list` ends with what is not there.
  - *What is expected goes by the place of a button*, also where that is wrong today: then `run` says so and ends with an error, until Hub or a database is corrected.
  - *Not RetroArch:* `hub-input` knows no players. `pad-test hold` is for trying them by hand.
- **0046 — One device for all sound.** Players are told by `PIPEWIRE_NODE` and `PULSE_SINK`, the `music-player` by `hub-pipe`. What there is to choose from is ADR-0094.
- **0064 — `hub-recorder` takes in the whole screen**, whatever is on it: first through the ScreenCast portal, now from the `hub-compositor` (ADR-0091). Select with West is a picture,
  with North a video, which only the graphics card encodes. The files are all there is; the tab *Captures* lists them.

### Handoff

- **0015, 0035 — `hub-supervisor` follows the whole process tree**: a transient systemd unit, or else a process group. Stopping asks,
  and kills after 10 seconds. Players end with Hub (ADR-0104). A player that is a
  Flatpak itself cannot be stopped.
- **0072 — In a Flatpak, what comes with Hub runs in the sandbox, and programs of the system outside**, by the user's systemd.
  `LaunchPlan::of_system` says which; nothing is guessed from a path. The sandbox so no longer protects the system from Hub.
- **0073 — Select and Start, pressed twice within three seconds, end an emulator.** PCSX2
  starts with `-nogui`. An emulator that is ended while a game saves may lose that. Changed by ADR-0080.
- **0080 — Hub itself hears Select and Start, pressed twice, for whatever has the screen**, also a player of its own. It asks the
  player to exit as stopping always does (ADR-0035, ADR-0075), so mpv keeps its position and RetroArch saves a state, and kills it
  when it does not: 10 seconds later, 13 for Hub's own programs. *Why:* the player saw to it before, so there was no way out of one that
  hung. Once is not enough, as games use both buttons. RetroArch still hears them as well; both asking does no harm.
- **0084 — The overlay is a window of Hub's own over the player**, with the browser and the music, for all four types. It takes back
  the "no overlay" of ADR-0012. *Why no library in the player,* as Steam has: every graphics API and emulator would need its own, and
  invariant 1 forbids it. The desktop stacks the windows.
  - *The player is set aside,* as it hears the gamepad as well: a game is held (`SIGSTOP`, or the freezer of systemd), mpv pauses and
    turns deaf in its script, and Hub's own programs are told `aside`. Music goes on.
  - *It covers the whole screen.* GNOME offers to kill a held window that the mouse is over. A click beside the overlay closes it.
  - *Shift+Tab is heard by the desktop,* through the portal for global shortcuts, which asks the user once. It is taken from all other
    programs meanwhile, so only while something is played. In the overlay the keyboard works beside a gamepad, unlike ADR-0033.
  - *Cost:* an online game that is held loses its connection, and a game may see a button that is held when it goes on. Tried on GNOME
    only.
- **0088 — The `hub-compositor` shows games**, those of RetroArch and of the emulators that Hub installs. It is a small Wayland compositor on
  [smithay](https://github.com/Smithay/smithay), a program of its own in one window of the desktop, and starts the emulator. *Why:* each emulator
  fills the screen in its own way, and Hub could show nothing beside one. Now Hub says which part of the screen a game has, and
  has the rest for itself. It changes ADR-0012 and the overlay of ADR-0084 for games. Nothing is put into an emulator, which finds a screen as large as its part
  and hands over its finished frames in the memory of the graphics card, as to any desktop. Gamepads never come by there.
  - *Which part* a game has, and what is around it, is ADR-0090.
  - *What is around a game* is `hub-desktop surround`, a program that shows that and the overlay as windows of the compositor, because one
    program can only have windows in one Wayland display. Its display is another one than that of the player, so nobody has to guess whose a window is.
  - *A held game* stands still while the compositor goes on, so GNOME does not find that it does not respond. The compositor hears Shift+Tab itself, without the portal.
  - *A frame is drawn as soon as it comes.* Players are answered only when the desktop wants the next one; one that fell a frame behind catches up (`pace.rs`).
  - *If it ends before the game is seen*, the game starts without it, once. `CREDENZA_COMPOSITOR=off` always does so.
  - *A window of another size* than its part of the screen is scaled to fit, smoothly and in its shape; a dialog keeps its size unless it is too large.
    Bars that an emulator draws beside a picture in 4:3 are in its frame, and stay.
  - *The mouse is held* for a program that asks for it, as shooters do, until something of Hub or of the desktop is in front (`lock.rs`). Smithay's window only says
    where the pointer is, so how far the mouse moved is heard from the desktop by the same connection (`mouse.rs`).
  - *Not there:* X11. Filters came with ADR-0109, variable refresh rates with ADR-0111, and HDR, only without a desktop, with ADR-0112.
- **0089 — The `hub-compositor` shows programs of the system too**: games for the PC, emulators that the user added, and any emulator that is opened by itself.
  None of them has a title bar any more, as the compositor draws none and asks programs to draw none. It replaces gamescope, an unofficial build of 43 MB
  that knew nothing of places on the screen and pictures. *How:* they run outside of the sandbox of a Flatpak, where the compositor cannot, as it needs the libraries in there.
  So it is started first, without a program and with a socket that both sides find (`$XDG_RUNTIME_DIR/app/<id>/`), and Hub starts the program once it listens. Hub follows
  the program itself: how it ended, a launcher that ends before its game, and holding it are the same as for everything else.
  - *A program that only knows X11* never comes to the compositor, whose window only opens with the first frame. The desktop shows it, with its title bar if it has one, and the overlay
    is a window of the desktop. SDL, Qt and GTK are asked to take Wayland where they can. *Why no X11 yet:* Xwayland is a second way for everything, from windows to the clipboard.
    Until then nothing has such a game fill the screen. `{width}` and `{height}` stay for the emulators of the user.
  - *If it ends within five seconds and was never seen*, it starts without the compositor, once.
  - *The gamescope that Hub installed before* is removed at the next start. The games stay.
- **0090 — Content is shown on the full screen or decorated** (`Mode` in `hub-core`). Decorated, it has a part of the screen, and Hub designs the rest for
  what it is. Full screen is what counts if nothing is set. *Display* sets it for a type, a console or collection, or an item; the overlay changes it at once,
  for that item. It takes the place of *Place on screen* from ADR-0088, whose values are still read.
  - *Games are told apart by what they were played on* (`decor.rs` in `hub-core`), and not by the shape of their picture. For a console: a television, with the cover, the title and its gamepad
    beside it (ADR-0113), and the buttons that are pressed. For the PC: the title below it. For a handheld: the handheld itself, as large as the screen, with the game on its screen.
  - *The handhelds are drawn anew* (`Handheld` in `hub-core`), as those of ADR-0065 have small screens. They have the colors of the real ones, and no name or logo of a maker.
  - *A game has the shape of its console*, or the one the user chose, so that there are no bars beside it.
  - *All is laid out on a sheet of 16:9*, as large as it can be in the middle of the screen, so that the game is where the drawing around it has room for it.
  - *Buttons are read, not taken:* the gamepad stays open for reading while a player has it, as for the overlay. They are shown by what the user assigned (ADR-0051).
    A keyboard is not shown, as Hub does not hear that while a game runs.
  - *Our own programs draw it themselves*, in their window, and are told by `hub-pipe`. The compositor is for programs that know nothing of Hub.
    Beside a comic are those before and after it in its folder. Music is a record that turns while it plays, with the lyrics beside it; the list
    takes the place of the record. What is around has the color of the cover.
  - *A decorated video has its own colors around it*, with its title, how much is left and the next episodes. The compositor makes 16x9 fields of color of
    each frame and spreads them over the screen (`glow.rs`). mpv leaves out the black borders of a wide movie there.
  - *A video on the full screen* was shown by the desktop, which has HDR, until ADR-0091. *Measured* in the compositor with 4K at 60 frames a second:
    no frame is lost while it plays, with the colors around it or without.
  - *What changes around a game is drawn with the next frame of it.* By itself it would take the place of that frame, and the game would be seen later.
- **0091 — One `hub-compositor` has the whole screen of Hub, for as long as that runs, and Hub records the screen from it.** Hub's own window, players, what is around
  them and the overlay are all windows in it. It changes ADR-0088 and ADR-0089, where each game had one of its own, and ADR-0064. *Why:* Hub shows all that is on its screen, so capturing that is
  up to Hub too. The ScreenCast portal asked the user, did not exist on every desktop, and recorded what others had over a game. A compositor for Hub around one for each game was
  tried: both waited for the next frame by themselves, and up to one frame in ten was lost.
  - *Four layers* (`Layer` in `hub-pipe`), each with a Wayland display in one folder: `hub`, `around`, `player` and `over`. Hub starts everything, with the display it is to come to
    (`own_screen.rs`), and the compositor nothing. `hub-desktop surround` is there from the start, so that no game waits for it.
  - *Hub is behind what is played* and not drawn meanwhile. Between two windows of a player, and until Hub is back, the last frame stays.
  - *Recording* is the Wayland protocol `ext-image-copy-capture`, which only the display `hub` offers: no player can see the screen. What is drawn for the desktop is drawn once more
    into memory of the graphics card and read a frame later, so no program waits for it. Encoding is in Hub. *Measured* at 1080p60: every frame of a numbered clip is in the
    video, and a game loses none, recorded or not.
  - *No permission is asked*, neither for that nor for Shift+Tab.
  - *If the compositor cannot start*, neither does Hub (ADR-0104). If a player ends within five seconds and was never seen, the desktop gets to show it, once.
  - *Cost:* videos have no HDR any more, on the full screen either (without a desktop they have it again since ADR-0112). Programs that only know X11 are still shown by the desktop: without
    the overlay, and not in a recording. `credenza` cannot bring a Hub that runs to the front. Input methods of the desktop, and its clipboard, do not reach what is
    inside, which counts for searching and the browser. The layout of the keyboard is set in Hub (ADR-0093).
- **0109 — The `hub-compositor` has filters for games and videos**: `crt`, `curved-crt`, `lcd` and `sharp` (`filter.rs`), one setting for whatever plays. *Why there:* only RetroArch had any, and the
  compositor has the finished frames of all players. They are ours: presets of slang or ReShade would be a lot more to choose from, but take a compiler and each has a license of its own.
  - *The pixels of the console are found again.* Emulators hand over an enlarged picture, so it is drawn into a texture with as many pixels as the console had (`System::pixels`), and the filter
    works on that. Where nobody knows the number, a tube has as many lines as can be seen, 270 at most, and there is no `lcd` or `sharp`.
    A line that gets less than 3 pixels of the screen is not drawn as one: then only the mask is left, as for 480 lines on 1080.
  - *Hub says which shape the picture has*, so that what is black beside it is no part of the tube. The player keeps its part of the screen: a game that is held under the overlay would not draw for another one.
  - *One choice for games* (`Shader` in `hub-core`): a filter of Hub, or a preset of RetroArch. So there are never two at once. With a filter, RetroArch shows a console for the television in 4:3, without
    smoothing and whole numbers, as the pixels are counted by that. Over a preset the overlay has no *Filter*, and for a console that was
    started without a filter it has no `lcd` and `sharp`, as its picture is not in 4:3 yet.
  - *In the same frame*, before what is around and over the player. The glow is made of the picture without it, and a recording has it.
  - *The pointer* is where it is seen: what bends the picture bends the place that the player is told, too.
  - *Measured* with the ignored test `how_long_filters_take`, the median for a frame with and without: at 4K on an Intel UHD 5.6 ms for `crt` and 3.3 for none, on 1080 lines 1.5 and 1.4;
    on a Quadro T2000 at 4K 0.8 and 0.5. Most of it was saved by working in the pixels of the console rather than those of the screen (15 ms before).
  - *Cost:* mpv draws subtitles and its controls into the picture, so these are seen through the filter. Comics and music have none, as our programs draw what is around in the same window.
  - *Not there:* how strong a filter is; one that is chosen by the console; games that change their resolution while they run, or that turn the screen; X11.
- **0092 — Without a desktop, the `hub-compositor` has the screen itself** ([`wiki/Running-Without-a-Desktop.md`](./wiki/Running-Without-a-Desktop.md)). Hub looks for a display, and if there is none, neither
  Wayland nor X11, it starts the compositor with `--direct`. *Why:* a machine for the living room needs no desktop below Credenza, and the compositor had all of its screen already.
  - *One seam:* `Backend` in the `hub-compositor` is a window or the screen itself (`direct.rs`). Layers, regions, the overlay, recording and the pace know nothing of which it is. libseat gives it the card and
    the devices, also in a unit of systemd; it draws with OpenGL into GBM and flips pages. `DrmOutputManager` of smithay does more, for several displays, which there are not.
  - *One display:* the one that is plugged in from outside before the one that is built in, with the mode it prefers, unless something else is chosen (ADR-0096). Without any, everything goes on at 60 Hz and shows once there is one.
  - *The pointer* is drawn by the compositor, as nobody else does. *Ctrl+Alt+F1 to F12* go to other consoles; meanwhile nothing is drawn or heard, and what is played goes on.
  - *If it cannot start*, Hub says so on the console, and ends.
  - *Drawing by the processor:* the compositor says whether it has to (`listens`), and only then Hub allows mpv to do so. mpv would turn to X11 otherwise, and end.
    It is told to draw quickly rather than finely then (`--profile=fast`): as it draws usually, it left out about half of the pictures of a film of 1920×1080 on four cores.
  - *A feature of the crate*, `direct`, which the Flatpak leaves out: its runtime has neither libseat nor libinput.
  - *Tried* in a virtual machine only, drawn by the processor: all four kinds of content, full screen and decorated, recorded and not; the overlay; twenty changes of the console during a game; a program that keeps
    the mouse; no display, at the start and during a game; `kill -9` of Hub, the compositor and a player. *Measured* against a window in the same machine: frames wait as long, and none are lost, but for one or two of 150 in some runs of a decorated video.
  - *Not tried:* any real graphics card, display, gamepad or notebook.
  - *Cost:* a program that draws by the processor and starts its next frame only when it is told to, as our windows do, shows every second or third frame if one takes longer than the display does: the visuals of the
    `music-player` had 25 to 38 frames a second here, and 53 in a window. Telling it earlier made up for that, and had a decorated game wait twice as long, so it is not done.
- **0093 — Keyboard, mouse and gamepads are set up in Hub**, in *Settings › Input*. *Why:* the `hub-compositor` gives everything inside its keyboard, on a desktop too, so what the
  desktop has set up does not reach it; and without a desktop there is nobody else for the mouse.
  - *The keyboard:* a layout from the list of the system (`evdev.xml`), or `system`, which asks `org.freedesktop.locale1`; how soon and how often a key repeats. One layout at a time, and no key to change it. No input methods.
  - *The mouse* is only there without a desktop: speed, acceleration, scrolling and which hand, for each mouse and touchpad alike, also those plugged in later. libinput does all but how far it scrolls,
    which is the compositor's. Its slowest is not used, as the pointer stands still with that.
  - *They count at once* for Hub, players, the overlay and the browser: Hub says them to the compositor (`keyboard`, `mouse` in [`hub-pipe/README.md`](./crates/hub-pipe/README.md)) at the start and whenever they change.
  - *Gamepads:* a dead zone for each model, and how strong they vibrate. RetroArch reads gamepads by itself and is told with each launch. It has one dead zone for all, so it gets the largest of those that are
    connected. `input_rumble_gain` gets half of what is chosen: RetroArch hands SDL twice the strength it knows, and all from half on was the same. Hub itself only hears a stick that is pushed more than 60 %, and needs no dead zone.
  - *Not told:* other emulators, of which Hub writes only the first configuration and the keys, and games for the PC. A console without sticks gets the left stick as directions, where the dead zone does nothing.
  - *Tried* in a virtual machine: American, French and German layouts in the search, a program that is played and the browser, over a game too; two mice, one plugged in later; a gamepad whose stick
    drifts by 15 %, which a core got as 14 % without a dead zone and as nothing with one; vibration as that gamepad got it. *Not tried:* any real mouse, touchpad or gamepad, and so the charge of a battery.
- **0094 — Hub sees to the sound of the system**, in *Settings › Sound*: everything that sound can come out of, volume, mute, and microphones. It changes ADR-0046, where the `music-player` was asked for the devices.
  *Why:* PipeWire has devices only for how each card is set up now. A television on HDMI often needs another profile, and so was not to be seen; and without a desktop nobody else sees to any of it.
  - *What is chosen is a place*, a port of a card, and not a device: Hub sets up the card and the port for it, and shows only ports where something is plugged in or may be. A profile that also has a microphone comes first.
    It is named after the television or the headphones, if those say what they are.
  - *`libpulse`*, and not PipeWire itself: a Flatpak only gets the socket of PulseAudio. On a thread of its own; after each change everything is asked for again, which is little, so that nothing is missed.
  - *Without a desktop* what is chosen becomes the usual device of the system, and nobody is told anything. It is made that again when it is plugged in again, and at the start; plugging in something else is heard meanwhile.
  - *On a desktop* the usual device stays as it is. Players are told as before, and what Hub and its players have playing is moved, a recording too. When the device is back, that goes back to it, but no card is set up
    in another way for that. The microphone is up to the desktop.
  - *In a Flatpak* PipeWire lets nobody change a volume, a profile, or what others play. So there are only the devices to choose from that are there already, for what is opened from then on.
  - *The system keeps* volume, mute and the microphone. Hub has them in no database, and does not export them.
  - *Hub itself* always opens the device that it is told, never "the usual one" of SDL, which stays with a device that is gone if the profile of its card changes.
  - *Left out:* keys for the volume on keyboards, as there are no new keys; microphones of Bluetooth headphones, which need another profile with bad sound.
  - *Music pauses* when what it plays on is pulled out. That is WirePlumber (`linking.pause-playback`), which asks players for it over MPRIS.
  - *Tried* in a virtual machine with two cards, one on USB: chosen, pulled out and plugged in again during a game, a video and music, in a window and without a desktop, full screen and decorated, with recordings
    that have the sound of each device; thirty changes one after the other between three places, of which two are profiles of one card; kept after a restart. *Not tried:* HDMI, Bluetooth and a real microphone. For HDMI there is a
    test with what a real notebook says about its cards.
- **0095 — Hub connects the machine**, in *Settings › Network* and *Settings › Bluetooth*: Wi-Fi with its networks, an address of one's own, pairing. The crate `hub-netmgr` asks NetworkManager and BlueZ for it.
  *Why:* without a desktop nobody else does, and a gamepad has to be paired before it can be used.
  - *They do the work*, and keep networks, passwords and what is paired. Hub stores none of it and does not export it; a password is a `Secret`, which no log has. Where one of them is not there, its page is not either.
    After each change everything is asked for again, as for sound (ADR-0094).
  - *One crate* for both, as both are D-Bus services that find, list, connect and forget. No port in `hub-traits`, as there is only one way.
  - *A network is kept for the user who joins it* (`connection.permissions`), which an active session may do without the password of an administrator. It is only kept once it is connected (`volatile` until then), so a wrong
    password leaves nothing behind. Those of a company (802.1X) are shown and cannot be chosen.
  - *An address of one's own* is tried: the gateway has to answer within some seconds, or else what was there before is put back. The checkpoints of NetworkManager would do that, but need an administrator.
  - *A page to sign in on* is opened in the browser of Hub (ADR-0083), if NetworkManager says that there is one. It is asked once for each time, and not while something is played.
  - *Networks and devices are looked for only while their page is open*, as that slows down what is connected.
  - *Pairing* is answered by an agent of our own, for what is paired from here alone. It says who it is before each pairing: a BlueZ that was started again in between would otherwise pair without comparing codes. A device that
    does not answer for 30 seconds is given up, for which BlueZ sometimes has no end. What is paired is trusted, and so connects by itself.
  - *Bluetooth is turned off with the switch of the kernel* (`/dev/rfkill`), as desktops do, or else nobody could turn on again what they turned off.
  - *Every character of a password has to be on the keyboard on the screen*, so it got a third layer, for symbols.
  - *In a Flatpak* both work the same with `--system-talk-name`.
  - *Left out:* VPN, a hotspot, proxies, IPv6 by hand, a cable by hand, and sending files.
  - *Tried* in a virtual machine, where the radios are the kernel's (`mac80211_hwsim`, `hci_vhci`): open networks, WPA2, WPA3, hidden ones, wrong passwords, a network that goes away, a cable that is pulled out, wrong addresses, signing in; pairing without
    a code, with one to compare and one to type, saying no, a device that is gone, BlueZ ending in between; WPA3 and pairing with a virtual gamepad only; the crate alone in the sandbox of a Flatpak. *Not tried:* any real
    radio, network or device.
- **0096 — What to show on is chosen in Hub**, in *Settings › Display*: the display, its resolution and its refresh rate. On a desktop only which display Hub fills, and only if there are several.
  *Why:* without a desktop nobody else can, and a television often prefers a mode that is not the best one for games. One display shows; the others are off.
  - *The `hub-compositor` decides*, as displays come and go while Hub is busy or gone. Hub tells it everything that was chosen (`display` in [`hub-pipe/README.md`](./crates/hub-pipe/README.md)), before its first picture, so that a display is
    lit once. Nothing is said for half a second: it does as if nothing was chosen. `displays.rs` has the order as a pure function, `Wanted::attempts`.
  - *The order:* the one that is chosen, then those plugged in from outside, then the one that is built in; each with the mode chosen for it if it has that, and else with what it prefers. What the card refuses is passed over.
    A rate counts as the one chosen if it is within half a hertz. Interlaced modes are left out. Plugging in another one does not disturb the one that shows, if that is still the first in this order.
  - *Known by its EDID:* maker, model and serial number. Many have no number, and two of the same kind are then told apart by where they are plugged in. So such a one is another display in another socket.
    On a desktop it is only known by its socket, as Wayland says no more; that is why what is chosen there is not the same choice as without one.
  - *Trying it out:* whatever is chosen in the page is on trial for 15 seconds, and goes back unless it is kept. The compositor counts, so it does also if Hub hangs. What is set by the command line counts at once.
  - *Without any display* everything goes on, and Hub keeps what it knew, so that the page is still there afterwards.
  - *Recording ends* when the picture gets another size, and the video is complete. It goes on over a change of the display alone. An encoder takes one size, and nobody asked for a second video.
  - *What the desktop has is asked over a connection of its own* (`desktop.rs`). Over that of the window, winit took our displays for its own when that moved to another one, and the compositor broke.
  - *The overlay takes its size from the screen that there is*, not from the one at the start. What is around a player is drawn once more after a change: where the processor draws, Mesa has the old size for one frame.
  - *mpv clears its borders* with a color that is see-through (`background-color`). With `border-background=none` it left there what was in the memory, once its window had another size.
  - *Left out:* something else on a second display, the same on two, turning the picture, scaling (the size of the interface does that), and HDR, which came with ADR-0112. A variable refresh rate came with ADR-0111.
    Only the displays of the first graphics card are used, so not those that a notebook has on its second one.
  - *Tried* in a virtual machine with two displays, plugged in and out by QEMU as a cable would be: going from one to the other, to none and back with a game and a film, in full screen and decorated; a start without any; twenty times in a row during a game; a decorated game that was recorded while the resolution changed; from 720 to 2160
    lines and back under an open overlay, a comic and the `music-player`; choosing while Hub was stopped, and while another console showed; on a desktop with `mutter`, which is that of GNOME. *Measured* before and after: half of the frames wait as long, to within a millisecond, and none was lost.
    `labwc`, another desktop, does not move a window that fills a display already. *Not tried:* any real display, so neither a serial number (only in tests) nor a mode that is refused, nor a television that is slow to wake up.
- **0111 — A display waits for the frames of games and videos, if the user wants that** (`Direct::vary`, `Wishes::varies`): a variable refresh rate, as FreeSync, G-Sync Compatible and HDMI VRR are called together. It is off at
  first and chosen for each display, with *Variable refresh rate* or `display.variable`. The row is only there if the display can do it. *Why off:* some displays flicker with it, and that cannot be known before.
  - *Only while a game or a video plays*, from its first frame to its end. Hub itself draws whenever something moves, which is what makes displays flicker, and so the setting can always be reached to turn it off. The overlay
    changes nothing, as some displays go dark for a moment with each change.
  - *Turning it on is on trial* for 15 seconds like any choice (ADR-0096), and Hub itself is shown with it meanwhile. Turning it off is not asked about.
  - *RetroArch keeps the pace of the console itself then* (`vrr_runloop_enable`). Otherwise it runs with the display, which would have no pace of its own any more.
  - *What moves around the player waits for its next frame*, 50 ms at most from the first change on (`go_along`). Before, each change had a timer of its own, and a late one drew between two frames of the game.
  - *If the card refuses*, it goes on at the fixed rate, and the log says so.
  - *Below the lowest rate of the display*, the driver and the display repeat frames. Hub does nothing about it unless a trial shows that it has to.
  - *On a desktop* nothing of this is there: the desktop decides.
  - *The log tells how long frames were seen*, as the display says: half of them, and the shortest and longest hundredth. That is how to find out whether it helps.
  - *Tried* in a virtual machine, whose display cannot do it: a game and a film wait as long as before this change, in full screen and decorated, the row is not there, and a game goes on after displays were plugged in and
    out and another console showed. RetroArch keeping the pace itself had 59 frames a second on a display with 75 Hz, and none was lost.
  - *Not tried:* any display that can do it. None was at hand, and the cards of virtual machines cannot. So it is not known whether it works with a real card, nor what a film with 24 frames a second does.
- **0112 — Without a desktop, films with HDR are shown so, if the user wants that** (`color.rs`, `hdr.rs`, `Direct::set_hdr`): HDR10, which is PQ with BT.2020. It is off at first and chosen for each display, with *HDR* or `display.hdr`,
  and on trial for 15 seconds as in ADR-0111. The row is only there if the display says that it can (EDID, CTA-861) and the card has `HDR_OUTPUT_METADATA` and `Colorspace`. It takes back a part of what ADR-0091 cost.
  - *Only while a player shows a picture with HDR.* All else has usual colors, which look best on a display that is as usual, and Hub was not made for anything else. *Cost:* the display goes dark for a moment
    at the start and the end of a film, and what it plays meanwhile is not seen. An open overlay changes nothing.
  - *A player says what its colors mean* with the protocol `color-management`, version 1, which smithay does not have. Only players find it. Two ways to write colors are taken: the usual one, and PQ with BT.2020. A player is told
    which is best now, and how bright the display gets, so that it adapts a film to that itself.
  - *The frames of a film go to the display as they are*, with 10 bits. What is behind and over them is drawn as always, into one texture for each of the two, and written as HDR once (`to_hdr.frag`). White is at 203 nits
    then, by ITU-R BT.2408, and there is no setting for it. What is see-through is mixed as PQ, which is a little different from what it is without HDR.
  - *Recordings, pictures of the screen and the colors around a film are never HDR*: they have it made usual (`to_usual.frag`), as has the screen itself for the moments in which a player and the display do not agree.
  - *With a filter there is no HDR*, as filters are for usual colors. The player is told so, and adapts the film.
  - *mpv would write usual films as HDR too*, and the display would change for nothing. `colors.lua` has it do that only for films with PQ or HLG.
  - *The display is put back* to usual colors at the end, before another console, and at each start, should a program have left it otherwise. smithay leaves these properties of the kernel as they are, so they are set
    apart from its frames, while the display is dark anyway. If the card refuses, the film goes on with usual colors, and the log says so.
  - *Values that make no sense* in what a player says of a film are not looked at, though the protocol has it be ended for them, as the driver of NVIDIA is said to pass on such ones.
  - *On a desktop* there is none: the window of the compositor has the usual colors, and mpv is told so. *Emulated games* have none either. A program of the system that writes HDR to Wayland by itself has it.
  - *`HUB_COMPOSITOR_PRETEND_HDR`* has any display be taken for one with HDR, for trials where none is. It looks too pale then.
  - *Vulkan is needed:* with OpenGL, mpv writes no HDR, and adapts the film as before.
  - *Tried* with a clip of known brightness, from 0 to 1000 nits, and a display that is only pretended to have HDR. mpv 0.41 through the drivers of Intel and NVIDIA (595): each step came out as the standard has it. In a virtual machine without a
    desktop: the setting, its trial running out and being kept; a film with HDR in full screen and decorated, with the overlay, with a recording, and with another console in between; usual films and those mixed with others in a playlist;
    a filter. What is behind a film is written as HDR only when it changes: done for each frame, it had half of the frames wait 25 ms instead of 13 where the processor draws. Now that is as long as without HDR. Games and films without HDR wait as long as before.
  - *Not tried:* any display with HDR. None was at hand, and the cards of virtual machines cannot. So neither what the kernel is told, nor 10 bits, nor how a television takes the change was ever seen, and nor was a real film.
- **0113 — A decorated game for a console is on a television that stands on a shelf**, with its box beside it and the gamepad of the console before that. It changes how ADR-0090 looks, and not what is shown.
  *Why:* a cover and a flat drawing on one color looked unfinished. The maintainer chose it from drawings of several, one of them without a television.
  - *Two televisions* (`decor.rs` in `hub-core`): a flat one for what is 16:10 or wider, as on newer consoles or by *Aspect ratio*, and one with a tube for all else. Each is drawn around the place of the game
    (`television.slint`), so it has its shape. A game in 4:3 is a little smaller than before, 540 lines of the sheet and not 600, and one in 16:9 larger, 513 and not 450.
  - *The game shines on the wall and the shelf*, with the glow that videos have. That has two strengths now (`Light` in `hub-pipe`): `soft`, on which white text can be read, and `bright`, for games, where Hub makes it
    darker below its text. The game is spread a little beyond the screen for it, as old games leave their edges black. A game for the PC still has the color of its cover around it.
  - *Gamepads and handhelds look like things* (`Device` in `hub-core`): the drawings of ADR-0065 and ADR-0090 with the colors of the real ones, light from above and a shadow. Their files say which parts have which
    light, by a class. There is no name or logo of a maker. *Settings › Controls* and the covers of consoles stay as they were.
  - *A pressed button shines* in its own color, or in amber where a dark one on something light would not be seen.
  - *Nothing moves by itself*, so nothing is drawn but with the frames of the game, as before.
  - *Tried* in the virtual machine, without a desktop and in one, at 720 and 1080 lines: NES, Super Nintendo, Vectrex, Game Boy and Game Boy Advance, with buttons held, without a cover, with a long title, and going to the full screen
    and back by the overlay. Every gamepad was looked at as a picture. *Not tried:* the other consoles while they play, and a graphics card, as the machine draws by the processor.
- **0097 — Without a desktop, Hub restarts the computer and turns it off**, and leaves the console as it was. The question whether to leave Credenza has two more answers there, *Restart computer* and *Turn off computer*.
  *Why:* somebody with a gamepad has no other way, and a desktop has buttons of its own for it. No page and no key of their own, and no suspending.
  - *logind does it* (`power.rs`). The answers are only there if it says at the start that this user may do both without a password (`CanPowerOff`, `CanReboot`), as nobody would ask for one.
  - *Asked first, and ended then:* Hub takes a lock that delays it (`Inhibit`, `delay`), asks logind, and only if that agrees ends what is played, writes `hub.db` and goes. The lock ends with the process, and logind goes on.
    If it does not agree, as while another program is against it, nothing has ended, and Hub says why. The other way around, it would be gone by then.
  - *The log goes to the journal* while Hub has the screen (`console.rs`): the console kept all lines, and showed them once it was back. So does what libraries write. Only if both outputs are a console; whoever sends them to a file gets them there.
    What Hub has to say at the end, such as why it could not start, is still on the console.
  - *The console comes back by itself*, with its resolution and its keyboard, also after `kill -9`. smithay logs `Failed to restore previous state` each time, which changes nothing about that. Why the kernel refuses it was not looked into.
  - *A desktop that is gone* ends the compositor, and so what is played. winit only logs that it lost the desktop, and a film went on unheeded, with its sound. The connection that asks for the displays (ADR-0096) notices.
  - *Tried* in a virtual machine only: turning off with music in the background and after a film, which went on where it was left; restarting; the chosen display and sound output being there afterwards; a program that is against it; the button of the machine during a game, which logind
    sees to without Hub and which the game was saved at; `kill -9` of Hub, of the compositor and of all at once during a game; leaving with another resolution; twenty times starting and leaving; and all of it in one go: Wi-Fi with a password, the
    second display, a USB sound card, pairing, a game in full screen and decorated, off. Under a desktop: that the two answers are not there, and the desktop ending or being killed during a film and a game. *Not tried:* any real machine, and other people who are logged in.
- **0098 — A machine without a desktop is written to a drive as one image** ([`wiki/Bootable-Image.md`](./wiki/Bootable-Image.md), `packaging/image`): Fedora with just what Hub needs, and Hub. No installer: whoever writes it chooses the drive.
  *Why:* a package would leave the drivers, the login, the sound and the start to the user. *Why not bootc,* which goes back to an earlier system by itself: its smallest image is 1058 MB without graphics, sound or mpv, and as `/usr` is read-only, what is installed later is lost.
  - *Made by mkosi* in a container. `mkosi.conf` has one list of packages, each there for a reason, without what they only recommend and without documentation. `build.sh` refuses more than 1200 MB.
    Some 170 MB on the drive are there only because packages of Fedora ask for them (GTK for GStreamer, Python for mpv, a voice for ffmpeg). Taking them out would mean own builds of those, with their security updates.
  - *Starting:* UEFI only. shim, which Microsoft signed, then grub and the kernel, which Fedora signed, so that Secure Boot can stay on; Fedora has no signed systemd-boot. Only shim and grub are on the EFI partition, where an update brings them (ADR-0103).
    The kernels are in btrfs with everything else, so that a snapshot has them too. `kernel-install` writes an entry for each, and grub shows them when F4 is pressed.
  - *Three subvolumes*, `root`, `var` and `home`: going back to an earlier system leaves what the user and the machine have (ADR-0103). The root partition takes the rest of the drive at the first start (`systemd-repart`).
  - *The user `credenza` is logged in at the first console*, by getty and not by a service, so that there is a session as after any login, and a command line once Hub is left. When Hub ends, for whatever reason, the command line stays (ADR-0104).
    Neither that user nor `root` has a password, so neither can be logged in to; Hub is never `root`. What it asks for, such as Wi-Fi or turning off, everybody at the screen may do as Fedora has it. No service listens to the network.
  - *It calls itself Credenza*, as whoever changes Fedora may not call it that: `generic-release` takes the place of `fedora-release`, with an `os-release` of our own, and the firmware shows the name too.
    Only the folder `EFI/fedora` is still there, as the signed grub looks for its configuration in it.
  - *All firmware for Wi-Fi, Bluetooth, sound, Intel and AMD is there*, as nothing can be downloaded without Wi-Fi. NVIDIA has none: the picture of the computer stays, and the processor draws, until its driver is installed (ADR-0110).
    `kernel-modules-extra` is there for `xpad`, the driver of gamepads of the Xbox with a cable and of all that are like them, which Fedora keeps out of `kernel-modules`. *Tried* with the driver itself, on USB
    gamepads that only the kernel had (`vhci-hcd`), of Microsoft and of another maker: in Hub, and the first in a game. *Not tried:* a real one.
  - *Trying it:* `scripts/vm/image.sh` starts it as a computer would. It has no way in, so systemd is handed a shell by the firmware of QEMU (`systemd.extra-unit`), and nothing in the image is made for trials.
  - *Tried* in a virtual machine only: from NVMe, SATA and USB, on 16 and 64 GB, with Secure Boot; all four kinds of content, full screen and decorated; the five emulators of ADR-0078 and the browser, without X11. *Not tried:* any real machine, so no firmware, Wi-Fi or graphics card.
- **0099 — At the first start of a machine that is Hub, one sheet has what can be set up**: keyboard, network, time zone, display, sound, each with how it is now. They are the pages of *Settings*, shown as a menu.
  *Why not one page after the other:* that is as many steps for everybody as for those who need all of them. Here the last row, or going back, is enough. A desktop has asked all of it before.
  - A setting that this machine cannot have is not there, and neither is the language while there is only one.
  - *What Hub installs by itself* (ADR-0078, ADR-0083) is tried again as soon as there is a network, and not only at the next start: with Wi-Fi alone there is none before the user has chosen one.
- **0100 — Drives that are plugged in are opened, and let go of in *Settings › Utilities***, by UDisks, in `hub-netmgr`, and only where no desktop does it.
  - Only drives that UDisks says are to be plugged in and out. The others in a machine are for whoever set it up, and opening them takes `root`.
  - Taking one out writes what is still to be written, which the row shows, then turns the drive off. One that is in use stays, and Hub says so. It is not opened again before it was gone.
  - If a folder of the library is on a drive that comes or goes, all folders are scanned again. The file browser of the settings lists drives in the home of the user, as nobody looks for them in `/run/media`.
- **0101 — H.264 is played by the codec of Cisco, which Hub downloads where there is none** (`Codec` in `hub-installer`), into the data folder, and mpv finds it by `LD_LIBRARY_PATH`.
  *Why:* Fedora may not hand one out. Cisco pays for the patents of its own build if the machine of the user gets it from there, if the user can turn it off, and if one sentence is read at that place. So that is the name of the switch in *Settings › Video*, in the words of the license, and `packaging/rpm/licenses` has the rest of it.
  - *Why not the package of Fedora for it:* that takes `root`, and a second package to turn it off again.
  - Only where Hub is all there is. The Flatpak has its own codecs, and a desktop its own ways.
  - *A video that nothing can decode* ends mpv with a code of ours (`NO_PICTURE`, `picture.lua`), and Hub says so, also in the Flatpak. mpv alone goes on with the sound, without a window, so the launch screen would stay.
  - *H.265 is not played.* Fedora has nothing for it. RPM Fusion has, and Hub may use that for drivers (ADR-0106), but whether films get it is not decided.
  - *Videos of the screen* are still only encoded by a graphics card (ADR-0064), and the drivers of Fedora leave H.264 out, so there are others (ADR-0106).
- **0102 — *Settings › Utilities › Hardware* says what has no driver**, by what the kernel and udev know, and only where no desktop shows it. Graphics, sound, networks and Bluetooth are always listed, other things only when they lack one.
  A graphics card has a driver and can still leave the drawing to the processor, which is said too. `hardware.rs` reads a folder, so that tests can have any machine.
- **0103 — An update of the machine is made in a copy, and has to show that it works** (`update-system` in `packaging/rpm/machine`). Credenza is in packages of its own,
  in a signed repository, so `dnf5` updates it together with Fedora.
  1. The packages are downloaded, and then installed in `root-next`, a snapshot of the running system. If the power goes, or anything fails, nothing has changed.
  2. `root-next` and `root` change places in one step of the kernel (`RENAME_EXCHANGE`). What was `root` is `root-previous`, and runs until the machine starts again.
  3. grub starts an update once (`trial=new`, then `tried`, in a file on the partition of the firmware, as grub cannot write to btrfs). When Credenza has run for a minute, it is `kept`.
     If that is never said, the next start is with `root-previous`, which then becomes `root` again, and Hub says so. If Credenza fails, or the kernel does, the machine
     restarts by itself for that. The update that was undone is dropped, so that *Undo* never leads to one.
  - *Why not Fedora CoreOS or bootc:* they do the same with more of their own around it. This is one script, and the machine stays an ordinary Fedora.
  - *Why not an update at the next start, as a desktop does it:* the user would wait in front of it, and going back would still take a snapshot.
  - `/var` and `/home` are not part of it. So known networks, paired gamepads and everything of the user stay when an earlier system starts. For that NetworkManager keeps its networks in `/var`.
  - Programs in the copy find an empty `/run` and no SELinux, so they cannot restart or change anything that runs. Its files are labelled afterwards, also from inside: from outside
    `setfiles` gives up at the first label that the running kernel does not know, and a new policy always has some. Those few are written at the first start.
  - *What cannot be undone:* shim and grub, which both systems have in common. They are replaced one file at a time, by a rename, out of `/usr/lib/efi`, where their packages keep them.
  - *What is not noticed:* a Credenza that runs and shows nothing. Then *Before the last update* in the menu of grub helps: it says that the update was tried and starts anew, as `blscfg` reads kernels of the same name only once.
  - Whoever is at the machine may start these three services and nothing else as `root`, by a rule of polkit. They take no argument.
  - Hub looks for updates only when the user asks for it.
  - RetroArch is a package of its own, with the time of its last change as its release, so that nobody downloads it again for each Credenza.
  - *Left out:* going on to the next Fedora. An update of Credenza can bring that, as it brings `update-system`.
- **0104 — Hub, the `hub-compositor` and all that they opened end together**, however one of the two ends. On a desktop, the app is closed then; without one, the command line is there.
  It changes ADR-0035, where players went on and the next Hub found them, ADR-0091, where Hub went on without a compositor, and ADR-0098, where the machine started Hub again up to three times.
  *Why:* each of these was a second way to run that had to be written, tried and explained, for the sake of a rare failure. Now there is one state after any failure, and it is the same as before the start.
  - *When Hub ends as it should*, it asks all players to exit and waits, so that their positions and games are saved. It says `quit` to the compositor last.
  - *When Hub is gone*, the pipe breaks, which the compositor and our programs take for `quit`. *When the compositor is gone*, Hub notices, ends the players as above, and itself with an error.
  - *Other programs know nothing of the pipe*, so systemd binds each of them (`BindsTo`) to the unit of the compositor: it asks them to exit when that is gone, whatever ended it.
    In a Flatpak there is no such unit. What runs in the sandbox loses its display there, and what runs outside is bound to the scope of the Flatpak.
  - *The program around players* (ADR-0090) is a part of Hub like the compositor: when it is gone or cannot start, Hub ends too. It was started again before.
  - *A player that fails* is no failure of Hub, which is back and says so, as before.
  - *Without a desktop*, `exit` at the command line starts Credenza again. After an update, one failure is enough to go back to the system before (ADR-0103).
  - *RetroArch went round for ever* once its display was gone with something still to be read, so `display.patch` has it exit as when it is asked to, and it saves a state then too.
  - *Cost:* a crash of Hub takes the game with it. Other emulators than RetroArch may lose what was not saved.
  - *Tried* in a virtual machine without a desktop: a game, a video, a comic and music, each with Hub killed, with the compositor killed and with Credenza left. Nothing was left after 1.2 seconds, and
    the state of the game was there each time. An update whose Hub ends at once was undone after its first start.
    With the Flatpak in GNOME: the same with a game and a video, and a game that crashed brought Hub back with a message. *Not tried:* the emulators beside RetroArch, and games for the PC.
- **0105 — The graphics card that has the display does all the work** without a desktop: Hub, games and videos (`cards.rs`). No picture goes from one card to another.
  Of several cards with displays it is the one of the display that is chosen, then one that is plugged in, then the one in the processor.
  - *Why not the faster card for games, as notebooks do it:* that takes a way for pictures between each two makers, and the player can only be on one of them. *Cost:* where the socket belongs to the
    weaker card, games run on that. Changed by ADR-0118: the user can choose another card for games.
  - Another card takes another compositor, so Hub starts anew: when a display of it is chosen, and when the display that shows is pulled out and another card has one. Not while something is played,
    and only after two seconds, as some televisions seem to be pulled out for a moment. What the compositor needs for its choice is in the database, which is therefore opened before the screen.
  - The other cards are read from `/sys` and not opened, so that one that sleeps goes on doing that.
  - *The picture that the firmware left* (`simpledrm`) is no card: it is gone once the driver of the real one is there, and the picture stood still. Hub waits for that driver, until 20 seconds after the
    machine started. Then it takes what there is, and the processor draws.
  - *A card that is gone* ends the compositor, and so everything (ADR-0104).
  - *An update after which the processor draws, and a card did before,* is undone (ADR-0103). Hub says in a file which of them it is.
  - Two cards that are both plugged in are not supported: it takes one of them by the same rule, and nobody tries that.
  - *Tried* with virtual cards only: a late driver, none at all, two cards, one that is taken away, and such an update.
- **0118 — The user can choose which graphics card draws games**, for all, a console or one game (`graphics.rs` in `hub-players` and `hub-desktop`). Notebooks have two, and most emulators take
  the first that Vulkan names, which is the weaker one. The row is only there with two cards that can draw.
  - *Only games:* Hub, its compositor and videos stay where the display is. So a card that shows nothing can be chosen against in Hub, and the faster one sleeps while nobody plays.
  - *The game is told by variables*, as no emulator is asked the same way: `MESA_VK_DEVICE_SELECT=<model>!`, with which Vulkan names no other card, and for OpenGL those of NVIDIA or `DRI_PRIME`. With a card of
    Mesa, EGL is told to ask Mesa only, as it would ask NVIDIA first. All were tried with both drivers in the sandbox and outside, by asking Vulkan and EGL what they draw with.
  - *Not by place for Vulkan:* `DRI_PRIME` with a place and `MESA_VK_DEVICE_SELECT_FORCE_DEFAULT_DEVICE` named the other card instead of that by NVIDIA. *Cost:* of two cards of the same model, Vulkan takes the first.
  - *It is remembered by its place on the PCI bus.* One that is gone counts as not chosen, and nothing is said about it.
  - *No automatic choice of the faster one:* it takes more power, its pictures have to go to the other card, and on a battery it may not even be faster.
- **0106 — Drivers that Fedora leaves out come from RPM Fusion, once the user agrees** (`drivers.rs`, and `update-system drivers-…`), and only where Hub is all there is.
  Changed by ADR-0108: those for Intel and AMD are in the image, so nobody is asked about them any more.
  Now that is what encodes H.264 on cards by Intel and AMD, without which there are no videos of the screen.
  - *What is missing is found by trying:* if no encoder of `hub-recorder` makes a few frames, the driver for the maker of the card is offered. There is no table of cards for these. For Intel there are two, for
    new and for old cards; both are installed, and `libva` takes the one that works. Afterwards the same trial says in *Settings › Utilities › Hardware* whether the screen can be recorded.
  - *The user is asked once*, when there is a network and the first start is over, with the size, where it is from and the kind of license. It is a row of the first start too, and of *Hardware*. Whoever says no
    is only asked again when another card needs something else.
  - *It is installed like an update* (ADR-0103): in a copy, which has to show that it works.
  - *The repositories and their keys are in `credenza-machine`*. What the user may start as `root` is still a fixed list.
  - *A driver of AMD fits one version of Mesa only*, and RPM Fusion is some days before or behind Fedora. While they do not match, it cannot be installed, which Hub says; and an update leaves both as they are and
    brings the rest (`--no-best`), where `dnf5` would do nothing at all.
  - *Not in the Flatpak*, which may not change the system, and has codecs of its own. Films in H.265 are still not played (ADR-0101).
  - *Tried* in a virtual machine whose card says that it is by Intel or AMD: asking, installing, starting again, a driver that does not match, and updates. The driver for Intel encodes with the settings of `hub-recorder` on a real card (UHD Graphics of 2020). *Not tried:* the older driver for Intel, and any card by AMD.
- **0108 — The drivers that encode H.264 on cards by Intel and AMD are in the image**, from RPM Fusion: `intel-media-driver`, `libva-intel-driver` and `mesa-va-drivers-freeworld`. It changes ADR-0106.
  *Why:* they are small and open source, and the screen can be recorded from the first start on, without a question, a network or a restart. Universal Blue, which Bazzite is made of, does the same. Fedora leaves H.264 out
  for its patents, which the maintainer accepts for a project of this size that earns nothing.
  - *RPM Fusion is on from the start, for these three packages only* (`includepkgs`), or `dnf5` would take its `ffmpeg` in place of that of Fedora. A driver that is added has to be added there too. The image is made with the
    same file, `rpmfusion.repo`.
  - *`libva-intel-media-driver` of Fedora is gone*, as it is the same driver with less in it.
  - *Cost:* the driver of AMD fits one version of Mesa only. While RPM Fusion is behind Fedora, no image can be made, and Mesa waits on all machines, not only on those by AMD.
  - *Asking and installing stay in the code*, for the driver of NVIDIA (ADR-0110).
  - *Playing films is as before* (ADR-0101): H.264 by the codec of Cisco, and no H.265.
  - *Tried:* the image in a virtual machine whose card says that it is by AMD: with the driver nobody is asked, and without it Hub offers it and `update-system` installs it. The driver for Intel, with GStreamer
    and all else out of the image, encodes 1080p on a real card (UHD Graphics of 2020). *Not tried:* a recording by Hub on the image with a real card, the older driver for Intel, and any card by AMD.
- **0110 — Cards by NVIDIA get the driver that NVIDIA makes, once the user agrees** (`drivers.rs`, and `update-system drivers-nvidia`): GeForce GTX 16, RTX and all since then. It is offered, installed and proven
  like the others of ADR-0106. *Why not in the image:* it is proprietary, takes 2 GB, and is of no use on other cards.
  - *Which cards* is one number in the source: all from `0x1e02` on. Cards that are newer than the driver are offered it too, and the machine then goes back by itself. GTX 900 and 10 would take
    `akmod-nvidia-580xx`, which is left out for now.
  - *Nouveau and Nova do not load* (`modprobe.d`). The image has no firmware for them, and without it they may take away the picture of the firmware and bring none. The processor draws until the driver is there.
    Their firmware would be 104 MB, for a driver that is replaced anyway. *Cost:* the processor also draws for old cards that Nouveau may drive without firmware.
  - *The module is built on the machine*, in the copy, for the kernel that the copy starts. Fedora keeps `kernel-devel` for its newest kernel only, so that kernel comes with the driver. `update-system` runs `akmods` itself,
    as the package does so without saying what came of it. A copy whose newest kernel has no module of the right version is not used. That goes for all later updates too: until the driver has caught up, the machine
    stays as it is, and gets no other updates either.
  - *It has to draw:* if the processor still does after the installation, the machine goes back. The user is not asked again then, but finds it in *Hardware*.
  - *Secure Boot* lets no module run that nobody signed. So nothing is offered then, and *Hardware* says why. Enrolling a key is left out.
  - *4 GB have to be free*, for the packages, what they become, and the module while it is built.
  - *Tried* in a virtual machine that pretends to have such a card: the question, saying no, the installation from RPM Fusion with the module (620.85.02), going back as nothing drew, an update that was kept, a kernel
    without a module, a full drive, no network, and Secure Boot. Also a Quadro T2000 (595.112.13, next to an Intel card), but only in a window of GNOME that nobody saw: Hub, games with OpenGL and with Vulkan, films, and
    recording by `nvh264enc`. Once the `hub-compositor` draws with that card, Hub, RetroArch and mpv take it by themselves.
  - *Not tried:* such a card without a desktop. So it is not known whether the `hub-compositor` shows anything there, and whether the picture of the firmware stays without the driver. `scripts/console.sh` and the image
    on a USB drive are for that, and no image with this is to be released before.
  - *In a window, the driver does not time the frames* (`eglSwapInterval(0)`): the desktop says when it wants one. The library of NVIDIA for Wayland (`egl-wayland2` 1.0.2) otherwise has each frame wait for the one
    before (`wp_fifo_v1` and `wp_commit_timer_v1`), and with GNOME 50 everything stood still as soon as a film began, until the mouse moved.
- **0075 — Hub and its programs speak JSON-RPC over standard input and output** (`hub-pipe`, [`hub-pipe/README.md`](./crates/hub-pipe/README.md)).
  Standard error is the log. Stopping says `quit` first, and signals after three seconds. The input ends when Hub is gone.
- **0030 — Players are set up per type, collection and item**, few and typed. Not set means the player's default for mpv and
  Hub's own programs, and Hub's default for games. What is set in Hub wins over what mpv remembers.

### Games

- **0041 — Hub comes with a RetroArch of its own**, in fixed versions, and writes its whole configuration for each launch. No menu
  in a game, and Hub does not talk to it: `SIGTERM` ends it and saves. OpenGL, but Vulkan without vsync for PPSSPP, whose core
  crashes otherwise, and for Nintendo 64, where GLideN64 left some games black. Saves are kept by console, states by core. Leaving saves a state, and the next start goes on from it.
  Users can add emulators with scripts. Flycast, PCSX2, PPSSPP, RPCS3 and xemu are installed by Hub (ADR-0078) from
  their releases, in fixed versions (ADR-0081). *Why no libretro frontend of our own:* 3D cores, shaders, sound without lag and rewinding would
  all have to be made again, and heavy consoles need external programs anyway.
- **0048 — BIOS files: one row, `Update`, does everything.** Files are found by checksum in the folders with games. Only what may be
  passed on is downloaded (OpenPS2BIOS, Sony's PS3 firmware, xemu's empty disk), never an original BIOS from elsewhere.
  A disc for Saturn or Sega CD needs the file for its region, which the name of the game tells.
- **0078 — The first start installs everything**: the five emulators, one after the other, and the BIOS files that may be passed on.
  Nobody is asked or told; *Settings › Games › Emulators* shows how far each is. `emulators.awaited` in the settings has those still
  to come. What could not be downloaded is tried at the next start, what does not unpack is given up, and what the user removes stays
  away. PCSX2, RPCS3 and xemu then play their consoles, unless something else is chosen; PCSX2 shares its memory cards with
  the core, but does not go on where a game was left. The rest stays with RetroArch, which goes on from there.
- **0079 — Games for the PC are programs that the user adds**, each with arguments, in *Settings › Games › PC games*. None is looked for:
  most programs in a folder are no games. `PC` is a console like the others (`System::Pc`), so
  collections and covers are the same for it. It plays itself, unless the user chose an emulator for it, such as Wine. The list is `games.pc` in the settings; a game is known by the path of its program,
  so another program is another game. It starts in its own folder, as a program of the system (ADR-0072), and keeps its files
  where it always does. The `hub-compositor` shows it (ADR-0089).
  *Not there:* programs for Windows, and Steam.
- **0081 — Each Hub installs one version of an emulator**, the one it was tried with, with its checksum in the source, as for RetroArch. Nobody
  is asked for the newest. *Update* brings that version, also in place of a newer one, and what is there is left alone otherwise. *Why:* Hub writes the files of
  the emulators and starts them with arguments, which a release could break for everybody at once; and a build that is replaced on
  GitHub is refused now. *Cost:* new versions come with a new Hub. There is no DuckStation any more: it is only released under tags that move on. PlayStation
  is for RetroArch, and one that is installed stays, with its saves, until the user removes it.
- **0082 — `hub-installer` does the installing, and the host only asks and hears.** Downloading, checking, unpacking, replacing a program and
  its first configuration are done by a thread for each emulator, which knows neither Slint nor the database. Files come through the
  port `Downloads`. A program is only replaced behind a gate that is closed while something is played; starting a player, removing an
  emulator and ending Hub wait for a replacement that has begun, so there is never half a one. Threads and no process of its own: installing
  ends with Hub, and what was awaited is done at the next start. *Why a crate:* it keeps `zip` and checksums out of the host (ADR-0044).
- **0051, 0065 — Buttons and keys for each console**, assigned on a drawing of its gamepad. There are 24 places, each used once. Escape
  and F1 to F12 are Hub's. Other emulators get the gamepad through SDL's mapping, and Hub writes the keys into the files of the
  five it installs.
- **0067 — How 3D is drawn is set in Hub**: resolution, anti-aliasing and widescreen. A row is only there where the
  emulator can do it. Not set is as on the console, and is written each time. Hub changes only these lines in an emulator's file.
  Nintendo 64 is drawn by ParaLLEl-RDP, which is true to the console and only knows the resolution.

### Video

- **0039 — mpv plays, and Hub listens** over JSON-IPC for the position. mpv gets the whole show and Hub's gamepad mappings. From 90 %
  on a video is watched.
- **0040 — Hub's Lua script draws the controls** in mpv and gives it commands; mpv does everything else. A second mpv makes the
  pictures of moments. See [`wiki/Video.md`](./wiki/Video.md).
- **0052 — *Settings* over a video count for that playback only**; what is to stay is set in Hub.
- **0063 — Seeking in video and music is the same**: 10 seconds a press, faster while held, and the player goes there once on release.
  `controls.lua` and `seek.rs` have the same numbers. Few shortcuts: everything else is a button one moves to, but for the menu,
  which Select opens (ADR-0077).

### Music ([`wiki/Music.md`](./wiki/Music.md))

- **0038 — The `music-player` uses GStreamer** (`playbin3`), and shaders of our own for what moves with the music. One player at a
  time, by its name on D-Bus. Nothing is drawn that nobody sees.
- **0076 — Hub tells it what to play over `hub-pipe`**; MPRIS is only for media keys and the desktop. When Hub is gone, music that nobody
  can see ends. Music opened without Hub is not in the mini-player.
- **0050, 0061 — Twelve visuals**, in the colors of the cover, which can change by themselves. The chosen one is kept.
- **0054 — Lyrics** from a `.lrc` file or tags, never from the internet.
- **0055 — *Play next* and *Add to queue*** keep the order of what is added.
- **0056 — Hub keeps favorites and what was heard**: half of a track, or four minutes. *Open:* GStreamer 1.28.9 can hang for good when
  a track begins (`parsebin` and `typefind` wait for each other); seen only in tests on a busy computer.
- **0058 — An equalizer of eight presets** that only make quieter, so nothing is distorted.
- **0059 — A sleep timer** pauses, and does not end the player.
- **0060 — The mini-player** has the cover and a line for the position, which Hub counts itself.

### Comics and files

- **0036 — The `comic-reader` works without Hub**, owns the reading position, and makes the covers. Only CBZ. See
  [`wiki/Comics.md`](./wiki/Comics.md).
- **0053 — Pages glide with every frame.** Pictures are cut into bands with an alpha channel, as a whole page took longer than a frame
  to get to the graphics card.
- **0114 — Photos are the fifth type of content, shown by a program of our own, the `photo-viewer`.** It works without Hub, with files and folders. Hub opens no photo, as with
  comics (ADR-0018): the same program makes the small pictures that Hub shows, `photo-viewer thumbnails`, for as long as it is asked to (`hub-pipe`).
  - *Not mpv or the `comic-reader`:* mpv decodes a photo when it is asked for, so none is there at once, and gets no colors of phones right by itself; pages have
    another order, other zooms and a place to remember.
  - *What is ready:* the photo that shows, the two after it and the one before, each as large as the screen. Zoomed in, there is one more picture of the part in
    view. So memory depends on the screen: with photos of 48 megapixels it had 460 MB at most.
  - *Colors:* those of the ICC profile in the file become those of sRGB (`moxcms`). Phones write Display P3, which looks pale without that.
  - *In Hub:* a folder is an album. A photo opens with all that are listed around it, in that order, and Hub goes along with the one that shows, so that the user
    comes back to it. The list goes in a file, as 20,000 paths are too long for arguments. Which photos were seen is private and not kept. See [`wiki/Photos.md`](./wiki/Photos.md).
  - *Slideshows* are the viewer's own, so that they work without Hub: which photo is next, fading, and the choices, which it keeps. Hub only starts one, and keeps the
    screen on while it runs. Two layers fade into each other, so no picture goes to the graphics card twice. The next photo waits until it is there.
  - *HEIC and AVIF* are decoded by the `libheif` of the system. It has a decoder for HEVC only where one is installed, so Hub asks the viewer what it can show
    (`photo-viewer formats`), leaves out the rest and says how many. The file says which side is up, and EXIF only where that does not.
  - *Decorated,* the frame is drawn by the viewer in its own window, as with comics, and its color comes from the photo. The mode is the same for all photos, as one
    looks at many in turn.
  - *Left alone:* files are only read, a photo that is turned is not when the viewer is opened again, and where a photo was taken is not read.
- **0116 — A video in a folder of photos is one of the photos, and mpv plays it.** Phones put both in one folder, and one looks at them in the order they were taken. So it is
  an item of the type photo that says it is a clip, and is in no list of videos, nor under *Continue*. The `photo-viewer` plays nothing (ADR-0014).
  - *One after the other:* the viewer shows the small picture of the clip. To play it, it says so and ends, Hub starts mpv, and then the viewer again at the same place. So only one
    player ever has the screen, the gamepads and the sound. *Not both at once*, with the viewer below: two programs would have to agree about each of these. *Cost:* Hub's launch screen
    shows for up to a second in between.
  - *A slideshow* plays the whole clip and goes on behind it, in the order it had. Leaving the clip stops it there. One that cannot be played is tried once and then left out, or
    the slideshow would never get past it.
  - *Full screen, always:* a clip is seconds long, and what decorated mode has around a film is about films.
  - *When it was recorded* is in MP4 and MOV files (`mvhd`), in UTC, or else in the name. *The small picture* is a frame from mpv, which `photo-viewer thumbnails` runs.
  - *Live Photos:* a clip of at most 16 MB beside a photo of the same name belongs to that, and is left out. If the photo cannot be shown on the machine, the clip is.
- **0117 — While nobody uses Hub, photos can show, and the first press only ends them.** It is off until the user chooses after how many minutes, as photos are private and
  the television is in a room. The `photo-viewer` shows them, started with `--idle`: a shuffled slideshow without an end, in which nothing means anything but that somebody is there.
  - *Which:* all, the favorites, or one collection. Never a hidden one, nor those of a collection that is not on the tab, even if it was chosen before that; and no
    videos, as a sound out of nowhere frightens.
  - *When:* the clock is about what was pressed in Hub. It stands still while a player has the screen, with the overlay too, and on a desktop while another window is in
    front, for which the `hub-compositor` says whether its own is. Not asked is the idle time of the desktop: a gamepad is no input to it.
  - *Hub stays as it was:* no item is played, so nothing is remembered and the place does not change. Music goes on, and there is no overlay, whose button only wakes like the others.
  - *For others nothing is played:* `credenza status` does not name it, and `play`, `open` and `show` end it first.
  - *What was held all along wakes nobody,* and the mouse has to go 10 pixels, as a table that shakes is nobody either.
- **0115 — When photos were taken is remembered, and their small pictures are made when they are in view.** A flat list that is scanned at every start (ADR-0017)
  is fine for photos, but opening 20,000 of them for their dates is not. So the database has the date of each, with the size and time of change that the file had; it
  is a cache, and may be deleted.
  - *At first* the date in the name counts, or when the file was changed. After the scan, the new ones are read in the background, and taken in 5,000 at a time.
  - *Small pictures*, 480 pixels on the short side, are in the data folder. `photo-viewer thumbnails` makes those in view first, stops while a game or video runs, and what no photo has
    any more is deleted. *Not all at the start*, as with comics: most would be made for nobody.
  - *Kept if a folder is empty*, as a disk that is not connected looks the same.
  - *Measured in the virtual machine* with 20,000 photos: the start takes 0.03 s longer, and 0.3 s the first time; all dates are there after 3 s; the first screen of photos
    of 12 megapixels is complete after 1 s.
- **0074 — The `file-explorer` is a tool, not a fifth type.** Nothing is overwritten, what is replaced goes to the trash, and a copy has a
  hidden name until it is complete. The Flatpak may therefore write wherever the user may. See
  [`wiki/Files.md`](./wiki/Files.md).
- **0083 — Chromium comes with Hub, as a tool like the `file-explorer`**, and is opened from Settings › Utilities. It is
  [ungoogled-chromium](https://github.com/ungoogled-software/ungoogled-chromium-portablelinux) with a profile of its own, so the
  browser of the system is left alone. `hub-browser` has all that is about it; the host only connects it.
  - *The newest version*, unlike the emulators (ADR-0081): an old browser is a danger, and Hub writes only its first settings. It is asked for once a day, if the browser is
    installed, and has to match the SHA-256 that GitHub has. The first start installs it; a Hub that was there before does when asked.
  - *It runs outside of the Flatpak*, as its sandbox cannot be made in there, and never without that sandbox.
  - *It leaves the unit it was started in* for one of its own, where stopping the player does not reach it. A script after the end
    finds it by the lock of its profile. Saying that it is in a Flatpak would keep it in, but changes much else in Chromium.
  - *Cost:* fixes come when that project has them, a bad release reaches everybody, passwords are not behind the keyring, and
    there is no Widevine, so no Netflix. YouTube stops the videos of browsers that it takes for robots: seen here with the time zone UTC and with
    the debugging port open, and not otherwise. *Not there:* using it with a gamepad, which can only end it.
  - *It is maximized, not in full screen:* told that it is, it hides its tabs, its address and the button that closes it. So the `hub-compositor` says that only to
    programs that never ask to be maximized, which players do not, and to others while they ask for it, as for a video on a page.

## Credits

Game details come from the [libretro-database](https://github.com/libretro/libretro-database) (checksums of BIOS files under
CC BY-SA 4.0) and artwork from [libretro-thumbnails](https://github.com/libretro-thumbnails); albums from
[MusicBrainz](https://musicbrainz.org) and the [Cover Art Archive](https://coverartarchive.org); shows from
[TVmaze](https://www.tvmaze.com); movies from [TMDB](https://www.themoviedb.org); comics from
[Comic Vine](https://comicvine.gamespot.com); ratings of games from [RAWG](https://rawg.io). This program uses TMDB and the TMDB
APIs but is not endorsed, certified, or otherwise approved by TMDB.
