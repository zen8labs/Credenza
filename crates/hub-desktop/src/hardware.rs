//! What the machine is made of, by what the kernel says (ADR-0102).

use std::fs;
use std::path::{Path, PathBuf};

use hub_core::{Part, PartKind, PartState};

use crate::own_screen;

/// What there is, where Hub is all there is. A desktop has its own ways to show that.
pub fn look() -> Vec<Part> {
    if !own_screen::is_all_there_is() {
        return Vec::new();
    }
    let root = Path::new("/");
    let mut parts = parts(root);
    if own_screen::is_by_processor() {
        let working = parts
            .iter_mut()
            .filter(|part| part.kind == PartKind::Graphics && part.state == PartState::Works);
        working.for_each(|part| part.state = PartState::Replaced);
    }
    parts
}

/// The parts of the system in `root` that Hub can make use of, whether they have a driver or not.
fn parts(root: &Path) -> Vec<Part> {
    let cards = pci_devices(root).into_iter().filter_map(|card| {
        let kind = kind_of_card(&read(&card, "class"))?;
        let id = card.file_name()?.to_string_lossy().into_owned();
        let known = fs::read_to_string(root.join(format!("run/udev/data/+pci:{id}")));
        Some(part(&card, kind, name_of_card(&known.unwrap_or_default())))
    });
    let plugged = entries(&root.join("sys/bus/usb/devices"));
    let plugged = plugged.into_iter().filter_map(|interface| {
        let class = [
            "bInterfaceClass",
            "bInterfaceSubClass",
            "bInterfaceProtocol",
        ];
        let has_driver = interface.join("driver").exists();
        let kind = match &class.map(|name| read(&interface, name)).join("/")[..] {
            "e0/01/01" => PartKind::Bluetooth,
            // Whoever made it wrote a driver for it, which is not there.
            class if class.starts_with("ff/") && !has_driver => PartKind::Other,
            _ => return None,
        };
        let whole = interface.canonicalize().ok()?.parent()?.to_path_buf();
        Some(part(&interface, kind, read(&whole, "product")))
    });
    let mut parts: Vec<_> = cards.chain(plugged).collect();
    parts.sort_by(|one, other| (one.kind, &one.name).cmp(&(other.kind, &other.name)));
    // Some are there several times.
    parts.dedup();
    parts
}

fn part(at: &Path, kind: PartKind, name: String) -> Part {
    let state = match at.join("driver").exists() {
        true => PartState::Works,
        false => PartState::NoDriver,
    };
    Part { kind, name, state }
}

/// All that is on the PCI bus of the system in `root`.
pub fn pci_devices(root: &Path) -> Vec<PathBuf> {
    entries(&root.join("sys/bus/pci/devices"))
}

/// Whether that is the class of a graphics card.
pub fn is_graphics(class: &str) -> bool {
    kind_of_card(class) == Some(PartKind::Graphics)
}

/// What a card with this class of PCI is for.
fn kind_of_card(class: &str) -> Option<PartKind> {
    match class.get(..6)? {
        "0x0300" | "0x0302" | "0x0380" => Some(PartKind::Graphics),
        "0x0401" | "0x0403" => Some(PartKind::Sound),
        "0x0200" => Some(PartKind::Cable),
        "0x0280" => Some(PartKind::Wifi),
        _ => None,
    }
}

/// How a card is sold, by what udev `knows` about it: "Intel Corporation" and "CometLake-H GT2 [UHD
/// Graphics]" are "Intel UHD Graphics".
fn name_of_card(knows: &str) -> String {
    let said = |name: &str| {
        let mut lines = knows.lines();
        lines.find_map(|line| {
            line.strip_prefix("E:")?
                .strip_prefix(name)?
                .strip_prefix('=')
        })
    };
    called(
        said("ID_VENDOR_FROM_DATABASE"),
        said("ID_MODEL_FROM_DATABASE"),
    )
}

/// How a card is sold that is listed as this `model` by this `maker`.
pub fn called(maker: Option<&str>, model: Option<&str>) -> String {
    let within = |text: &str| Some(text.split_once('[')?.1.split_once(']')?.0.to_owned());
    let maker = maker.map(|maker| {
        let word = maker.split([' ', ',']).next().unwrap_or(maker);
        within(maker).unwrap_or_else(|| word.into())
    });
    let model = model.map(|model| within(model).unwrap_or_else(|| model.into()));
    let words: Vec<_> = maker.into_iter().chain(model).collect();
    words.join(" ")
}

pub fn entries(folder: &Path) -> Vec<PathBuf> {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    entries.map(|entry| entry.path()).collect()
}

