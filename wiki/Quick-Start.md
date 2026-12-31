From a fresh install to the first game in five steps.

## 1. Put your files where Credenza looks

Credenza scans these folders if they exist:

| Content | Folders |
|---|---|
| Games | `~/ROMs`, `~/roms`, `~/Emulation/roms`, `~/RetroPie/roms` |
| Video | Your Videos folder |
| Music | Your Music folder |
| Comics | `~/Comics`, `~/Documents/Comics` |
| Photos | Your Pictures folder |

Games go in **one folder per console**, such as `~/ROMs/snes` or `~/ROMs/ps2`. See [Supported Systems](Supported-Systems) for all folder names.

Keep your files somewhere else? Open **Settings › Library**, pick a content type and choose **Add a folder**. Folders you add there replace the usual ones for that type.

## 2. Start Credenza

The library is scanned at every start. If you add files while Credenza is running, choose **Settings › Library › Scan again**.

On the very first start, Credenza downloads five emulators, the free BIOS files and a browser in the background. **Settings › Games › Emulators** shows the progress. You can already play everything that runs in RetroArch, which is included.

## 3. Connect a gamepad

Plug it in or pair it. Most gamepads work right away. If yours is listed as *Not recognized*, open **Settings › Input › Gamepads**, select it and choose **Assign buttons**.

While a gamepad is connected, Credenza ignores the keyboard and mouse.

## 4. Play something

| Button | |
|---|---|
| D-pad or left stick | Move |
| **A** | Open |
| **B** | Back |
| **LB**, **RB** | Previous and next tab |
| **Start** | Search |
| **Select** | Menu of the focused item |
| **Select + Start**, twice | Quit whatever is running |

If a console needs a BIOS that is missing, Credenza asks for the folder it is in. See [BIOS Files](BIOS-Files).

## 5. Get covers and descriptions

Credenza reads the artwork and metadata that is already next to your files. To look up the rest, turn on **Settings › Library › Online metadata**. It is off by default, because titles from your library are sent to the services it asks.

## Where to go next

- [Adding Your Content](Adding-Your-Content): naming files so that they are recognized
- [Controls](Controls): every button and key
- [Themes](Themes): change the look of each tab
- [Decorated Mode and Overlay](Decorated-Mode-and-Overlay): bezels, music and a browser over a game
