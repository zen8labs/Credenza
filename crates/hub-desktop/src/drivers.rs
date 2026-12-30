//! Drivers that Fedora leaves out (ADR-0106): which of them this machine could use, and having them installed.

use std::cell::{Cell, RefCell};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};

use hub_core::{Driver, Drivers as Shown};
use hub_store::Settings;

use crate::hardware::{is_graphics, pci_devices, read};
use crate::{own_screen, system_update};

/// Where the packages of RPM Fusion put what makes videos.
const MAKES_VIDEOS: [(Driver, &str); 2] = [
    (Driver::IntelVideo, "usr/lib64/dri-nonfree/iHD_drv_video.so"),
    (
        Driver::AmdVideo,
        "usr/lib64/dri-freeworld/radeonsi_drv_video.so",
    ),
];

/// What of the driver of NVIDIA opens a card.
const NVIDIA_DRAWS: &str = "usr/lib64/gbm/nvidia-drm_gbm.so";
/// The first card, by its number, that the newest driver of NVIDIA is for: GeForce GTX 16 and RTX, and all since then.
const NVIDIA_SINCE: u32 = 0x1e02;
/// Whether Secure Boot is on, in the fifth byte.
const SECURE_BOOT: &str =
    "sys/firmware/efi/efivars/SecureBoot-8be4df61-93ca-11d2-aa0d-00e098032b8c";

/// The drivers, as far as the machine can be asked for them.
pub struct Drivers {
    /// Whether a graphics card can make videos, once that was tried.
    records: Cell<Option<bool>>,
    tried: RefCell<Option<Receiver<bool>>>,
    /// Whether the user had some installed.
    is_asked_for: Cell<bool>,
}

impl Drivers {
    /// Begins to find out, which takes a moment. On a desktop, that looks after all of this.
    pub fn look() -> Self {
        let (sender, tried) = channel();
        let is_ours = own_screen::is_all_there_is();
        if is_ours {
            // Nobody listens any more if Hub has ended.
            let look = move || {
                let _ = sender.send(hub_recorder::can_record());
            };
            let thread = std::thread::Builder::new().name("drivers".into());
            if let Err(error) = thread.spawn(look) {
                tracing::warn!(%error, "what the graphics card can do is not known");
            }
        }
        Self {
            records: Cell::default(),
            tried: RefCell::new(is_ours.then_some(tried)),
            is_asked_for: Cell::default(),
        }
    }

    /// Takes in what came of it. Returns whether something did.
    pub fn follow(&self) -> bool {
        let tried = self
            .tried
            .borrow()
            .as_ref()
            .and_then(|it| it.try_recv().ok());
        if let Some(records) = tried {
            tracing::info!(records, "looked whether the graphics card makes videos");
            self.records.set(Some(records));
            self.tried.replace(None);
        }
        tried.is_some()
    }

    /// How it is with them, for the interface.
    pub fn shown(&self, settings: &Settings) -> Shown {
        let records = self.records.get();
        let root = Path::new("/");
        // It is all asked for at once, so that waits until everything is known.
        let missing = records.map_or_else(Vec::new, |records| missing(root, records));
        Shown {
            is_refused: settings.refuses(&missing),
            missing,
            is_locked_out: records.is_some() && is_locked_out(root),
            is_asked_for: self.is_asked_for.get(),
            records,
        }
    }

    /// Has the machine install those that are `missing`. Returns why not.
    pub fn install(&self, missing: &[Driver]) -> Result<(), String> {
        system_update::ask_for_drivers(missing)?;
        self.is_asked_for.set(true);
        Ok(())
    }
}

/// Those that the graphics cards of the system in `root` could use and that are not there. Whether one of the cards
/// `records` was tried, and needs nothing for that then.
fn missing(root: &Path, records: bool) -> Vec<Driver> {
    let cards = graphics_cards(root);
    let is_there = |file: &str| fs::exists(root.join(file)).unwrap_or(false);
    let is_missing = |(driver, file): &(Driver, &str)| {
        let maker = match driver {
            Driver::IntelVideo => "0x8086",
            Driver::AmdVideo => "0x1002",
            Driver::Nvidia => return false,
        };
        cards.iter().any(|card| read(card, "vendor") == maker) && !is_there(file)
    };
    let videos = MAKES_VIDEOS.iter().filter(|_| !records);
    let videos = videos
        .filter(|it| is_missing(it))
        .map(|(driver, _)| *driver);
    let lacks_nvidia =
        cards.iter().any(|card| is_for_nvidia(card)) && !is_there(NVIDIA_DRAWS) && !is_secure(root);
    videos
        .chain(lacks_nvidia.then_some(Driver::Nvidia))
        .collect()
}

