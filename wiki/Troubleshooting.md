- [Library](#library)
- [Games](#games)
- [Gamepad and keyboard](#gamepad-and-keyboard)
- [Video, music and captures](#video-music-and-captures)
- [Credenza does not start, or closes](#credenza-does-not-start-or-closes)
- [Without a desktop](#without-a-desktop)
- [Reading the log](#reading-the-log)

## Library

### My files do not show up

1. Check the folders in **Settings › Library**. Folders you add replace the usual ones for that type.
2. Choose **Scan again**.
3. Compare the names with [Adding Your Content](Adding-Your-Content). For games, the folder must be [named after the console](Supported-Systems).
4. Look into **Hidden items** and **Hidden collections** on the same page.
5. [Read the log](#reading-the-log). It names folders that were skipped because they are *not named after a known console*.

Links to other folders are not followed. Add the folder they lead to.

### Covers or descriptions are missing

Turn on **Settings › Library › Online metadata**. Movies and comics need a [free key](Collections-and-Metadata#online-metadata) as well. If the wrong thing is found, use **Online match** in the menu of the item.

### Progress and favorites are gone after moving files

Items are known by their path, so a moved or renamed file is a new item. Move it back and scan again.

## Games

### A game does not start

- **BIOS missing:** see [BIOS Files](BIOS-Files).
- **No emulator:** Xbox 360 has none included. If one of the [five downloaded emulators](Supported-Systems#standalone-emulators) is missing, look at **Settings › Games › Emulators**. A failed download is tried again at the next start.
- **Arcade or Neo Geo:** the set must match FinalBurn Neo.
- **Discs:** keep the `.cue` with its `.bin` files. Disc images inside `.zip` or `.7z` are not supported.
- Try another core or emulator under **Player** in the menu of the game.

### A game is slow

1. Set **3D resolution** to 1×.
2. Turn off **Run-ahead** and **Rewind**, and set **Filter** to *Off*.
3. Check that your graphics driver supports Vulkan, for example with `vulkaninfo --summary`.
4. Compare your PC with the [hardware Credenza needs](Installation#hardware).

### A game crashes right after starting

RetroArch loads the save state of the last time, which may be the cause. Choose **Start over** in the menu of the game.

### A PC game or emulator opens in a window of the desktop

The program only supports X11, which Credenza cannot show itself. It works, but the overlay, decorated mode and captures do not. Look for a version, or a setting of the program, that supports Wayland.

## Gamepad and keyboard

### The keyboard does nothing

While a gamepad is connected, Credenza ignores the keyboard and mouse. Disconnect it. Some wireless receivers count as a gamepad even if none is turned on.

### The gamepad is not recognized, or its buttons are mixed up

Open **Settings › Input › Gamepads**, select it and choose **Assign buttons**. If it is not in the list, check that the system sees it, and that your user may read it. Some gamepads need the udev rules that come with the package `steam-devices`.

### The Guide button does nothing

Some gamepads do not report it, or another program, such as Steam, reacts to it first. Turn on **Settings › Interface › Overlay with Shift+Tab** to have a key for it, or use `credenza overlay` from the [command line](Command-Line).

## Video, music and captures

### Videos stutter, or show artifacts

Try **Settings › Video › Hardware decoding** in the other position. If you have an `mpv.conf` of your own, check whether it is the cause.

### There is no sound

Check **Settings › Sound**. If a video is silent, turn off **Audio passthrough**, unless your receiver supports the format.

### Recording does not work

Your graphics card or driver must encode H.264. `vainfo` lists `VAEntrypointEncSlice` for H.264 if it does. Some distributions leave this out of their Mesa packages.

## Credenza does not start, or closes

Credenza consists of several programs that end together if one fails, so the reason is usually in the log.

- **A theme is the cause:** start once with the default one.

  ```sh
  flatpak run --env=CREDENZA_THEME=default io.github.magiskboy.Credenza
  ```
- **A setting is the cause:** `credenza config unset <name>` resets it, see [Command Line](Command-Line#settings).
- **The database is damaged:** Credenza says so when it starts, and offers to go back to one of the last three daily copies, or to start without settings. The damaged file is kept next to it.

## Without a desktop

- **It does not start:** the reason is on the console.
- **It hangs:** press Ctrl+Alt+F2, log in and run `pkill hub-desktop`.
- **An update broke the image:** see [Command line and recovery](Bootable-Image#command-line-and-recovery).

## Reading the log

Credenza writes its log to the terminal it is started from:

```sh
flatpak run io.github.magiskboy.Credenza 2>&1 | tee credenza.log
```

For more detail, add `--env=RUST_LOG=debug` after `run`.

If it was started from the menu of a desktop with systemd, or runs without a desktop, look in the journal:

```sh
journalctl --user --since "1 hour ago" | grep -i credenza
```

Nothing here helps? [Report a bug](Reporting-a-Bug).
