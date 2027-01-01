Credenza does not need a desktop. Started from a text console, it takes over the whole screen and manages displays, sound, networks and Bluetooth itself.

The easiest way to get this is the [bootable image](Bootable-Image). This page is about your own Linux system, and about the settings that only exist without a desktop.

> [!NOTE]
> So far this has only been tested on Fedora 44 in virtual machines.

- [Setting it up](#setting-it-up)
- [Leaving and turning off](#leaving-and-turning-off)
- [Displays](#displays)
- [Input](#input)
- [Sound](#sound)
- [Network and Bluetooth](#network-and-bluetooth)
- [Limits](#limits)

## Setting it up

You need:

- Linux with systemd
- Mesa, `libseat` and `libinput`
- PipeWire with WirePlumber, for sound
- NetworkManager and BlueZ, for the network and Bluetooth settings
- Credenza [built from source](https://github.com/zen8labs/Credenza/blob/main/DEVELOPMENT.md). The Flatpak only runs on a desktop

Log in on a console of the computer itself, not over SSH, and run:

```sh
hub-desktop
```

This is the program that packages install as `credenza`.

## Leaving and turning off

Press **B** on Home. **Leave** returns to the console, and ends whatever is still running. **Restart computer** and **Turn off computer** are there if your user may do that without a password.

Ctrl+Alt+F1 to F12 switch to another console. Credenza keeps running.

## Displays

Credenza uses one display at a time: an external one if there is any, or else the built-in one, in its preferred resolution. You can connect and disconnect displays at any time.

**Settings › Display** changes the display, resolution and refresh rate. A change is undone after 15 seconds unless you confirm it. Credenza remembers it for each display.

**Variable refresh rate** has the display follow the frames of games and videos (FreeSync, G-Sync Compatible, HDMI VRR). It is off by default, and only listed if your display supports it. If the picture flickers, turn it off there, or with `credenza config unset display.variable`. It has not been tried on real displays yet.

**HDR** shows HDR10 and HLG videos in HDR. It is off by default, and only listed if your display and graphics card support it. The display switches to HDR when such a video starts and back when it ends, and may go dark for a moment each time. Everything else stays in SDR. If the picture is wrong, turn it off there, or with `credenza config unset display.hdr`. It has not been tried on real displays yet.

- With a [filter](Emulators-and-Settings#filters), videos are shown in SDR.
- Recordings and screenshots are always in SDR.
- A running recording ends, and is saved, when the resolution changes.
- With two graphics cards, the one your display is connected to does all the work. Connect the display to the faster one, or have only [games](Emulators-and-Settings#graphics-card) run on that. Credenza restarts to switch between them.

## Input

**Settings › Input** has the keyboard layout and repeat rate, and the speed, scrolling, acceleration and handedness of the mouse. For gamepads, see [Controls](Controls#setting-up-a-gamepad).

## Sound

**Settings › Sound** controls the whole system: output, volume and microphone. Credenza remembers which device you prefer and returns to it when it is connected again. If the output is disconnected, the sound moves to another one, and music pauses.

## Network and Bluetooth

- **Settings › Network** joins Wi-Fi networks. NetworkManager keeps the passwords; Credenza does not store them. Enterprise networks, which need a user name or certificate, cannot be joined here.
- **Settings › Bluetooth** searches for devices while the page is open. When pairing a keyboard, type the code that is shown on it.

To detect networks with a login page, NetworkManager must have its connectivity check turned on. On Fedora, that is the package `NetworkManager-config-connectivity-fedora`.

## Limits

- No suspend, and the display is not turned off when idle.
- Programs that only support X11 cannot be shown.
- Only one display at a time.
- Emulated games are never shown in HDR.
- Two external graphics cards in one computer are not supported.

If something goes wrong, see [Troubleshooting](Troubleshooting#without-a-desktop).
