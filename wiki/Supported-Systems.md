Credenza knows 38 consoles, plus PC games and Xbox 360. This page is the cheat sheet: which folder to use, which files are recognized, and what plays them.

- [Systems](#systems)
- [Standalone emulators](#standalone-emulators)
- [Systems that need more](#systems-that-need-more)

## Systems

- **Folder:** any of these names works. Upper case, spaces, dashes and other punctuation do not matter: `Mega Drive`, `mega-drive` and `megadrive` are the same. Full No-Intro and Redump names, such as `Sega - Mega Drive - Genesis`, work too.
- **Extensions:** those in **bold** belong to one system only, so the file is recognized in any folder. The others need the folder.
- **Core:** the libretro core that plays the system in the included RetroArch.

<!-- systems: checked against the code by a test in crates/hub-core/src/system.rs -->
| System | Folder | Extensions | Core |
|---|---|---|---|
| Atari 2600 | `atari2600`, `vcs` | **`a26`**, `bin`, `zip`, `7z` | `stella` |
| Atari 5200 | `atari5200` | **`a52`**, `bin`, `zip`, `7z` | `a5200` |
| Atari 7800 | `atari7800` | **`a78`**, `bin`, `zip`, `7z` | `prosystem` |
| Atari Lynx | `atarilynx`, `lynx` | **`lnx`**, `zip`, `7z` | `handy` |
| Atari Jaguar | `atarijaguar`, `jaguar` | **`j64`**, `jag`, `rom`, `zip`, `7z` | `virtualjaguar` |
| ColecoVision | `colecovision`, `coleco` | `col`, `rom`, `bin`, `zip`, `7z` | `gearcoleco` |
| Intellivision | `intellivision`, `intv` | `int`, `rom`, `bin`, `zip`, `7z` | `freeintv` |
| Vectrex | `vectrex` | `vec`, `bin`, `zip`, `7z` | `vecx` |
| NES | `nes`, `famicom`, `fc` | **`nes`**, **`unf`**, **`unif`**, `zip`, `7z` | `fceumm` |
| Famicom Disk System | `famicomdisksystem`, `fds` | **`fds`**, `zip`, `7z` | `fceumm` |
| Super Nintendo | `supernintendo`, `snes`, `sfc`, `superfamicom`, `snesna` | **`sfc`**, **`smc`**, `zip`, `7z` | `snes9x` |
| Nintendo 64 | `nintendo64`, `n64` | **`n64`**, **`z64`**, **`v64`**, `zip`, `7z` | `mupen64plus_next` |
| GameCube | `gamecube`, `gc`, `ngc` | **`gcm`**, `iso`, `rvz`, `gcz`, `ciso`, `wia`, `dol` | `dolphin` |
| Wii | `wii` | **`wbfs`**, `iso`, `rvz`, `gcz`, `ciso`, `wia`, `wad`, `dol` | `dolphin` |
| Game Boy | `gameboy`, `gb`, `gbc`, `gameboycolor` | **`gb`**, **`gbc`**, `zip`, `7z` | `gambatte` |
| Game Boy Advance | `gameboyadvance`, `gba` | **`gba`**, `zip`, `7z` | `mgba` |
| Nintendo DS | `nintendods`, `nds`, `ds` | **`nds`**, `zip`, `7z` | `melondsds` |
| Virtual Boy | `virtualboy`, `vb` | `vb`, `vboy`, `bin`, `zip`, `7z` | `mednafen_vb` |
| SG-1000 | `sg1000` | `sg`, `bin`, `zip`, `7z` | `genesis_plus_gx` |
| Master System | `mastersystem`, `sms`, `segamastersystem`, `markiii` | **`sms`**, `bin`, `zip`, `7z` | `genesis_plus_gx` |
| Game Gear | `gamegear`, `gg` | **`gg`**, `bin`, `zip`, `7z` | `genesis_plus_gx` |
| Genesis / Mega Drive | `genesis`, `megadrive`, `md`, `segagenesis`, `segamegadrive` | **`gen`**, **`smd`**, `md`, `bin`, `zip`, `7z` | `genesis_plus_gx` |
| Sega CD | `segacd`, `megacd`, `scd` | `cue`, `chd`, `m3u`, `iso` | `genesis_plus_gx` |
| Sega 32X | `sega32x`, `32x` | **`32x`**, `bin`, `zip`, `7z` | `picodrive` |
| Saturn | `saturn` | `cue`, `chd`, `m3u`, `ccd`, `iso` | `mednafen_saturn` |
| Dreamcast | `dreamcast`, `dc` | **`gdi`**, **`cdi`**, `chd`, `cue`, `m3u` | `flycast` |
| PC Engine / TurboGrafx-16 | `pcengine`, `pce`, `tg16`, `turbografx16` | **`pce`**, `zip`, `7z` | `mednafen_pce` |
| PC Engine CD / TurboGrafx-CD | `pcenginecd`, `pcecd`, `tgcd`, `tg16cd`, `turbografxcd` | `cue`, `chd`, `m3u`, `ccd` | `mednafen_pce` |
| Neo Geo | `neogeo` | **`neo`**, `zip`, `7z` | `fbneo` |
| Neo Geo Pocket | `neogeopocket`, `ngp`, `ngpc`, `neogeopocketcolor` | **`ngp`**, **`ngc`**, `zip`, `7z` | `mednafen_ngp` |
| WonderSwan | `wonderswan`, `ws`, `wsc`, `wonderswancolor` | **`ws`**, **`wsc`**, `zip`, `7z` | `mednafen_wswan` |
| 3DO | `3do` | `cue`, `chd`, `iso` | `opera` |
| Arcade | `arcade`, `mame`, `fbneo`, `fba` | `zip`, `7z` | `fbneo` |
| PlayStation | `playstation`, `psx`, `ps1`, `playstation1` | `cue`, `chd`, `m3u`, `pbp`, `iso`, `img`, `bin`, `ccd` | `pcsx_rearmed` |
| PlayStation 2 | `playstation2`, `ps2` | `iso`, `chd`, `cso`, `zso`, `cue`, `m3u`, `gz` | `pcsx2` |
| PlayStation 3 | `playstation3`, `ps3` | `iso`, `pkg` | None |
| PSP | `psp` | `iso`, `cso`, `chd`, `pbp` | `ppsspp` |
| Xbox | `xbox` | `iso`, `xiso` | None |
| Xbox 360 | `xbox360`, `x360` | `iso`, `zar` | None |
<!-- /systems -->

PC games are not found in folders. [Add them one by one](PC-Games).

## Standalone emulators

These five are downloaded on the first start, and are listed in **Settings › Games › Emulators**:

| Emulator | System | Used by default |
|---|---|---|
| [PCSX2](https://pcsx2.net) | PlayStation 2 | Yes |
| [RPCS3](https://rpcs3.net) | PlayStation 3 | Yes |
| [xemu](https://xemu.app) | Xbox | Yes |
| [Flycast](https://github.com/flyinghead/flycast) | Dreamcast | No, RetroArch plays it |
| [PPSSPP](https://www.ppsspp.org) | PSP | No, RetroArch plays it |

[Emulators and Settings](Emulators-and-Settings#choosing-what-plays-a-game) explains how to choose another one, or add your own.

## Systems that need more

- **BIOS:** ColecoVision, Intellivision, Famicom Disk System, Sega CD, Saturn, PC Engine CD, Neo Geo, 3DO and Xbox do not start without files from your own console. See [BIOS Files](BIOS-Files).
- **Xbox 360:** no emulator is included. The games are in the library, but do not start until you [add an emulator](Emulators-and-Settings#adding-an-emulator) and turn on Xbox 360 for it.
- **Arcade and Neo Geo:** the sets must match FinalBurn Neo, and keep their short file names, such as `game.zip`. Do not unpack them.
