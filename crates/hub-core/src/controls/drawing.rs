//! The gamepads of the consoles as they are drawn (ADR-0065).
//!
//! What cannot be pressed is an SVG in `bodies`. The buttons are in the modules of the makers, as
//! focus goes from one to the next by where they are. All is on a sheet of [`Drawing::WIDTH`] by
//! [`Drawing::HEIGHT`].

mod atari;
mod device;
mod handhelds;
mod nintendo;
mod other;
mod sega;
mod sony;

use std::f32::consts::PI;
use std::fmt::Write;

use hub_traits::{Control, Way};

use crate::system::System;

pub use device::{Device, Pressed};
pub use handhelds::Handheld;

/// The gamepad of a console.
#[derive(PartialEq, Eq, Debug)]
pub struct Drawing {
    body: &'static str,
    spots: &'static [&'static [Spot]],
}

/// A button on it, or one direction of a stick.
#[derive(PartialEq, Eq, Debug)]
pub struct Spot {
    pub(crate) place: Control,
    /// Where its middle is.
    pub at: (i16, i16),
    /// How wide and high it is.
    pub size: (i16, i16),
    shape: Shape,
    /// Its color, as `0xRRGGBB`.
    color: u32,
    /// The color of what is written on it.
    pub ink: u32,
    /// Where the middle of that is, and `None` if nothing is.
    pub sign_at: Option<(i16, i16)>,
    /// Whether it is only beside the gamepad, as that does not have it.
    is_extra: bool,
}

#[derive(PartialEq, Eq, Debug)]
enum Shape {
    /// A rectangle with corners this round, turned by so many degrees.
    Rounded(i16, i16),
    /// The part of a ring towards this many degrees, clockwise from the top.
    Ring(i16),
    /// One end of a D-pad, which points towards this many degrees.
    Arrow(i16),
    /// Any other, as the commands of an SVG path.
    Path(&'static str),
}

const BUTTON: u32 = 0x4c5985;
const DARK: u32 = 0x121829;
const LIGHT: u32 = 0xa3adc9;
const RED: u32 = 0xc4505f;
const GREEN: u32 = 0x468f5b;
const BLUE: u32 = 0x4a72c8;
const YELLOW: u32 = 0xd9ab3f;

const INK: u32 = 0xeef2ff;
/// On the body, and not on a button.
const QUIET: u32 = 0xa3adc9;

/// How far the ring of a stick is from its middle, and how far it goes.
const RING: (f32, f32) = (30.0, 50.0);

/// What can be read on this color.
const fn ink_on(color: u32) -> u32 {
    let [_, red, green, blue] = color.to_be_bytes();
    match red as u32 + 2 * green as u32 + blue as u32 {
        560.. => DARK,
        _ => INK,
    }
}

const fn shaped(place: Control, at: (i16, i16), size: (i16, i16), shape: Shape) -> Spot {
    Spot {
        place,
        at,
        size,
        shape,
        color: BUTTON,
        ink: INK,
        sign_at: Some(at),
        is_extra: false,
    }
}

/// A round button.
const fn round(place: Control, at: (i16, i16), radius: i16, color: u32) -> Spot {
    let size = (2 * radius, 2 * radius);
    shaped(place, at, size, Shape::Rounded(radius, 0)).colored(color)
}

const fn bar(place: Control, at: (i16, i16), size: (i16, i16), corner: i16) -> Spot {
    shaped(place, at, size, Shape::Rounded(corner, 0))
}

const fn path(place: Control, at: (i16, i16), size: (i16, i16), commands: &'static str) -> Spot {
    shaped(place, at, size, Shape::Path(commands))
}

/// What the gamepad does not have, or not where it can be seen, beside it.
const fn extra(place: Control, at: (i16, i16), width: i16) -> Spot {
    let mut spot = bar(place, at, (width, 32), 8);
    spot.is_extra = true;
    spot
}

/// A D-pad as a cross, whose arms are this wide and reach so far from its middle. That is on the
/// body.
const fn cross(at: (i16, i16), width: i16, reach: i16) -> [Spot; 4] {
    arms(at, width, reach, PAD)
}

const fn arms(
    (x, y): (i16, i16),
    width: i16,
    reach: i16,
    [up, right, down, left]: Four,
) -> [Spot; 4] {
    let long = reach - width / 2;
    let far = (reach + width / 2) / 2;
    [
        bar(up, (x, y - far), (width, long), 4).colored(DARK),
        bar(down, (x, y + far), (width, long), 4).colored(DARK),
        bar(left, (x - far, y), (long, width), 4).colored(DARK),
        bar(right, (x + far, y), (long, width), 4).colored(DARK),
    ]
}

/// What the four directions of a stick are.
type Four = [Control; 4];

/// What a joystick is that takes the place of a D-pad.
const PAD: Four = [Control::Up, Control::Right, Control::Down, Control::Left];
const LEFT_STICK: Four = [
    Control::LeftStickUp,
    Control::LeftStickRight,
    Control::LeftStickDown,
    Control::LeftStickLeft,
];
const RIGHT_STICK: Four = [
    Control::RightStickUp,
    Control::RightStickRight,
    Control::RightStickDown,
    Control::RightStickLeft,
];

/// The directions of a stick around its middle.
const fn stick((x, y): (i16, i16), [up, right, down, left]: Four) -> [Spot; 4] {
    const fn tilt(place: Control, at: (i16, i16), degrees: i16) -> Spot {
        let mut tilt = shaped(place, at, (28, 28), Shape::Ring(degrees)).colored(DARK);
        tilt.ink = QUIET;
        tilt
    }
    [
        tilt(up, (x, y - 40), 0),
        tilt(right, (x + 40, y), 90),
        tilt(down, (x, y + 40), 180),
        tilt(left, (x - 40, y), 270),
    ]
}

impl Spot {
    const fn turned(mut self, degrees: i16) -> Self {
        if let Shape::Rounded(corner, _) = self.shape {
            self.shape = Shape::Rounded(corner, degrees);
        }
        self
    }