/// Whether a card of NVIDIA has no driver, and could only have one without Secure Boot: its module is built on this
/// machine, and nobody signed it.
fn is_locked_out(root: &Path) -> bool {
    let cards = graphics_cards(root);
    let mut idle = cards.iter().filter(|card| !card.join("driver").exists());
    is_secure(root) && idle.any(|card| is_for_nvidia(card))
}

/// Whether that is a card that the driver of NVIDIA is for.
fn is_for_nvidia(card: &Path) -> bool {
    let number = read(card, "device");
    let number = number
        .strip_prefix("0x")
        .map(|it| u32::from_str_radix(it, 16));
    read(card, "vendor") == "0x10de" && matches!(number, Some(Ok(number)) if number >= NVIDIA_SINCE)
}

fn is_secure(root: &Path) -> bool {
    let said = fs::read(root.join(SECURE_BOOT)).unwrap_or_default();
    said.get(4) == Some(&1)
}

fn graphics_cards(root: &Path) -> Vec<PathBuf> {
    let mut devices = pci_devices(root);
    devices.retain(|device| is_graphics(&read(device, "class")));
    devices
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A system in a folder.
    struct System(PathBuf);

    impl System {
        fn new(name: &str) -> Self {
            let folder = format!("hub-drivers-{name}-{}", std::process::id());
            Self(std::env::temp_dir().join(folder))
        }

        fn write(&self, path: &str, contents: &[u8]) {
            let path = self.0.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, contents).unwrap();
        }

        fn device(&self, at: &str, class: &str, vendor: &str, number: &str) {
            for (name, value) in [("class", class), ("vendor", vendor), ("device", number)] {
                let path = format!("sys/bus/pci/devices/{at}/{name}");
                self.write(&path, format!("{value}\n").as_bytes());
            }
        }
    }

    impl Drop for System {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    const SCREEN: &str = "0x030000";

    #[test]
    fn what_is_missing_is_for_the_cards_there_are() {
        let system = System::new("videos");
        let root = &system.0;
        // Its sound needs none of them.
        system.device("0000:00:1f.3", "0x040300", "0x8086", "0xa348");
        assert_eq!(missing(root, false), []);
        system.device("0000:00:02.0", SCREEN, "0x8086", "0x9bc4");
        assert_eq!(missing(root, false), [Driver::IntelVideo]);
        assert_eq!(missing(root, true), []);
        system.device("0000:03:00.0", SCREEN, "0x1002", "0x73bf");
        assert_eq!(missing(root, false), [Driver::IntelVideo, Driver::AmdVideo]);
        system.write("usr/lib64/dri-nonfree/iHD_drv_video.so", b"");
        assert_eq!(missing(root, false), [Driver::AmdVideo]);
    }

    #[test]
    fn nvidia_has_a_driver_for_newer_cards() {
        for (number, is_new) in [
            ("0x1b80", false), // GeForce GTX 1080
            ("0x1db6", false), // Tesla V100
            ("0x1e02", true),  // TITAN RTX
            ("0x1f82", true),  // GeForce GTX 1650
            ("0x1fb8", true),  // Quadro T2000
            ("0x2684", true),  // GeForce RTX 4090
            ("", false),
        ] {
            let system = System::new("nvidia");
            // Those of notebooks have no socket for a display, and are of another class.
            system.device("0000:01:00.0", "0x030200", "0x10de", number);
            system.device("0000:01:00.1", "0x040300", "0x10de", "0x10fa");
            let expected: &[Driver] = if is_new { &[Driver::Nvidia] } else { &[] };
            // Another card can make videos.
            assert_eq!(missing(&system.0, true), expected, "{number}");
        }
        let system = System::new("nvidia-there");
        system.device("0000:01:00.0", SCREEN, "0x10de", "0x1fb8");
        system.write(NVIDIA_DRAWS, b"");
        assert_eq!(missing(&system.0, true), []);
    }

    #[test]
    fn secure_boot_is_in_the_way_of_nvidia_only() {
        let system = System::new("secure");
        let root = &system.0;
        system.device("0000:00:02.0", SCREEN, "0x8086", "0x9bc4");
        system.write(SECURE_BOOT, &[6, 0, 0, 0, 1]);
        assert!(!is_locked_out(root));
        system.device("0000:01:00.0", SCREEN, "0x10de", "0x1fb8");
        assert!(is_locked_out(root));
        assert_eq!(missing(root, false), [Driver::IntelVideo]);
        // It is there, and was turned on later.
        system.write(NVIDIA_DRAWS, b"");
        assert!(is_locked_out(root));
        system.write(SECURE_BOOT, &[6, 0, 0, 0, 0]);
        assert!(!is_locked_out(root));
        // Its module has a signature that the computer takes.
        system.write(SECURE_BOOT, &[6, 0, 0, 0, 1]);
        fs::create_dir_all(root.join("sys/bus/pci/devices/0000:01:00.0/driver")).unwrap();
        assert!(!is_locked_out(root));
    }
}
