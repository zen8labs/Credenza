# What Hub and its programs say to each other

Hub starts the programs of this workspace with a pipe at their standard input and output. The crate
`hub-pipe` has both sides of it, and is the place to describe a new message. The `comic-reader`
and the `file-explorer` (ADR-0075), the `music-player` (ADR-0076), the `hub-compositor` (ADR-0088, ADR-0091) and the
`photo-viewer` (ADR-0114) speak.

| | |
|---|---|
| Standard input | What Hub says |
| Standard output | What the program says |
| Standard error | The log, for people. With systemd it is in the journal |

Each message is a line of JSON, a notification of [JSON-RPC 2.0](https://www.jsonrpc.org/specification).
Nobody answers and nobody waits. What a message says is all there is to know about its subject, not only
what changed. Names in `params` that are not known are ignored, and so are lines that make no sense.

```json
{"jsonrpc":"2.0","method":"progress","params":{"path":"/comics/Akira 1.cbz","page":34,"pages":124,"finished":false,"time":1766600000}}
```

## Messages

### Every program

| From | Method | Params | |
|---|---|---|---|
| Program | `ready` | `protocol` | The first message. The version is 1 |
| Hub | `quit` | | To end as if the user had left. After three seconds Hub sends a signal |

### comic-reader

| From | Method | Params | |
|---|---|---|---|
| Hub | `aside` | `on` | The overlay is over the window, or not any more. The program ignores gamepads meanwhile (ADR-0084) |
| Hub | `decorated` | `on` | The pages are to have a part of the window, with the comics around it beside them, or all of it (ADR-0090) |
| Program | `progress` | `path`, `page`, `pages`, `finished`, `time` | Another page shows. At most every half second |

`path` is absolute, and another one after going on to the next comic. `page` counts from 1, `finished` says
whether the last page was seen, and `time` is in seconds since the Unix epoch.

### music-player

| From | Method | Params | |
|---|---|---|---|
| Hub | `open` | `tracks`, `start`, `replay-gain`, `gapless`, `device`, `decorated` | To play these instead of what there is, and to show the window |
| Hub | `add` | `tracks`, `next` | To play these as well, right after the current one or else last |
| Hub | `favorites` | `paths` | To show which files are favorites. All of them, each time |
| Hub | `play`, `pause`, `toggle`, `previous`, `next` | | |
| Hub | `show` | | To show the window |
| Hub | `aside` | `on` | As for the comic-reader |
| Hub | `device` | `device` | To play on this one from the next time that a device is opened, or on the usual one if it is `null`. What plays now is brought there by Hub (ADR-0094) |
| Hub | `decorated` | `on` | The window is to show the record with what is playing beside it, or the cover on the full screen (ADR-0090) |
| Program | `status` | `shown`, `track` | Something is other than before, or the track went on from another place |
| Program | `marked` | `path`, `on` | The user made a file a favorite in the player, or it is none any more |
| Program | `heard` | `path` | A file was heard: half of it, or four minutes, without what was skipped |
| Program | `devices` | `devices` | What it can play on, each with a `name` and the `node` of PipeWire or PulseAudio |

Of a track in `tracks` only `path` is needed:

```json
{"path":"/music/1.flac","title":"One","artist":"A","album":"B","cover":"/covers/1.jpg","volume":80,"unshuffled":true,"resume":true,"gapless":false,"replay-gain":"track"}
```

Without a `title`, the tags of the file are read. `volume` is in percent of the other tracks, `unshuffled` leaves
the track out of a random order, and `resume` has it go on where it was left. `start` counts from 0. `replay-gain`
is `off`, `track` or `album`.

The `track` of a `status` is not there if nothing plays. It has `title`, `artist`, `plays`, `cover`, `length` and
`position`, the last two in milliseconds. The position is not said again while the track just goes on.

### photo-viewer

| From | Method | Params | |
|---|---|---|---|
| Hub | `aside` | `on` | As for the comic-reader |
| Hub | `decorated` | `on` | To have photos in a frame on a wall, or on the whole window |
| Program | `showing` | `path` | Another photo shows |
| Program | `slideshow` | `on` | A slideshow runs, or does not any more |
| Program | `marked` | `path`, `on` | The user made this photo a favorite, or it is none any more |
| Program | `play` | `path`, `order` | This video is to be played, for which the program ends. `order` is there if a slideshow came to it: the places in which that has its photos, or nothing if it is their own order |

Which photos there are is in the file after `--list`, as `photos`, their absolute paths in order, and `start`, the
place of the one to begin with, counted from 0. `favorites` has the places of those; without it, there are none to show
or change:

```json
{"photos":["/photos/1.jpg","/photos/2.jpg"],"start":1,"favorites":[0]}
```

Videos among them are in `clips`, each with its place and a small picture of it, which need not be there. `broken` has the
places of those that a slideshow leaves out. After a video was played, the viewer starts again with `after`, the `order` that
came with `play`, and a slideshow goes on behind `start`:

```json
{"photos":["/photos/1.jpg","/photos/2.mp4"],"start":1,"clips":[[1,"/small/2.jpg"]],"broken":[],"after":[]}
```

`photo-viewer formats` writes what the names of photos end in that it can show on this machine, as a list in JSON.

### photo-viewer thumbnails

| From | Method | Params | |
|---|---|---|---|
| Hub | `want` | `photos` | To make small pictures of these, the first first. What was asked for before and is not begun is not made |
| Program | `made` | `path` | The small picture of this photo is there |
| Program | `failed` | `path` | There can be none |

Each of the `photos` has its `path` and the `thumbnail`, which is the file to write, in a folder that is there. One
that is there already is `made` at once. A picture is upright and has the colors of a screen, and nobody ever finds
half of it.

### file-explorer

It has no messages of its own. Told to end, it stops copying and deletes what is not complete.

### hub-compositor

| From | Method | Params | |
|---|---|---|---|
| Hub | `plays` | `on`, `overlay_key`, `own_pace` | A player is about to come, or is over. What it showed last stays between two of its windows. With `overlay_key`, Shift+Tab is for Hub and the player does not hear it. With `own_pace`, as for games and videos, a display that is `variable` waits for its frames |
| Hub | `ends` | | The player was asked to end. What it opens from now on is not shown |
| Hub | `region` | `part`, `glow` | To have the player in this part of the sheet, or on the whole screen if that is `null`: an array with how far from the left and from the top, how wide and how high, in fractions. The sheet is the largest 16:9 in the middle of the screen. With a `glow` of `soft` or `bright`, the colors of the player are all around it, under the window that Hub has there; on a soft one white text can be read |
| Hub | `filter` | `filter`, `shape`, `columns`, `lines` | To have the player look so until the next one plays: `crt`, `curved-crt`, `lcd`, `sharp`, or `null` for as it is. The picture is as large as it can be in the middle of the window with this `shape`, an array with how wide for how high, or fills it if that is `null`. The console had so many `columns` and `lines` of pixels, `null` if that is not known; `lcd` and `sharp` do nothing then |
| Hub | `fullscreen` | `on` | To fill the screen of the desktop, or not. Without a desktop it always does |
| Hub | `display` | `display`, `modes`, `variable`, `hdr`, `trial` | What to show on, now and whenever displays come and go: the id of a display, or `null` for the one that seems best, and for each id the `width`, `height` and `refresh` in thousandths of a hertz. `variable` has the ids of those that are to have a variable refresh rate: while something with a pace of its own plays, and at once while just that is on `trial`. `hdr` has those that are to have HDR, in the same way: while a player shows a picture with that. With `trial` it is as before again after 15 seconds, unless the same is said without it until then. Said before Hub shows anything, a display is lit only once. On a desktop only `display` counts, and only in full screen |
| Hub | `keyboard` | `layout`, `variant`, `delay`, `rate` | How keys are read, by names of XKB, and after how many milliseconds they repeat, how often in a second |
| Hub | `mouse` | `speed`, `accelerates`, `scroll`, `natural`, `left_handed` | How each mouse is. Only without a desktop. `speed` is from -5 to 5, and `scroll` in percent |
| Program | `listens` | `by_processor` | Windows can come. `by_processor` if there is no graphics card that draws |
| Program | `fails` | `why` | There is no screen to be had. It ends |
| Program | `displays` | `all`, `shown`, `trial`, `elsewhere` | What there is to show on, whenever that is something else. Each has `id`, `name`, `port`, `built_in`, `modes`, the one it prefers first, `variable`, if it can have a variable refresh rate, `hdr`, if it can show that, and `other_card`, if it is plugged into another graphics card than the one that draws; the modes are not told for those, nor by a desktop. `shown` is the id of the one that shows, and its mode, and `trial` whether that is on trial. `elsewhere` if the one to show on is at another graphics card, which takes a compositor that is started anew |
| Program | `shown` | | The player shows something, for the first time since `plays` |
| Program | `overlay` | | Shift+Tab was pressed |
| Program | `focus` | `on` | The user went to its window on the desktop, or to another one. Not said without a desktop |

It starts nothing. With `--direct` it has the screen itself, without a desktop ([Running Without a Desktop](https://github.com/zen8labs/Credenza/wiki/Running-Without-a-Desktop)), and `--display` names the display that is chosen, by which the graphics card is. In the folder that `--folder` names there is a Wayland display for each layer, from the back to the front:

| Display | Whose windows |
|---|---|
| `hub` | Hub itself, which shows while no player does. Only here is the protocol `ext-image-copy-capture`, to record the screen |
| `around` | What Hub has around a player: the first window is under it, and any other over it |
| `player` | What is played, and every other program that Hub opens |
| `over` | What is opened from the overlay, such as the browser |

Told to end, it just does, and so it does when Hub is gone.

What Hub has around a player, `hub-desktop surround`, is Hub itself. It speaks in the same way, but what it says is only
described in `crates/hub-desktop/src/surround.rs`, as both sides are always of the same build.

## What a program has to do

- **Speak only if asked to**, with `--stdio`. Without it, the program is one like any other.
- **Open `hub_pipe::Pipe` before anything else can write.** It keeps the pipe for itself and puts the
  standard error in place of the output, and `/dev/null` in place of the input. So a library that prints
  something does no harm, and programs that are started do not get the pipe.
- **Listen once it can do what it is asked for**, with `Pipe::listen`. What Hub said before is not lost.
- **End with Hub.** If the input ends, Hub is gone, and `Pipe::listen` says `Quit` as if Hub had asked for it.
- **Drop the `Pipe` at the end.** That waits, for a second at most, until everything is said.

## Trying it by hand

```sh
comic-reader --stdio "Akira 1.cbz"        # type {"jsonrpc":"2.0","method":"quit"} to end it
comic-reader positions                    # the same messages about all comics, and nothing else
music-player devices                      # a message about what it can play on, and nothing else
photo-viewer --stdio 1.jpg                # says which photo shows
photo-viewer thumbnails                   # waits for want
```