    const fn colored(mut self, color: u32) -> Self {
        self.color = color;
        self.ink = ink_on(color);
        self
    }

    const fn inked(mut self, ink: u32) -> Self {
        self.ink = ink;
        self
    }

    /// With nothing on it, as there is nothing on the real one.
    const fn blank(mut self) -> Self {
        self.sign_at = None;
        self
    }

    /// With its name beside it on the body, as it is too small.
    const fn sign_at(mut self, x: i16, y: i16) -> Self {
        self.sign_at = Some((x, y));
        self.ink = QUIET;
        self
    }

    /// Its edge, as the commands of an SVG path.
    pub fn outline(&self) -> String {
        let (x, y) = (f32::from(self.at.0), f32::from(self.at.1));
        let mut path = String::new();
        match self.shape {
            Shape::Path(commands) => path.push_str(commands),
            Shape::Rounded(corner, degrees) => {
                let corner = f32::from(corner);
                let (right, down) = (f32::from(self.size.0) / 2.0, f32::from(self.size.1) / 2.0);
                let (sin, cos) = (f32::from(degrees) * PI / 180.0).sin_cos();
                let point = |dx: f32, dy: f32| {
                    let (dx, dy) = (dx * cos - dy * sin, dx * sin + dy * cos);
                    format!("{:.2} {:.2}", x + dx, y + dy)
                };
                // From each corner to the next, and around it.
                let sides = [
                    ((corner - right, -down), (right - corner, -down)),
                    ((right, corner - down), (right, down - corner)),
                    ((right - corner, down), (corner - right, down)),
                    ((-right, down - corner), (-right, corner - down)),
                ];
                for (index, (from, to)) in sides.into_iter().enumerate() {
                    let (from, to) = (point(from.0, from.1), point(to.0, to.1));
                    // Writing to a string does not fail.
                    let _ = match index {
                        0 => write!(path, "M {from} L {to}"),
                        _ => write!(path, " A {corner} {corner} 0 0 1 {from} L {to}"),
                    };
                }
                let first = point(corner - right, -down);
                let _ = write!(path, " A {corner} {corner} 0 0 1 {first} Z");
            }
            Shape::Arrow(degrees) => {
                let (sin, cos) = (f32::from(degrees) * PI / 180.0).sin_cos();
                let (wide, long) = (self.size.0.min(self.size.1), self.size.0.max(self.size.1));
                let (side, end) = (f32::from(wide) / 2.0, f32::from(long) / 2.0);
                let point = |dx: f32, dy: f32| {
                    format!(
                        "{:.2} {:.2}",
                        x + dx * cos - dy * sin,
                        y + dx * sin + dy * cos
                    )
                };
                let _ = write!(
                    path,
                    "M {} Q {} {} L {} L {} L {} L {} Q {} {} Z",
                    point(4.0 - side, end),
                    point(-side, end),
                    point(-side, end - 4.0),
                    point(-side, side - end),
                    point(0.0, -end),
                    point(side, side - end),
                    point(side, end - 4.0),
                    point(side, end),
                    point(side - 4.0, end),
                );
            }
            Shape::Ring(degrees) => {
                let (inner, outer) = RING;
                let towards = f32::from(degrees);
                let (sin, cos) = (towards * PI / 180.0).sin_cos();
                // The middle of the stick.
                let (x, y) = (x - 40.0 * sin, y + 40.0 * cos);
                let point = |radius: f32, turn: f32| {
                    let (sin, cos) = ((towards + turn) * PI / 180.0).sin_cos();
                    format!("{:.2} {:.2}", x + radius * sin, y - radius * cos)
                };
                let _ = write!(
                    path,
                    "M {} A {outer} {outer} 0 0 1 {} L {} A {inner} {inner} 0 0 0 {} Z",
                    point(outer, -40.0),
                    point(outer, 40.0),
                    point(inner, 38.0),
                    point(inner, -38.0),
                );
            }
        }
        path
    }
}

impl Drawing {
    /// How wide each is.
    pub const WIDTH: i16 = 760;
    /// How high each is.
    pub const HEIGHT: i16 = 420;

