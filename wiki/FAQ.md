### Is Credenza a media center, an emulator or a launcher?

A launcher. It shows your library, and hands each item to a player: RetroArch and other emulators for games, mpv for video, and its own programs for music, comics and photos.

### How is it different from EmulationStation, Kodi or Playnite?

EmulationStation is for games, Kodi mainly for video and music, and Playnite for PC games on Windows. Credenza has one library for console games, videos, music, comics and photos, and works on Linux. It reads the metadata files of EmulationStation and Kodi, so you can try it next to them.

### Does it come with games?

No. It includes no games, films or copyrighted BIOS files, and does not help to find them.

### Which systems does it run on?

Linux on x86-64. Windows and macOS are not supported at the moment, and neither are SteamOS and the Gaming Mode of Steam.

### Does it work without a gamepad?

Yes, with a keyboard and mouse. See [Controls](Controls).

### Does it change my files?

No. Descriptions, covers and progress are kept in Credenza's [own data folder](Installation#where-credenza-keeps-its-data). Only the [file manager](Files) moves or deletes files, when you tell it to. Games can write next to themselves if that is where they keep their saves.

### Does it send data anywhere?

There is no telemetry. Credenza goes online to:

- download the emulators, free BIOS files and the browser on the first start
- look for updates of the browser
- look up titles, only if you turn on [online metadata](Collections-and-Metadata#online-metadata)

### Can I use the RetroArch I already have?

Not directly. Credenza has its own, so that a setting there cannot break it. It does read your playlists and thumbnails, and you can [copy your saves](Emulators-and-Settings#saves-and-save-states). You can also [add your RetroArch](Emulators-and-Settings#adding-an-emulator) like any other emulator.

### Why does RetroArch's menu not open?

Credenza replaces it. What you can change is under **Player** in the menu of a game, see [Emulators and Settings](Emulators-and-Settings).

### Why is there no DuckStation?

PlayStation games run in the PCSX ReARMed core of RetroArch. If you have DuckStation, you can [add it](Emulators-and-Settings#adding-an-emulator).

### Can I use it with Steam?

You can [add Credenza, or a single game of it, to Steam](Command-Line#launching-from-steam). Steam games can be [started from a script](PC-Games#windows-games-steam-lutris-and-heroic).

### Does it play Netflix, YouTube or Spotify?

No. Credenza is for content that you have as files. The [browser](Decorated-Mode-and-Overlay#the-browser) opens YouTube, but not services that need Widevine.

### Does it play internet radio?

No, and it is not planned.

### Can it download lyrics?

No. That would send the titles of your music to a service. Put [`.lrc` files](Music#lyrics) next to your tracks instead.

### Does it read CBR, PDF or EPUB?

No, only CBZ, which is a ZIP archive of images. To convert a CBR file, unpack it, compress the images as ZIP and name the file `.cbz`.

### Does it support HDR?

Only for videos, and only [without a desktop](Running-Without-a-Desktop#displays). On a desktop, videos are shown in SDR.

### Is it available in other languages?

The interface is in English only for now.

### How can I help?

Try the [canary](Installation#canary) and [report what breaks](Reporting-a-Bug). Reports from real hardware are especially useful: AMD and NVIDIA graphics cards, unusual gamepads, and computers running the [bootable image](Bootable-Image). To change the code, start with [DEVELOPMENT.md](https://github.com/zen8labs/Credenza/blob/main/DEVELOPMENT.md).
