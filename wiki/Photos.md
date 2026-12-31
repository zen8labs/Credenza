Credenza has a photo viewer of its own, for JPEG, PNG and WebP. It never changes your photos.

- [Albums](#albums)
- [Controls](#controls)
- [Using it without Credenza](#using-it-without-credenza)

## Albums

Every folder with photos in it is an album. **All Photos** has everything, the newest first; an album begins with the oldest.

- **The date** is the one the camera wrote into the photo, otherwise the one in the file name, as in `IMG_20240612_061007.jpg`, otherwise when the file was last changed.
- **The cover** of an album is its first photo, or an image named `cover`, `folder` or `poster` in the folder.
- **LT** and **RT** in a long list go to the month before or after.
- **Search** finds photos by name, album and date, such as `2024-06`.

Favorites and your own collections work as for everything else. Which photos you looked at is not remembered, so they never appear under **Continue**.

Small versions of your photos are kept in the data folder of Credenza, and are made when you first scroll to them.

## Controls

| | Gamepad | Keyboard | Mouse |
|---|---|---|---|
| Photo before, after | Left, Right | ← → | Click near the left or right edge |
| Ten photos back or ahead | LB, RB | Page Up, Page Down | |
| First, last photo | | Home, End | |
| Zoom out, in | LT, RT | `-`, `+` | Wheel |
| Move around while zoomed in | D-pad, stick | ← → ↑ ↓ | Drag |
| Menu | Select | M | Click in the middle |
| Leave; first zoom out again | B | Esc | Right click |

The menu turns the photo and shows when and with what it was taken. A turned photo is only turned until you leave.

Music goes on while you look at photos.

## Using it without Credenza

A build from source also gives you the viewer as a program of its own:

```
photo-viewer [options] <file or folder>...
```

A folder stands for all photos in it. A single file is shown with those beside it. `--windowed` opens a window instead of the full screen.