    /// That of `system`.
    pub fn of(system: System) -> &'static Self {
        match system {
            System::Atari2600 => &atari::JOYSTICK,
            System::Atari5200 => &atari::ATARI_5200,
            System::Atari7800 => &atari::ATARI_7800,
            System::Lynx => &atari::LYNX,
            System::Jaguar => &atari::JAGUAR,
            System::ColecoVision => &other::COLECOVISION,
            System::Intellivision => &other::INTELLIVISION,
            System::Vectrex => &other::VECTREX,
            System::Nes | System::FamicomDisk => &nintendo::NES,
            System::Snes => &nintendo::SNES,
            System::Nintendo64 => &nintendo::N64,
            System::GameCube => &nintendo::GAMECUBE,
            System::Wii => &nintendo::WII,
            System::GameBoy => &nintendo::GAME_BOY,
            System::GameBoyAdvance => &nintendo::GAME_BOY_ADVANCE,
            System::NintendoDs => &nintendo::DS,
            System::VirtualBoy => &nintendo::VIRTUAL_BOY,
            System::Sg1000 | System::MasterSystem => &sega::MASTER_SYSTEM,
            System::GameGear => &sega::GAME_GEAR,
            System::Genesis | System::SegaCd | System::Sega32x => &sega::GENESIS,
            System::Saturn => &sega::SATURN,
            System::Dreamcast => &sega::DREAMCAST,
            System::PcEngine | System::PcEngineCd => &other::PC_ENGINE,
            System::NeoGeo => &other::NEO_GEO,
            System::NeoGeoPocket => &other::NEO_GEO_POCKET,
            System::WonderSwan => &other::WONDERSWAN,
            System::ThreeDo => &other::THREE_DO,
            System::Arcade => &other::ARCADE,
            System::PlayStation | System::PlayStation2 | System::PlayStation3 => &sony::DUALSHOCK,
            System::PlayStationPortable => &sony::PSP,
            System::Xbox => &other::XBOX,
            System::Xbox360 | System::Pc => &other::XBOX_360,
        }
    }

