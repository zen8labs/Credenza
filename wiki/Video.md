Credenza plays videos in [mpv](https://mpv.io), with controls made for a gamepad. The Flatpak includes mpv. If you build from source, install it so that `mpv` is in your `PATH`.

![Subtitle settings over a video in decorated mode](images/video-settings.webp)

- [Controls](#controls)
- [Subtitles, audio and other tracks](#subtitles-audio-and-other-tracks)
- [Watching on](#watching-on)
- [Settings](#settings)
- [Limits](#limits)

## Controls

| Gamepad | Keyboard | |
|---|---|---|
| A | Enter | Pause and play; choose what is focused |
| Start | Space | Pause and play |
| Left, Right | ← → | 10 seconds back or ahead. Hold to seek |
| Up, Down | ↑ ↓ | Show the controls, and move between the bar and its buttons |
| Select | M | Settings of this video |
| B | Esc | Close what is open, or return to Credenza |

- **Seeking:** hold left or right to move through the video with a preview picture, faster the longer you hold. Playback continues there when you let go.
- **Buttons under the bar:** settings, chapters and episodes, if the video has any.
- **Mouse:** move it to show the controls, click the bar to jump, click the video to pause.

mpv's own keys still work, except where the table above says otherwise. M opens the settings here and does not mute.

## Subtitles, audio and other tracks

Press **Select** while watching:

| | |
|---|---|
| Video, Audio | Choose a track, if there is more than one |
| Subtitles | Choose a track, or turn them off |
| Subtitle size | 50 % to 200 % |
| Subtitle delay | Up to 5 seconds either way, in steps of 0.1 |

These changes last until the video ends. To keep a choice, set it in Credenza instead, see [Settings](#settings).

## Watching on

- Opening an episode plays it and all that follow. The next one is announced 15 seconds before the end: **A** plays it at once, **B** dismisses it. Movies play alone.
- Videos continue where you left them. From 90 % on, a video counts as watched and starts over next time.
- The **Continue** shelf on Home has the movies you started, and the next episode of each show.
- The menu of a video has **Play from the start**, **Mark as watched** and **Mark as not watched**.

## Settings

**Settings › Video** counts for all videos. The menu of a show or a video has the same settings under **Player**, which count before those.

| Setting | mpv option |
|---|---|
| Audio language, Subtitle language | `--alang`, `--slang` |
| Subtitles | `--sid` |
| Subtitle size | `--sub-scale` |
| Aspect ratio | `--video-aspect-override` |
| Fill the screen | `--panscan` |
| Deinterlacing | `--deinterlace` |
| Remember position | `--save-position-on-quit`, `--resume-playback` |
| Hardware decoding (all videos only) | `--hwdec` |
| Audio passthrough (all videos only) | `--audio-spdif`, for AC-3, E-AC-3, DTS, DTS-HD and TrueHD |
| Video, audio and subtitle track (single videos only) | `--vid`, `--aid`, `--sid` |
| Audio delay, Subtitle delay (single videos only) | `--audio-delay`, `--sub-delay` |
| Display | [Full screen or decorated](Decorated-Mode-and-Overlay) |
| Filter | None, it is done by Credenza: [CRT or Curved CRT](Emulators-and-Settings#filters). Subtitles and controls are seen through it too |

What is *Not set* is up to mpv and your `mpv.conf`, which Credenza never changes. It is in `~/.config/mpv/`, or in `~/.var/app/io.github.magiskboy.Credenza/config/mpv/` for the Flatpak.

Interfaces for mpv, such as uosc, are shown on top of Credenza's controls. Remove them from the `scripts` folder.

## Limits

- HDR only [without a desktop](Running-Without-a-Desktop#displays). On a desktop, videos are shown in SDR.
- mpv reads one gamepad at a time.
- On the [bootable image](Bootable-Image), H.265 (HEVC) is not supported.
