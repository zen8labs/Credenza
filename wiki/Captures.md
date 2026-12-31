Credenza takes screenshots and records videos of everything on its screen: its own interface, games, videos, comics, photos and music. No other program is needed.

| Gamepad | |
|---|---|
| **Select + X** | Take a screenshot |
| **Select + Y** | Start recording; the same again stops it |

Hold Select, then press the other button. A sound confirms each. There is no shortcut on the keyboard.

A recording goes on when you open or leave something. Meanwhile, Credenza shows a red dot next to the clock.

## Finding your captures

| | Format | Folder |
|---|---|---|
| Screenshots | PNG | `Credenza` in your Pictures folder |
| Recordings | MKV with H.264 and Opus | `Credenza` in your Videos folder |

They are sorted by what they show, as in `Games/Apotris/2026-12-26 14-05-00.png`. You can move, rename or delete them freely.

The **Captures** tab appears with the first capture. **A** opens one, **Left** and **Right** go through the screenshots, and **Select** opens the menu to delete one.

In RetroArch, `F8` takes a screenshot of the game alone, without decorations.

## Limits

- Recording needs a graphics card that encodes H.264 through VA-API or NVENC. Screenshots always work.
- Recordings contain everything you hear on the chosen sound output, including other programs.
- Games also receive the buttons you press. RetroArch ignores them, but other games may react.
- [Programs that only support X11](Troubleshooting#a-pc-game-or-emulator-opens-in-a-window-of-the-desktop) are not captured, and neither are notifications of the desktop.