    fn spots(&self) -> impl Iterator<Item = &'static Spot> {
        self.spots.iter().copied().flatten()
    }

    /// The whole of it as an SVG, but for what is written on it.
    pub fn svg(&self) -> String {
        self.svg_with(|_| true)
    }

    /// The gamepad alone as an SVG, as it really is.
    pub fn gamepad(&self) -> String {
        self.svg_with(|spot| !spot.is_extra)
    }

    fn svg_with(&self, wanted: impl Fn(&Spot) -> bool) -> String {
        let mut svg = self.body.trim_end().trim_end_matches("</svg>").to_string();
        for spot in self.spots().filter(|spot| wanted(spot)) {
            let _ = write!(
                svg,
                r##"<path d="{}" fill="#{:06x}"/>"##,
                spot.outline(),
                spot.color
            );
        }
        svg + "</svg>"
    }

    /// The edge of what is at `place` on the gamepad itself, as the commands of an SVG path.
    pub fn outline(&self, place: Control) -> Option<String> {
        let spot = self.spot(place).filter(|spot| !spot.is_extra)?;
        Some(spot.outline())
    }

    /// The button at `place`.
    pub(crate) fn spot(&self, place: Control) -> Option<&'static Spot> {
        self.spots().find(|spot| spot.place == place)
    }

    /// The closest button from the point `from` in this direction, by how it looks.
    pub(crate) fn next(&self, from: (i16, i16), way: Way) -> Option<Control> {
        let far = |spot: &&Spot| {
            let across = i32::from(spot.at.0 - from.0);
            let down = i32::from(spot.at.1 - from.1);
            let (along, beside) = match way {
                Way::Up => (-down, across),
                Way::Down => (down, across),
                Way::Left => (-across, down),
                Way::Right => (across, down),
            };
            let beside = beside.abs();
            // What is more to the side than ahead is only for when there is nothing else, and
            // not at all if it is hardly ahead.
            let is_aside = beside > along;
            // Across a diamond of buttons it goes to the opposite one, and along its edge to the
            // next, rather than out of it.
            (along > 0 && beside <= 4 * along).then_some((is_aside, 3 * along + 4 * beside))
        };
        let ahead = self
            .spots()
            .filter_map(|spot| Some((far(&spot)?, spot.place)));
        ahead.min().map(|(_, place)| place)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WAYS: [Way; 4] = [Way::Up, Way::Down, Way::Left, Way::Right];

    fn drawn() -> impl Iterator<Item = (System, &'static Drawing)> {
        let drawing = |system: System| (system, Drawing::of(system));
        System::ALL.into_iter().map(drawing)
    }

    #[test]
    fn a_drawing_has_each_button_once() {
        for (system, drawing) in drawn() {
            let mut on_it: Vec<_> = drawing.spots().map(|spot| spot.place).collect();
            let controls = system.controls().into_iter();
            let mut there_are: Vec<_> = controls.map(|(place, _)| place).collect();
            on_it.sort_unstable();
            there_are.sort_unstable();
            assert_eq!(on_it, there_are, "{system:?}");
        }
    }

    #[test]
    fn buttons_are_on_the_sheet_and_apart() {
        for (system, drawing) in drawn() {
            let spots: Vec<_> = drawing.spots().collect();
            for (index, spot) in spots.iter().enumerate() {
                let place = spot.place;
                let is_within = |at: i16, size: i16, all| at >= size / 2 && at + size / 2 <= all;
                assert!(
                    is_within(spot.at.0, spot.size.0, Drawing::WIDTH)
                        && is_within(spot.at.1, spot.size.1, Drawing::HEIGHT),
                    "{system:?} {place:?}"
                );
                for other in &spots[index + 1..] {
                    let gap = |one: i16, two: i16| (one - two).abs();
                    let far = gap(spot.at.0, other.at.0).max(gap(spot.at.1, other.at.1));
                    assert!(far >= 25, "{system:?} {place:?} {:?}", other.place);
                }
            }
        }
    }

    #[test]
    fn focus_gets_from_each_button_to_each_other() {
        for (system, drawing) in drawn() {
            for start in drawing.spots() {
                let mut reached = vec![start.place];
                let mut at = 0;
                while let Some(place) = reached.get(at) {
                    let from = drawing.spot(*place).unwrap().at;
                    for next in WAYS
                        .map(|way| drawing.next(from, way))
                        .into_iter()
                        .flatten()
                    {
                        if !reached.contains(&next) {
                            reached.push(next);
                        }
                    }
                    at += 1;
                }
                let place = start.place;
                assert_eq!(
                    reached.len(),
                    drawing.spots().count(),
                    "{system:?} {place:?}"
                );
            }
        }
    }

    #[test]
    fn focus_goes_where_it_looks_like() {
        let next = |drawing: &Drawing, from, way| {
            let from = drawing.spot(from).unwrap().at;
            drawing.next(from, way)
        };
        use Control::*;
        use nintendo::{N64, NES, SNES};
        use sony::DUALSHOCK;
        assert_eq!(next(&SNES, Right, Way::Right), Some(Select));
        assert_eq!(next(&SNES, Select, Way::Right), Some(Start));
        assert_eq!(next(&SNES, Start, Way::Right), Some(West));
        assert_eq!(next(&SNES, West, Way::Right), Some(East));
        assert_eq!(next(&SNES, East, Way::Down), Some(South));
        assert_eq!(next(&SNES, North, Way::Up), Some(RightShoulder));
        assert_eq!(next(&SNES, LeftShoulder, Way::Up), None);
        assert_eq!(
            next(&NES, East, Way::Up),
            None,
            "the D-pad is far to the side"
        );
        assert_eq!(next(&NES, East, Way::Down), Some(North));
        assert_eq!(next(&N64, LeftStickRight, Way::Right), Some(South));
        assert_eq!(next(&DUALSHOCK, West, Way::Right), Some(East));
        assert_eq!(next(&DUALSHOCK, West, Way::Down), Some(South));
        assert_eq!(next(&DUALSHOCK, South, Way::Down), Some(RightStickRight));
        assert_eq!(next(&DUALSHOCK, LeftShoulder, Way::Up), Some(LeftTrigger));
        assert_eq!(next(&DUALSHOCK, LeftStick, Way::Up), Some(LeftStickUp));
        assert_eq!(
            next(&DUALSHOCK, LeftStickRight, Way::Right),
            Some(RightStickLeft)
        );
    }
}
