//! Which graphics card does the work (ADR-0105): the one that a display is plugged into. What the kernel says
//! about all of them is read from a folder, without opening any, so that one that sleeps goes on doing that.

use std::cmp::Reverse;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use hub_pipe::compositor::Display;

use crate::displays::is_built_in;
use crate::edid;

/// Where the kernel has them.
pub const PLACE: &str = "/sys/class/drm";
/// How the driver of a picture that the firmware left ends. It is no card, and is gone once the driver of
/// that is there.
const OF_FIRMWARE: &str = "-framebuffer";
/// For how long after the machine started the driver of a card may still come.
const DRIVER_WITHIN: Duration = Duration::from_secs(20);

/// A graphics card.
#[derive(Clone, PartialEq, Debug)]
pub struct Card {
    /// What the kernel calls it, such as `card0`.
    pub name: String,
    /// Whether it is only what the firmware left.
    is_of_firmware: bool,
    /// Whether it is a part of the processor, as far as its place says that.
    is_in_processor: bool,
    /// How much memory it has of its own, if its driver tells.
    memory: Option<u64>,
    /// What is connected to it. How these can show something is only known once it is opened.
    pub displays: Vec<Display>,
}

impl Card {
    /// Finds out about the one with this `name`.
    pub fn read(place: &Path, name: &str) -> Self {
        let device = place.join(name).join("device");
        let last = |path: PathBuf| {
            let path = fs::canonicalize(path).ok()?;
            Some(path.file_name()?.to_string_lossy().into_owned())
        };
        let driver = last(device.join("driver"));
        let memory = fs::read_to_string(device.join("mem_info_vram_total"));
        Self {
            name: name.into(),
            is_of_firmware: driver.is_some_and(|driver| driver.ends_with(OF_FIRMWARE)),
            // Any that is plugged in is behind a bridge, and so on another bus. The one in a processor of AMD is
            // too, and is told by its memory.
            is_in_processor: last(device).is_some_and(|at| at.split(':').nth(1) == Some("00")),
            memory: memory.ok().and_then(|bytes| bytes.trim().parse().ok()),
            displays: displays(place, name),
        }
    }

    fn has(&self, display: Option<&str>) -> bool {
        display.is_some_and(|id| self.displays.iter().any(|display| display.id == id))
    }
}

/// Puts the best first: the one with the `chosen` display, then any with a display. Of several, one that is
/// plugged in is before the one in the processor.
pub fn sort(cards: &mut [Card], chosen: Option<&str>) {
    cards.sort_by_cached_key(|card| {
        let is_dark = card.displays.is_empty();
        let own = (
            card.is_in_processor,
            card.memory.is_some(),
            Reverse(card.memory),
        );
        let name = card.name.clone();
        (!card.has(chosen), is_dark, card.is_of_firmware, own, name)
    });
}

/// Whether a better one than the `first` may still come, this long after the machine started.
pub fn is_early(first: Option<&Card>, since_start: Duration) -> bool {
    first.is_none_or(|card| card.is_of_firmware) && since_start < DRIVER_WITHIN
}

/// Whether what is to show is at another card than the one with this `name`. `cards` are in their order.
pub fn is_elsewhere(cards: &[Card], name: &str) -> bool {
    let first = cards.first();
    first.is_some_and(|card| card.name != name && !card.displays.is_empty())
}

/// What is connected to the card with this `name`, by where it is.
fn displays(place: &Path, name: &str) -> Vec<Display> {
    let before = format!("{name}-");
    let folders = fs::read_dir(place).into_iter().flatten().flatten();
    let connected = folders.filter_map(|folder| {
        let port = folder.file_name().to_str()?.strip_prefix(&before)?.into();
        let status = fs::read_to_string(folder.path().join("status")).ok()?;
        let edid = fs::read(folder.path().join("edid")).ok();
        (status.trim() == "connected").then(|| display(port, edid.as_deref()))
    });
    let mut all: Vec<_> = connected.collect();
    all.sort_by(|one, other| one.port.cmp(&other.port));
    tell_apart(all.iter_mut());
    all
}

/// The display at this `port`, which says this of itself. How it can show something is not known here.
pub fn display(port: String, edid: Option<&[u8]>) -> Display {
    let (id, name) = match edid.and_then(edid::read) {
        Some(said) if said.has_serial => (said.id, said.name),
        // Two of the same model are told apart by where they are.
        Some(said) => (format!("{}@{port}", said.id), said.name),
        None => (port.clone(), None),
    };
    Display {
        id,
        name: name.unwrap_or_else(|| port.clone()),
        built_in: is_built_in(&port),
        port,
        modes: Vec::new(),
        other_card: false,
        variable: false,
        hdr: false,
    }
}

