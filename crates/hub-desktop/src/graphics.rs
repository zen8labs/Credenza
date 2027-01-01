//! The graphics cards that games can be drawn by, by what the kernel says (ADR-0118). None is opened, so that one
//! that sleeps goes on doing that.

use std::fs;
use std::path::{Path, PathBuf};

use hub_core::GraphicsCard;
use hub_players::graphics::Card;

use crate::hardware::{called, entries, is_graphics, read};

/// Where the names of all cards are, by their numbers.
const NAMES: [&str; 2] = ["usr/share/hwdata/pci.ids", "usr/share/misc/pci.ids"];

/// Those of the system in `root` that have a driver which can draw, in the order of their places.
pub fn cards(root: &Path) -> Vec<Card> {
    let mut places: Vec<_> = entries(&root.join("sys/class/drm"))
        .iter()
        .filter(|node| {
            let name = node.file_name().unwrap_or_default().to_string_lossy();
            name.starts_with("renderD")
        })
        .filter_map(|node| place_of(node))
        .collect();
    places.sort_by(|one, other| one.file_name().cmp(&other.file_name()));
    places.dedup();
    let names = NAMES.iter().find_map(|at| fs::read(root.join(at)).ok());
    let names = String::from_utf8_lossy(names.as_deref().unwrap_or_default());
    let mut cards: Vec<_> = places
        .iter()
        .filter_map(|place| card(place, &names))
        .collect();
    let all: Vec<_> = cards.iter().map(|card| card.shown.name.clone()).collect();
    for card in &mut cards {
        let GraphicsCard { id, name } = &mut card.shown;
        let is_alone = all.iter().filter(|other| *other == name).count() == 1;
        if name.is_empty() || !is_alone {
            *name = format!("{name} {id}").trim().into();
        }
    }
    cards
}

/// Where the card is that draws for `node`. Some have a device of their own in between.
fn place_of(node: &Path) -> Option<PathBuf> {
    let node = node.canonicalize().ok()?;
    let mut above = node.ancestors();
    let card = above.find(|folder| is_graphics(&read(folder, "class")))?;
    Some(card.into())
}

fn card(place: &Path, names: &str) -> Option<Card> {
    let number = |name: &str| Some(read(place, name).strip_prefix("0x")?.to_owned());
    let (maker, model) = (number("vendor")?, number("device")?);
    let driver = place.join("driver").canonicalize();
    Some(Card {
        shown: GraphicsCard {
            id: place.file_name()?.to_string_lossy().into(),
            name: name_in(names, &maker, &model),
        },
        model: format!("{maker}:{model}"),
        is_nvidias: driver.is_ok_and(|driver| driver.ends_with("nvidia")),
    })
}

/// What a card is called in the list `names`, where the models of a maker are below it and further in.
fn name_in(names: &str, maker: &str, model: &str) -> String {
    let mut lines = names.lines();
    let maker = lines.find_map(|line| line.strip_prefix(maker)?.strip_prefix("  "));
    if maker.is_none() {
        return String::new();
    }
    let mut models = lines.take_while(|line| line.starts_with(['\t', '#']));
    let model = models.find_map(|line| {
        let line = line.strip_prefix('\t')?;
        line.strip_prefix(model)?.strip_prefix("  ")
    });
    called(maker, model)
}

#[cfg(all(test, unix))]
mod tests {
    use std::os::unix::fs::symlink;

    use super::*;

    const LIST: &str = "# All\n1002  Advanced Micro Devices, Inc. [AMD/ATI]\n\t1fb8  Not this\n\
        10de  NVIDIA Corporation\n\t1fb8  TU117GLM [Quadro T2000]\n\t\t1028 097e  Of a notebook\n\
        \t2684  AD102 [GeForce RTX 4090]\n8086  Intel Corporation\n\t9bc4  CometLake-H GT2 [UHD Graphics]\n";

    struct Machine(PathBuf);

    impl Machine {
        fn new(name: &str) -> Self {
            let folder = format!("hub-graphics-{name}-{}", std::process::id());
            let root = std::env::temp_dir().join(folder);
            fs::create_dir_all(root.join("sys/class/drm")).unwrap();
            fs::create_dir_all(root.join("usr/share/hwdata")).unwrap();
            fs::write(root.join("usr/share/hwdata/pci.ids"), LIST).unwrap();
            Self(root)
        }

        /// A card with a `driver`, and with that the node `draws`, if it can, which is in `within` it.
        fn card(
            &self,
            id: &str,
            [maker, model]: [&str; 2],
            driver: &str,
            within: &str,
            draws: Option<&str>,
        ) {
            let place = self.0.join("sys/devices").join(id);
            fs::create_dir_all(&place).unwrap();
            for (name, value) in [("class", "030000"), ("vendor", maker), ("device", model)] {
                fs::write(place.join(name), format!("0x{value}\n")).unwrap();
            }
            let drivers = self.0.join("sys/drivers").join(driver);
            fs::create_dir_all(&drivers).unwrap();
            symlink(drivers, place.join("driver")).unwrap();
            if let Some(draws) = draws {
                let node = place.join(within).join(draws);
                fs::create_dir_all(&node).unwrap();
                symlink(node, self.0.join("sys/class/drm").join(draws)).unwrap();
            }
        }

        fn shown(&self) -> Vec<String> {
            let cards = cards(&self.0).into_iter();
            cards
                .map(|it| {
                    let GraphicsCard { id, name } = it.shown;
                    format!("{id} {} {} {name}", it.model, it.is_nvidias)
                })
                .collect()
        }
    }

    impl Drop for Machine {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn those_that_can_draw_are_there_to_choose_from() {
        let machine = Machine::new("two");
        let nvidia = ["10de", "1fb8"];
        machine.card("0000:01:00.0", nvidia, "nvidia", "drm", Some("renderD128"));
        let intel = ["8086", "9bc4"];
        machine.card("0000:00:02.0", intel, "i915", "drm", Some("renderD129"));
        machine.card("0000:02:00.0", ["10de", "2684"], "vfio-pci", "drm", None);
        assert_eq!(
            machine.shown(),
            [
                "0000:00:02.0 8086:9bc4 false Intel UHD Graphics",
                "0000:01:00.0 10de:1fb8 true NVIDIA Quadro T2000",
            ]
        );
    }

    #[test]
    fn two_that_are_called_the_same_say_where_they_are() {
        let machine = Machine::new("same");
        let card = |id, model, node| machine.card(id, model, "nouveau", "virtio0/drm", Some(node));
        card("0000:01:00.0", ["10de", "2684"], "renderD128");
        card("0000:02:00.0", ["10de", "2684"], "renderD129");
        card("0000:03:00.0", ["1af4", "1050"], "renderD130");
        assert_eq!(
            machine.shown(),
            [
                "0000:01:00.0 10de:2684 false NVIDIA GeForce RTX 4090 0000:01:00.0",
                "0000:02:00.0 10de:2684 false NVIDIA GeForce RTX 4090 0000:02:00.0",
                "0000:03:00.0 1af4:1050 false 0000:03:00.0",
            ]
        );
    }
}
