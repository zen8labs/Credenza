Credenza has a photo viewer of its own, for JPEG, PNG, WebP, HEIC and AVIF. It never changes your photos.

- [Albums](#albums)
- [Videos](#videos)
- [Slideshow](#slideshow)
- [Screensaver](#screensaver)
- [Controls](#controls)
- [HEIC](#heic)
- [Using it without Credenza](#using-it-without-credenza)

## Albums

Every folder with photos in it is an album. **All Photos** has everything, the newest first; an album begins with the oldest.

- **The date** is the one the camera wrote into the photo, otherwise the one in the file name, as in `IMG_20240612_061007.jpg`, otherwise when the file was last changed.
- **The cover** of an album is its first photo, or an image named `cover`, `folder` or `poster` in the folder.
- **LT** and **RT** in a long list go to the month before or after.
- **Search** finds photos by name, album and date, such as `2024-06`.

Favorites and your own collections work as for everything else. Which photos you looked at is not remembered, so they never appear under **Continue**.

Small versions of your photos are kept in the data folder of Credenza, and are made when you first scroll to them.

## Videos

Videos in your photo folders, as phones leave them, are shown among the photos in the order they were recorded, with a ▶. **A** plays one, and you come back to where you were. They are not in the **Video** tab.

The short video of a Live Photo is left out, as you have the photo.

## Slideshow

Press **Select** on an album, a collection of photos, **All Photos** or the favorites, then choose **Slideshow**. On a single photo it starts there and goes on with the rest of the album. While you look at photos, **A** starts and stops it.

The menu of the viewer has its settings, which are kept for the next time:

| | |
|---|---|
| **Time per photo** | 3 to 60 seconds |
| **Shuffle** | In a random order |
| **Repeat** | Start again at the end |

Left and Right still go to the photo before or after. Videos are played to the end, then the slideshow goes on; **B** stops it at that video. The screen stays on. Music goes on and pauses for videos, so start an album first for a slideshow with music; the [overlay](Decorated-Mode-and-Overlay#overlay) changes the track.

## Screensaver

Credenza can show your photos while nobody uses it. This is off until you turn it on in **Settings › Photos**:

| | |
|---|---|
| **Screensaver** | After how many minutes without a button, key or mouse |
| **Screensaver photos** | All photos, the favorites, or one album or collection |

They come in a random order, with the time per photo of the slideshow. Any button, key or movement of the mouse ends it, does nothing else, and you are back where you were. Music goes on.

It never starts while a game, a video or anything else is open, or while you are in another window. It leaves out videos, what you have hidden, and albums and collections that you took off the **Photos** tab.

## Controls

| | Gamepad | Keyboard | Mouse |
|---|---|---|---|
| Photo before, after | Left, Right | ← → | Click near the left or right edge |
| Ten photos back or ahead | LB, RB | Page Up, Page Down | |
| Start, stop the slideshow; play a video | A | Enter | |
| Favorite | X | S | |
| First, last photo | | Home, End | |
| Zoom out, in | LT, RT | `-`, `+` | Wheel |
| Move around while zoomed in | D-pad, stick | ← → ↑ ↓ | Drag |
| Menu | Select | M | Click in the middle |
| Leave; first zoom out again | B | Esc | Right click |

The menu turns the photo and shows when and with what it was taken. A turned photo is only turned until you leave.

[Decorated mode](Decorated-Mode-and-Overlay) puts each photo in a frame on a wall in its colors.

## HEIC

iPhones and some other phones save photos as HEIC. Whether Credenza can show them depends on the decoder for HEVC on your system:

- **Flatpak:** it comes with the codecs that Flatpak installs by itself.
- **Fedora package:** install `libheif-freeworld` from [RPM Fusion](https://rpmfusion.org).

Photos that cannot be shown are left out. **Settings › Photos** says how many there are.

## Using it without Credenza

A build from source also gives you the viewer as a program of its own:

```
photo-viewer [options] <file or folder>...
```

A folder stands for all photos in it. A single file is shown with those beside it. Videos are left out. `--slideshow` starts one, `--idle` one in a random order that any key ends, `--decorated` puts photos in frames, and `--windowed` opens a window instead of the full screen.