/// What the kernel says in the file `name`, or nothing.
pub fn read(folder: &Path, name: &str) -> String {
    let said = fs::read_to_string(folder.join(name)).unwrap_or_default();
    said.trim().into()
}

#[cfg(all(test, unix))]
mod tests {
    use std::os::unix::fs::symlink;

    use super::*;

    /// A system with these cards, each with its class, driver, maker and model.
    struct System(PathBuf);

    impl System {
        fn new(name: &str) -> Self {
            let folder = format!("hub-hardware-{name}-{}", std::process::id());
            Self(std::env::temp_dir().join(folder))
        }

        fn write(&self, path: &str, contents: &str) {
            let path = self.0.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, contents).unwrap();
        }

        fn drive(&self, device: &str) {
            let driver = self.0.join("sys/drivers/some");
            fs::create_dir_all(&driver).unwrap();
            symlink(driver, self.0.join(device).join("driver")).unwrap();
        }

        fn card(&self, id: &str, class: &str, has_driver: bool, maker: &str, model: &str) {
            let at = format!("sys/bus/pci/devices/{id}");
            self.write(&format!("{at}/class"), &format!("{class}\n"));
            let known = format!(
                "I:1\nE:ID_VENDOR_FROM_DATABASE={maker}\nE:ID_MODEL_FROM_DATABASE={model}\n"
            );
            self.write(&format!("run/udev/data/+pci:{id}"), &known);
            if has_driver {
                self.drive(&at);
            }
        }

        /// A part of a device that is plugged in.
        fn plugged(&self, id: &str, class: [&str; 3], has_driver: bool, product: &str) {
            let whole = format!("sys/devices/{id}");
            self.write(&format!("{whole}/product"), &format!("{product}\n"));
            let part = format!("{whole}/{id}:1.0");
            let names = [
                "bInterfaceClass",
                "bInterfaceSubClass",
                "bInterfaceProtocol",
            ];
            for (name, value) in names.into_iter().zip(class) {
                self.write(&format!("{part}/{name}"), &format!("{value}\n"));
            }
            if has_driver {
                self.drive(&part);
            }
            let all = self.0.join("sys/bus/usb/devices");
            fs::create_dir_all(&all).unwrap();
            symlink(self.0.join(&part), all.join(format!("{id}:1.0"))).unwrap();
        }

        fn shown(&self) -> Vec<String> {
            let parts = parts(&self.0).into_iter();
            let shown = parts.map(|it| format!("{:?} {} {:?}", it.kind, it.name, it.state));
            shown.collect()
        }
    }

    impl Drop for System {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn cards_are_told_by_what_they_are_for() {
        let system = System::new("cards");
        let intel = "Intel Corporation";
        system.card("0000:00:00.0", "0x060000", false, intel, "Host bridge");
        system.card(
            "0000:00:02.0",
            "0x030000",
            true,
            intel,
            "CometLake-H GT2 [UHD Graphics]",
        );
        system.card("0000:00:14.3", "0x028000", false, intel, "Wi-Fi 6 AX201");
        let nvidia = "NVIDIA Corporation";
        system.card(
            "0000:01:00.0",
            "0x030200",
            false,
            nvidia,
            "TU117GLM [Quadro T2000]",
        );
        let amd = "Advanced Micro Devices, Inc. [AMD/ATI]";
        system.card(
            "0000:02:00.1",
            "0x040300",
            true,
            amd,
            "Navi 21/23 HDMI/DP Audio Controller",
        );
        assert_eq!(
            system.shown(),
            [
                "Graphics Intel UHD Graphics Works",
                "Graphics NVIDIA Quadro T2000 NoDriver",
                "Sound AMD/ATI Navi 21/23 HDMI/DP Audio Controller Works",
                "Wifi Intel Wi-Fi 6 AX201 NoDriver",
            ]
        );
    }

    #[test]
    fn what_is_plugged_in_is_only_told_if_that_says_something() {
        let system = System::new("plugged");
        system.plugged("1-1", ["03", "01", "01"], true, "Keyboard");
        system.plugged("1-2", ["e0", "01", "01"], true, "Bluetooth Radio");
        system.plugged("1-3", ["ff", "ff", "ff"], false, "802.11ac NIC");
        system.plugged("1-4", ["ff", "5d", "01"], true, "Gamepad");
        let shown = [
            "Bluetooth Bluetooth Radio Works",
            "Other 802.11ac NIC NoDriver",
        ];
        assert_eq!(system.shown(), shown);
    }

    #[test]
    fn nothing_is_said_about_a_system_that_says_nothing() {
        assert!(System::new("nothing").shown().is_empty());
        assert_eq!(name_of_card(""), "");
    }
}
