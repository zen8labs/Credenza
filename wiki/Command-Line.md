`credenza` starts Credenza, and controls and configures one that runs. Use it in scripts, in desktop shortcuts, or to add your games to Steam.

- [Running it](#running-it)
- [Commands](#commands)
- [Launching from Steam](#launching-from-steam)
- [Settings](#settings)
- [All settings](#all-settings)

## Running it

| Installed as | Command |
|---|---|
| Flatpak | `flatpak run io.github.magiskboy.Credenza` |
| Bootable image | `credenza` |
| Source, in the repository | `cargo run -p hub-desktop --` |

The examples below say `credenza`. For the Flatpak, an alias saves typing:

```sh
alias credenza='flatpak run io.github.magiskboy.Credenza'
```

## Commands

| | |
|---|---|
| `credenza` | Start Credenza |
| `credenza open <tab>` | Open a tab: `home`, `games`, `video`, `music`, `comics`, `photos`, `captures`, `settings` |
| `credenza play <file>` | Play a file of the library |
| `credenza play <file> --wait` | The same, and return when it is over |
| `credenza scan` | Scan the library, and return when it is done |
| `credenza status` | Show whether Credenza runs, which tab is open and what plays. `--json` for scripts |
| `credenza overlay` | Open or close the overlay |
| `credenza quit` | Quit Credenza and whatever it plays |
| `credenza config …` | [Settings](#settings) |
| `credenza theme …` | [Making a theme](Making-a-Theme#commands) |
| `credenza --version`, `--help` | |

Options go before the command:

| | |
|---|---|
| `--windowed`, `--fullscreen` | Override the setting for this start |
| `--data-dir <folder>` | Use another [data folder](Installation#where-credenza-keeps-its-data), like `CREDENZA_DATA_DIR` |

- The exit code is 0 on success and 1 on failure, with the reason on standard error.
- `open` and `play` start Credenza if needed. A Credenza that `play --wait` started quits again afterwards.
- While something is playing, Credenza opens no other tab and plays nothing else.

## Launching from Steam

1. In Steam, choose **Add a Non-Steam Game** and select any program.
2. Open its **Properties** and set the target to `flatpak`.
3. Set the launch options:

   ```
   run io.github.magiskboy.Credenza play "/home/me/ROMs/snes/Super Game (USA).sfc" --wait
   ```

Leave out everything after `Credenza` to add Credenza itself. The Gaming Mode of SteamOS is not supported.

## Settings

```sh
credenza config list                       # everything, and its value
credenza config get time.zone
credenza config set time.zone Asia/Ho_Chi_Minh
credenza config set folders.games ~/ROMs /mnt/games
credenza config set games.playstation-2.scale 4
credenza config unset games.playstation-2.scale
credenza config export credenza.json       # what differs from the defaults
credenza config import credenza.json       # on another computer
credenza config set key.tmdb < key.txt     # or without "<", to type it
```

- Changes apply at once if Credenza is running.
- A wrong value is refused with a list of the right ones. An import with an error changes nothing.
- `-` in the list means *Not set*: the player decides.
- **For one console:** settings that begin with `games.` take its name, in small letters and with `-` for spaces, as in `games.playstation-2.scale`. A console also has `emulator` (`retroarch` or an installed emulator) and `widescreen`.
- **Keys of services** are read from standard input, and never shown or exported.

These can only be changed in Credenza: settings of single games and collections, gamepad buttons and dead zones, cores and shaders of RetroArch, the shelves on Home, and the colors and layout of themes.

## All settings

| Name | Values |
|---|---|
| `language` | `en` |
| `fullscreen`, `online` | `on`, `off` |
| `size` | `80`, `90`, `100`, `110` |
| `accent` | `#7da2ff`, `#5fd0c5`, `#4fd6a0`, `#f2b05e`, `#ff8a6b`, `#f183c0` |
| `time.format` | `24h`, `12h`, `off` |
| `time.date` | `on`, `off`: the date in the top bar |
| `time.date-format` | `iso`, `day-first`, `month-first` |
| `time.zone` | `system`, or a name such as `Europe/Paris` |
| `volume.sounds`, `volume.music` | 0 to 100: sounds of the interface, and background music |
| `output` | `system`, or the name of a device for sound, as in **Settings › Sound** |
| `sound.volume`, `sound.microphone-volume` | 0 to 100. The system keeps these four, so they are not exported and cannot be unset |
| `sound.mute` | `on`, `off` |
| `sound.microphone` | The name of a device to record from. Without a desktop only, as its volume |
| `display` | `automatic`, or a display such as `DEL-A0B1-7`: its maker, its model and its number, or where it is plugged in. On a desktop always the latter, such as `HDMI-A-1` |
| `display.modes` | `none`, or how displays show something, such as `DEL-A0B1-7=1920x1080@59.94`. Without a desktop only. It counts at once, and nobody asks whether to keep it |
| `display.variable` | `none`, or the displays with a variable refresh rate for games and videos, such as `DEL-A0B1-7`. Without a desktop only. It counts at once |
| `display.hdr` | `none`, or the displays that show HDR videos in HDR, such as `DEL-A0B1-7`. Without a desktop only. It counts at once |
| `keyboard.layout` | `system`, or a layout such as `us`, `fr` and `de+nodeadkeys` |
| `keyboard.delay` | `200` to `1000`: after how many milliseconds a key repeats |
| `keyboard.rate` | `10` to `60`: how often it does so in a second |
| `mouse.speed` | `-5` to `5`. All about the mouse counts only without a desktop |
| `mouse.scroll` | `50`, `75`, `100`, `150`, `200` |
| `mouse.acceleration`, `.natural`, `.left-handed` | `on`, `off` |
| `gamepads.vibration` | `off`, `light`, `medium`, `strong` |
| `background-music.everywhere`, `.games`, `.video`, `.comics`, `.photos` | `default`, `off`, or a file |
| `folders.games`, `.video`, `.music`, `.comics`, `.photos`, `.playlists`, `.thumbnails` | One or more folders, or `none` |
| `theme.games`, `.video`, `.music`, `.comics`, `.photos` | The folder name of a theme |
| `key.tmdb`, `key.comicvine`, `key.rawg` | Read from the input |
| `games.scale` | `1`, `2`, `4`, `6`, `8` |
| `games.antialiasing` | `0`, `2`, `4` |
| `games.aspect` | `core`, `4:3`, `16:9`, `square-pixels`, `stretched` |
| `games.mode` | `fullscreen`, `decorated` |
| `games.filter` | `off`, `crt`, `curved-crt`, `lcd`, `sharp` |
| `games.card` | Which graphics card runs games, by its place as in `lspci -D`, such as `0000:01:00.0` |
| `games.integer-scale`, `.smooth`, `.resume`, `.rewind` | `on`, `off` |
| `games.fast-forward` | `2`, `3`, `4`, `6`, `8`, `10` |
| `games.run-ahead` | `0` to `4` |
| `video.audio-language`, `video.subtitle-language` | A code such as `en` or `vi` |
| `video.subtitles`, `.fill`, `.deinterlace`, `.resume`, `.hardware-decoding`, `.passthrough` | `on`, `off` |
| `video.subtitle-size` | `50` to `200`, in the steps of the interface |
| `video.shape` | `file`, `4:3`, `16:9`, `2.35:1` |
| `video.mode` | `fullscreen`, `decorated` |
| `video.filter` | `off`, `crt`, `curved-crt` |
| `music.replay-gain` | `off`, `track`, `album` |
| `music.gapless` | `on`, `off` |
| `music.mode` | `fullscreen`, `decorated` |
| `comics.direction` | `ltr`, `rtl`, `strip` |
| `comics.fit` | `screen`, `width` |
| `comics.background` | `black`, `gray`, `white` |
| `comics.mode` | `fullscreen`, `decorated` |
| `photos.mode` | `fullscreen`, `decorated` |
| `photos.screensaver` | `off`, or after how many minutes: `2`, `5`, `10`, `15`, `30`, `60` |
| `comics.two-pages`, `.cover-alone`, `.split-wide`, `.crop` | `on`, `off` |
