Credenza comes with its own RetroArch and 28 cores, already configured. It is separate from any RetroArch you have installed, and does not change that one.

- [Choosing what plays a game](#choosing-what-plays-a-game)
- [Game settings](#game-settings)
- [Filters](#filters)
- [Saves and save states](#saves-and-save-states)
- [Installed emulators](#installed-emulators)
- [Adding an emulator](#adding-an-emulator)

## Choosing what plays a game

Press **Select** on a console or a game and open **Player**:

- **Emulator** chooses between RetroArch, the installed emulators and your own.
- **Core** chooses the RetroArch core.

What you set for a game counts before what is set for its console, and that before what is set for all games. *Not set* means that the next level decides.

To have an emulator play a whole console, you can also open its page in **Settings › Games › Emulators** and turn on **Plays …**.

## Game settings

Settings for all games are in **Settings › Games › Emulators › RetroArch**. The same settings are in the menu of each console and game, under **Player**.

| Setting | |
|---|---|
| Display | [Full screen or decorated](Decorated-Mode-and-Overlay). For all games, it is in **Settings › Games** |
| Filter | Make the picture look like an old television or a handheld, see [Filters](#filters). For all games, it is in **Settings › Games** |
| Graphics card | Which card runs the game, if the computer has several, see [Graphics card](#graphics-card). For all games, it is in **Settings › Games** |
| Aspect ratio | As the core says, 4:3, 16:9, square pixels or stretched |
| Integer scaling | Scale by whole numbers only, for even pixels |
| Smoothing | Blur the edges of pixels |
| 3D resolution | Render 3D consoles at up to 8 times the original resolution |
| Anti-aliasing | Smoother edges, where the core supports it |
| Widescreen | Widen 4:3 games to 16:9, where the core supports it. Some games show glitches |
| Save on exit, load at start | Continue where you left off. On by default |
| Rewind | See [Controls](Controls#in-retroarch-games) |
| Fast-forward speed | 2× to 10× |
| Run-ahead | Hides up to 4 frames of input lag. Needs a fast processor |

3D resolution, anti-aliasing and widescreen also work for the installed emulators that support them, and are shown only where they do something. Other settings of those emulators are changed in the emulator itself.

> [!TIP]
> If a 3D game is slow, set **3D resolution** to 1× first.

RetroArch's own menu is not available. Everything Credenza offers is in the settings above, and `retroarch.cfg` is written anew for each start.

## Graphics card

Many notebooks have two: one in the processor, which saves power, and a faster one. Games use the one that the system chooses, which is often the first. If a game is slow, choose the faster one in **Settings › Games › Graphics card**, or only for that console or game.

- It works with every emulator and with PC games, from the next start of the game.
- Credenza itself and videos stay where they are, so you can always change it back.
- The faster card uses more power, and a notebook often slows it down while it runs on its battery.
- An emulator in which you chose a card yourself may keep that one.
- If the chosen card is not there any more, the system chooses again.

## Filters

They work with every emulator and with PC games. CRT and Curved CRT are also there for [videos](Video#settings).

| Filter | |
|---|---|
| CRT | The lines and the color stripes of a tube television |
| Curved CRT | The same, behind curved glass |
| LCD | The pixel grid of a handheld |
| Sharp pixels | All pixels have the same size and clean edges, on any screen |

- **Trying them out:** open the [overlay](Decorated-Mode-and-Overlay#overlay) in a game and press **Filter** until you like what you see. It is remembered for that game.
- **LCD** and **Sharp pixels** are for handhelds and for consoles whose games all have the same resolution, such as NES, SNES, Master System and Genesis. If such a console game was started without a filter, the overlay has them from the next start on.
- **Presets of RetroArch:** below these filters, the list has the shader presets that come with RetroArch. They only work in RetroArch, need a restart of the game, and take the place of the filters above.
- **Integer scaling** and **Smoothing** do nothing while a filter is on.

## Saves and save states

| | In the [data folder](Installation#where-credenza-keeps-its-data) |
|---|---|
| Saves made in the game | `games/saves/<console>/` |
| Save states of RetroArch | `games/states/<console>/<core>/` |
| Installed emulators | `emulators/<name>/` |

- A save state only works with the core that made it. Saves made in the game work with every core.
- Leaving a RetroArch game saves a state, and the next start loads it. To begin again, choose **Start over** in the menu of the game.
- PCSX2 shares its memory cards with the PlayStation 2 core, but does not continue where a game was left. Save in the game.
- To bring saves from another RetroArch, copy the `.srm` files to the folder of the console. They must have the same name as the game.

> [!WARNING]
> Quitting a standalone emulator while the game is saving can lose that save.

## Installed emulators

Each page in **Settings › Games › Emulators** has:

| | |
|---|---|
| Plays … | Use it for this console |
| Open | Start the emulator by itself, to change its own settings |
| Update | Install the version that belongs to this Credenza, and look for missing BIOS files |
| Arguments, scripts | See [below](#arguments) |
| Remove | With or without saves and settings |

Each version of Credenza installs one tested version of each emulator. New versions come with a new Credenza, so do not update from within the emulator.

## Adding an emulator

1. Install the emulator, or download its AppImage and make it executable.
2. Choose **Settings › Games › Emulators › Add an emulator** and select the program.
3. Under **Consoles**, turn on those it is to play.
4. Change **Arguments** if it needs more than the file of the game.

It runs outside of the Flatpak sandbox, as a normal program of your system.

### Arguments

The default is `"{game}"`. These placeholders are replaced:

| | |
|---|---|
| `{game}` | Path of the game |
| `{name}` | File name without the extension |
| `{folder}` | Folder the game is in |
| `{width}`, `{height}` | Size of the screen in pixels |

Put quotes around placeholders and paths, as they can have spaces. For example:

```
--fullscreen "{game}"
```

### Scripts

Three shell commands can run around each game:

| | |
|---|---|
| Script before the start | Credenza waits for it. If it fails, the game does not start |
| Script after the start | Runs while the game does |
| Script after the end | Runs once the game is over |

The path of the game is in the variable `CREDENZA_GAME`.

### If it does not show up right

Credenza shows programs that support Wayland. One that only knows X11 is shown by your desktop instead: it plays, but [without the overlay, decorated mode and captures](Troubleshooting#a-pc-game-or-emulator-opens-in-a-window-of-the-desktop).
