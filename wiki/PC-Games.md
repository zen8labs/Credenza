Any Linux program can be in your library, next to the games for consoles.

## Adding a game

1. Open **Settings › Games › PC games › Add a PC game**.
2. Select the program. Only executable files are listed; if yours is missing, run `chmod +x <file>` first.
3. Add **Arguments** if the game needs some.

It appears on the Games tab under **PC**. Press **Select** on it and open **Details** to give it a title and a cover.

The game runs outside of the Flatpak sandbox, starts in its own folder, and saves where it always does. **Remove** takes it out of the library and deletes nothing.

## Windows games, Steam, Lutris and Heroic

There is no built-in support for these. As a workaround, you can add a script that starts the game:

```sh
#!/bin/sh
exec steam -applaunch 440
```

Save it as `my-game.sh`, make it executable and add it like any other game.

A launcher that hands over to another process may end before the game does. Credenza follows the processes that the script started, but a Steam that was already running is not one of them. Credenza may then return to the front too early.

## Playing

- [Decorated mode](Decorated-Mode-and-Overlay) shows the title below the game.
- [Filters](Emulators-and-Settings#filters) make it look like it runs on a tube television.
- While the overlay is open, the game is paused. Online games can lose their connection.
- Quit with **Select + Start**, pressed twice, or from the overlay.
- A game that only supports X11 is shown by the desktop, [without the overlay and captures](Troubleshooting#a-pc-game-or-emulator-opens-in-a-window-of-the-desktop).

The other way round, Credenza can be [added to Steam](Command-Line#launching-from-steam).
