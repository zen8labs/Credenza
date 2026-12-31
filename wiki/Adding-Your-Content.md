Credenza never moves, renames or edits your files. It recognizes them by folder and file name, and by the metadata that is already there.

- [Choosing folders](#choosing-folders)
- [Games](#games)
- [Movies and shows](#movies-and-shows)
- [Music](#music)
- [Comics](#comics)
- [Photos](#photos)

## Choosing folders

**Settings › Library** has a row for each content type. Open one to add or remove folders, or to go back with **Use the usual places**.

- Folders you choose replace the usual ones for that type.
- Subfolders are included. Hidden files and folders (starting with `.`) are skipped.
- Linked folders inside a library folder are not followed. Add the folder they lead to instead.
- An item is known by its path. If you move or rename a file, its progress and favorite mark stay behind.

After changing files, use **Scan again** or restart Credenza.

## Games

Put games in one folder per console:

```
ROMs/
├── snes/
│   └── Super Game (USA).sfc
├── psx/
│   ├── Long Game (USA) (Disc 1).chd
│   ├── Long Game (USA) (Disc 2).chd
│   └── Long Game (USA).m3u
└── ps2/
    └── Another Game (Europe).iso
```

- [Supported Systems](Supported-Systems) lists folder names and extensions. EmulationStation and RetroPie names work, and so do full No-Intro and Redump names such as `Nintendo - Game Boy Advance`.
- Some extensions belong to a single console, such as `.sfc`. Those files are recognized in any folder. Others, such as `.iso`, `.bin` and `.zip`, need the folder.
- No-Intro and Redump file names give the title and region. The region matters for Sega CD and Saturn, whose [BIOS](BIOS-Files) depends on it.
- For games on several discs, add an `.m3u` file that lists them, one per line. Only the `.m3u` is shown then. To change discs, press **Select + Right**, or `F11`.

**Metadata** is read from an EmulationStation `gamelist.xml` in the folder, then from RetroArch playlists. **Covers** come from the `gamelist.xml`, then from RetroArch's thumbnails. If you have used RetroArch before, its playlists and thumbnails are found automatically; other places can be added at the bottom of **Settings › Library › Games**.

Games for the PC are added one by one, see [PC Games](PC-Games).

## Movies and shows

The naming is the one that Jellyfin and Plex use:

```
Videos/
├── Movies/
│   ├── Some Movie (2010).mkv
│   └── Other Movie (2015)/
│       ├── Other Movie (2015).mkv
│       ├── poster.jpg
│       └── fanart.jpg
└── Some Show/
    ├── tvshow.nfo
    ├── poster.jpg
    └── Season 01/
        ├── Some Show S01E01 Pilot.mkv
        └── Some Show S01E02 Second One.mkv
```

- **Formats:** `mkv`, `mp4`, `m4v`, `avi`, `mov`, `webm`, `ts`, `m2ts`, `mpg`, `mpeg`, `wmv`, `flv`, `ogv`, `3gp`.
- **Episodes** are recognized by `S01E02` or `1x02`. Inside a `Season 01` folder, `02 - Title.mkv` is enough. Specials go in `Specials`.
- **Extras** are skipped: folders named `extras`, `trailers`, `samples`, `featurettes`, `interviews`, `behind the scenes`, `deleted scenes`, `shorts` or `other`, and files ending in `-trailer` or `-sample`.

**Metadata** is read from Kodi `.nfo` files: one with the name of the video, `movie.nfo` for a movie in its own folder, and `tvshow.nfo` for a show.

**Artwork** is `.jpg`, `.jpeg` or `.png`:

| | Names |
|---|---|
| Cover | `poster`, `folder`, `cover`, `movie` |
| Background | `fanart`, `backdrop`, `background` |

In a folder with several movies, put the file name in front: `Some Movie (2010)-poster.jpg`.

## Music

Tags are what counts: title, artist, album artist, album, disc, track, year and genre.

- **Formats:** `mp3`, `flac`, `ogg`, `oga`, `opus`, `m4a`, `aac`, `wav`, `aiff`, `aif`, `ape`, `wv`.
- **Files without tags** are sorted by folder, as in `Artist/Album/01 Title.mp3`.
- **Covers** are images next to the tracks, named `cover`, `folder`, `front` or `album`. Covers embedded in the tracks are not read.
- **Lyrics** come from an `.lrc` file with the name of the track, or from its tags. See [Music](Music#lyrics).
- **Playlists** (`.m3u`, `.m3u8`) appear with the tracks that are in your library. A playlist that is just one album is left out.

## Comics

Credenza reads `.cbz` files with JPEG, PNG or WebP pages. Convert CBR, CB7 and PDF files to CBZ first.

```
Comics/
└── Some Series/
    ├── cover.jpg
    ├── Some Series #01 (2012).cbz
    └── Some Series #02 (2012).cbz
```

- Metadata comes from the `ComicInfo.xml` in the file, then from the file name. A file without a series in its name belongs to the series its folder is named after.
- The first page is the cover. An image with the name of the comic, or `cover`, `folder` or `poster` for the whole folder, takes its place.

## Photos

Credenza shows `.jpg`, `.jpeg`, `.jpe`, `.png`, `.webp` and `.avif` files, and `.heic`, `.heif` and `.hif` [where the system can](Photos#heic). Every folder is an album, with the name of the folder.

- The date a photo was taken is read from the photo itself, otherwise from its name.
- [Videos](Photos#videos) in these folders are shown among the photos: `.mp4`, `.m4v`, `.mov`, `.3gp`, `.mkv`, `.webm`, `.avi`, `.mts` and `.m2ts`.
- Hidden folders and the small copies that a NAS makes are left out. So are the [screenshots](Captures) of Credenza, which have a tab of their own.

See [Photos](Photos#albums).

**See also:** [Collections and Metadata](Collections-and-Metadata) for covers and descriptions of consoles, shows, artists and albums.
