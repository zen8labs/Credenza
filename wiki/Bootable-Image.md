The bootable image turns a PC into a dedicated Credenza box: it starts straight into the library, with no desktop and no password. It contains Fedora Linux and Credenza, and little else.

If your computer already has a desktop, [install the Flatpak](Installation) instead.

> [!WARNING]
> Writing the image erases the whole target drive, including every system and file on it.

> [!NOTE]
> The image is experimental. So far it has only been tested in virtual machines, and there is no download yet: you have to [build it](#building-the-image).

- [Requirements](#requirements)
- [Building the image](#building-the-image)
- [Writing it to a drive](#writing-it-to-a-drive)
- [First start](#first-start)
- [Adding content](#adding-content)
- [Updates](#updates)
- [Video and graphics support](#video-and-graphics-support)
- [Command line and recovery](#command-line-and-recovery)
- [Licenses](#licenses)

## Requirements

| | |
|---|---|
| Processor | 64-bit (x86-64) |
| Firmware | UEFI, as in most computers since about 2012 |
| Graphics | Intel, AMD, or NVIDIA from GeForce GTX 16 and RTX on, which need a [driver](#nvidia). Not tried on a real NVIDIA card yet. Older NVIDIA cards show a picture, but without acceleration: enough for videos and older games at most |
| Memory | 4 GB |
| Drive | 16 GB or more. An SSD is recommended |

## Building the image

On any Linux computer with `podman`, `git` and `make`:

```sh
git clone https://github.com/zen8labs/Credenza.git && cd Credenza
make image
```

The result is `target/image/credenza-<version>-x86_64.img.xz`. Nothing is installed on your computer.

To try it in a virtual machine first, run `make vm`.

## Writing it to a drive

1. Connect the target drive: an SSD in a USB enclosure, or a fast USB stick. Disconnect every other drive you do not want to lose.
2. Write the `.img.xz` file to it with [balenaEtcher](https://etcher.balena.io) or [Rufus](https://rufus.ie). There is no need to unpack it.

   On Linux you can also use the terminal. `/dev/<drive>` is the name of the whole drive in the output of `lsblk`:

   ```sh
   xz -dc credenza-<version>-x86_64.img.xz | sudo dd of=/dev/<drive> bs=4M oflag=direct status=progress
   ```
3. If Windows offers to format the drive afterwards, decline. If macOS says it cannot read it, choose **Eject**.
4. Start the target computer from the drive. On most computers, hold F12, F11, F8 or Esc right after turning it on to choose one.

The first start expands the system to the full size of the drive. Never connect two drives with the same image at once: the system cannot tell them apart.

## First start

Credenza asks for the keyboard layout, network, time zone, display and sound. Skip what is already right and choose **Start**. Everything is also in **Settings**.

Once there is a network, it downloads the emulators, the browser and a video codec, about 700 MB. You can use it in the meantime.

## Adding content

Plug in a USB drive. It is mounted automatically.

- **Copy from it** with **Settings › Utilities › Files**.
- **Keep the files on it:** open **Settings › Library**, pick a content type, choose **Add a folder** and select the drive. Its content reappears whenever the drive is connected.
- **Remove it safely** with **Settings › Utilities › Take out …**, and wait for the confirmation.

## Updates

Choose **Settings › Utilities › Update the system** to look for updates of Credenza and the system, again to install them, and once more to restart. You can keep playing while it installs.

- Updates are installed to a copy of the system, so a power failure cannot break it.
- If Credenza does not start after an update, the computer goes back to the previous version by itself. If the screen stays black for several minutes, turn it off and on again.
- **Undo the last update** goes back by hand.

Your content, settings, networks and paired gamepads are kept in every case.

## Video and graphics support

| | |
|---|---|
| H.264, AV1, VP9 | Supported. H.264 uses the OpenH264 Video Codec provided by Cisco Systems, Inc., which is downloaded from Cisco. It can be turned off in **Settings › Video** |
| H.265 (HEVC) | Not supported |
| [Recording the screen](Captures) | Needs a graphics card that encodes H.264 |

**Settings › Utilities › Hardware** shows what the computer has, whether the screen can be recorded, and what lacks a driver.

### NVIDIA

The image does not contain the NVIDIA driver, which is proprietary. Until it is installed, there is a picture without acceleration.

1. Connect the computer to a network. Credenza asks once whether to install the driver, from [RPM Fusion](https://rpmfusion.org). Later it is in **Settings › Utilities › Hardware**.
2. The download is about 580 MB, and the driver needs 4 GB of free space. The installation takes several minutes. You can keep playing meanwhile.
3. Restart when Credenza asks. If the driver does not work, the computer goes back to how it was.

- Secure Boot must be turned off in the firmware settings of the computer. **Hardware** shows if it is in the way.
- An [update](#updates) that brings a new Linux kernel waits until the driver works with it. Credenza then says *Not out for this version yet*.
- GeForce GTX 10 and older are not supported by this driver.

See [Running Without a Desktop](Running-Without-a-Desktop) for displays, sound, networks and Bluetooth, which work the same on the image.

## Command line and recovery

Press **B** on Home to leave, restart or turn off. **Leave** opens a command line as the user `credenza`; type `exit` to return. If Credenza fails, you get the same command line, with a hint where to look for the reason.

If the screen stays empty, press F4 a few times while the computer starts, and choose **Before the last update**.

No account has a password, so nobody can become `root` from the command line, and no service listens on the network. For a root shell, open the same F4 menu, press `e`, add `init=/bin/bash` to the line that begins with `linux`, and press Ctrl+X. Anyone with physical access can do this.

## Licenses

The image consists of unmodified Fedora packages, drivers from [RPM Fusion](https://rpmfusion.org), and Credenza. It is not made or supported by the Fedora Project. The licenses are in `/usr/share/licenses`, and the sources in the [Fedora package repositories](https://src.fedoraproject.org).