/// Has each of them be known by something else. Some makers give all of a model the same serial number.
pub fn tell_apart<'a>(displays: impl Iterator<Item = &'a mut Display>) {
    let mut known: Vec<String> = Vec::new();
    for display in displays {
        if known.contains(&display.id) {
            display.id = format!("{}@{}", display.id, display.port);
        }
        known.push(display.id.clone());
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;

    use super::*;

    /// A machine in a folder.
    struct Machine(PathBuf);

    impl Machine {
        fn new(name: &str) -> Self {
            let place =
                std::env::temp_dir().join(format!("hub-cards-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&place);
            fs::create_dir_all(&place).unwrap();
            Self(place)
        }

        /// Puts a card at this place in the machine, with displays at these ports.
        fn card(&self, name: &str, (at, driver): (&str, &str), ports: &[(&str, bool)]) -> &Self {
            let (device, driver) = (self.0.join(at), self.0.join("drivers").join(driver));
            for folder in [&device, &driver, &self.0.join(name)] {
                fs::create_dir_all(folder).unwrap();
            }
            symlink(&driver, device.join("driver")).unwrap();
            symlink(&device, self.0.join(name).join("device")).unwrap();
            for (port, is_connected) in ports {
                let port = self.0.join(format!("{name}-{port}"));
                fs::create_dir_all(&port).unwrap();
                let status = if *is_connected {
                    "connected\n"
                } else {
                    "disconnected\n"
                };
                fs::write(port.join("status"), status).unwrap();
                fs::write(port.join("edid"), "").unwrap();
            }
            self
        }

        fn memory(&self, at: &str, bytes: &str) -> &Self {
            fs::write(self.0.join(at).join("mem_info_vram_total"), bytes).unwrap();
            self
        }

        fn sorted(&self, names: &[&str], chosen: Option<&str>) -> Vec<Card> {
            let cards = names.iter().map(|name| Card::read(&self.0, name));
            let mut cards: Vec<_> = cards.collect();
            sort(&mut cards, chosen);
            cards
        }

        fn best(&self, names: &[&str], chosen: Option<&str>) -> String {
            self.sorted(names, chosen).remove(0).name
        }
    }

    impl Drop for Machine {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    const INTEL: (&str, &str) = ("0000:00:02.0", "i915");
    const NVIDIA: (&str, &str) = ("0000:01:00.0", "nvidia");
    const BOTH: [&str; 2] = ["card0", "card1"];

    #[test]
    fn the_card_with_the_display_does_the_work() {
        let machine = Machine::new("one");
        machine.card("card0", INTEL, &[("HDMI-A-1", true)]);
        machine.card("card1", NVIDIA, &[("HDMI-A-2", false), ("DP-1", false)]);
        assert_eq!(machine.best(&BOTH, None), "card0");
        // The one that is chosen is not there now.
        assert_eq!(machine.best(&BOTH, Some("DP-1")), "card0");
    }

    #[test]
    fn of_two_with_displays_it_is_the_chosen_one_or_the_one_that_is_plugged_in() {
        let machine = Machine::new("two");
        machine.card("card0", INTEL, &[("eDP-1", true)]);
        machine.card("card1", NVIDIA, &[("HDMI-A-1", true)]);
        assert_eq!(machine.best(&BOTH, None), "card1");
        assert_eq!(machine.best(&BOTH, Some("eDP-1")), "card0");
        assert_eq!(machine.best(&BOTH, Some("HDMI-A-1")), "card1");
        let cards = machine.sorted(&BOTH, None);
        let port = |card: &Card| (card.displays[0].port.clone(), card.displays[0].built_in);
        assert_eq!(port(&cards[0]), ("HDMI-A-1".into(), false));
        assert_eq!(port(&cards[1]), ("eDP-1".into(), true));
    }

    #[test]
    fn the_one_in_a_processor_of_amd_has_less_memory() {
        let machine = Machine::new("amd");
        let on = [("DP-1", true)];
        machine.card("card0", ("0000:04:00.0", "amdgpu"), &on);
        machine.memory("0000:04:00.0", "536870912\n");
        machine.card("card1", ("0000:03:00.0", "amdgpu"), &on);
        machine.memory("0000:03:00.0", "17163091968\n");
        machine.card("card2", NVIDIA, &on);
        assert_eq!(machine.best(&BOTH, None), "card1");
        // NVIDIA does not tell, and makes none that are in a processor.
        assert_eq!(machine.best(&["card0", "card2"], None), "card2");
    }

    #[test]
    fn what_the_firmware_left_is_for_when_no_driver_comes() {
        let machine = Machine::new("firmware");
        let left = ("simple-framebuffer.0", "simple-framebuffer");
        machine.card("card0", left, &[("Unknown-1", true)]);
        let early = Duration::from_secs(3);
        let only = machine.sorted(&["card0"], None);
        assert!(is_early(only.first(), early));
        assert!(is_early(None, early));
        assert!(!is_early(only.first(), DRIVER_WITHIN));

        // Another card has a driver, but the display is not there.
        machine.card("card1", INTEL, &[("HDMI-A-1", false)]);
        let dark = machine.sorted(&BOTH, None);
        assert_eq!(dark[0].name, "card0");
        assert!(is_early(dark.first(), early));
        fs::write(machine.0.join("card1-HDMI-A-1/status"), "connected").unwrap();
        let lit = machine.sorted(&BOTH, None);
        assert_eq!(lit[0].name, "card1");
        assert!(!is_early(lit.first(), early));
    }

    #[test]
    fn it_is_elsewhere_only_if_there_is_a_display() {
        let machine = Machine::new("elsewhere");
        machine.card("card0", INTEL, &[("HDMI-A-1", true)]);
        machine.card("card1", NVIDIA, &[("DP-1", true)]);
        assert!(is_elsewhere(&machine.sorted(&BOTH, None), "card0"));
        assert!(!is_elsewhere(&machine.sorted(&BOTH, None), "card1"));
        assert!(!is_elsewhere(
            &machine.sorted(&BOTH, Some("HDMI-A-1")),
            "card0"
        ));
        // A television that is turned off is no reason to go anywhere.
        for port in ["card0-HDMI-A-1", "card1-DP-1"] {
            fs::write(machine.0.join(port).join("status"), "disconnected").unwrap();
        }
        assert!(!is_elsewhere(&machine.sorted(&BOTH, None), "card0"));
    }

    #[test]
    fn two_that_call_themselves_the_same_are_told_apart() {
        let mut two = ["DP-1", "DP-2"].map(|port| display(port.into(), None));
        two.iter_mut()
            .for_each(|display| display.id = "SAM-1".into());
        tell_apart(two.iter_mut());
        assert_eq!(two.map(|display| display.id), ["SAM-1", "SAM-1@DP-2"]);
    }
}
