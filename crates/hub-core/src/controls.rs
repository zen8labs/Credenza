//! Which button of a gamepad, or key of the keyboard, is which of a console (ADR-0051).
//!
//! What is on the gamepad of a console has a place on one of today: the core or the emulator
//! that plays its games says which. What is assigned says what to press for each place.

mod drawing;

use hub_traits::{Control, Key};

use crate::system::System;

pub use drawing::{Device, Drawing, Handheld, Pressed, Spot};

/// How many places there are.
const PLACES: usize = Control::ALL.len();

/// The keys that write something and can be assigned, as on a keyboard for English.
const WRITING: &str = "abcdefghijklmnopqrstuvwxyz0123456789`-=[]\\;',./";

/// What to press for each place, and never the same for two.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Assigned<T>(Box<[T; PLACES]>);

/// What is pressed on a gamepad.
pub type Buttons = Assigned<Control>;
/// What is pressed on the keyboard.
pub type Keys = Assigned<Key>;

impl<T: Copy + PartialEq> Assigned<T> {
    /// What to press for `place`.
    pub fn of(&self, place: Control) -> T {
        self.0[index(place)]
    }

    /// The places, each with what to press for it.
    pub fn iter(&self) -> impl Iterator<Item = (Control, T)> {
        Control::ALL.into_iter().zip(*self.0)
    }

    /// The same, but with `pressed` for `place`. What was that before gets what `place` had, so
    /// that nothing is lost.
    #[must_use]
    pub fn with(mut self, place: Control, pressed: T) -> Self {
        let before = self.of(place);
        if let Some(other) = self.0.iter_mut().find(|other| **other == pressed) {
            *other = before;
        }
        self.0[index(place)] = pressed;
        self
    }

    /// Those that `find` finds for each place, unless one is missing or there twice.
    pub fn from_each(find: impl Fn(Control) -> Option<T>) -> Option<Self> {
        let mut all = Vec::with_capacity(PLACES);
        for place in Control::ALL {
            let pressed = find(place).filter(|pressed| !all.contains(pressed))?;
            all.push(pressed);
        }
        all.try_into().ok().map(Self)
    }
}

/// Each button is what it is, by its place.
impl Default for Buttons {
    fn default() -> Self {
        Self(Box::new(Control::ALL))
    }
}

impl Keys {
    /// The keys for `system` where the user has not said others.
    pub fn usual(system: System) -> Self {
        let arrows = [Key::Up, Key::Down, Key::Left, Key::Right];
        let letters = ['t', 'g', 'f', 'h'].map(Key::Char);
        let (pad, stick) = match system.needs_stick() {
            true => (letters, arrows),
            false => (arrows, letters),
        };
        let key = |place| match place {
            Control::Up => pad[0],
            Control::Down => pad[1],
            Control::Left => pad[2],
            Control::Right => pad[3],
            Control::South => Key::Char('z'),
            Control::East => Key::Char('x'),
            Control::West => Key::Char('a'),
            Control::North => Key::Char('s'),
            Control::LeftShoulder => Key::Char('q'),
            Control::RightShoulder => Key::Char('w'),
            Control::LeftTrigger => Key::Char('e'),
            Control::RightTrigger => Key::Char('r'),
            Control::Start => Key::Enter,
            Control::Select => Key::Backspace,
            Control::LeftStick => Key::Char('1'),
            Control::RightStick => Key::Char('2'),
            Control::LeftStickUp => stick[0],
            Control::LeftStickDown => stick[1],
            Control::LeftStickLeft => stick[2],
            Control::LeftStickRight => stick[3],
            Control::RightStickUp => Key::Char('i'),
            Control::RightStickDown => Key::Char('k'),
            Control::RightStickLeft => Key::Char('j'),
            Control::RightStickRight => Key::Char('l'),
        };
        Self(Box::new(Control::ALL.map(key)))
    }
}

/// Whether `key` can be a button of a console. The others are for what the player does besides
/// the game.
pub fn can_be_assigned(key: Key) -> bool {
    match key {
        Key::Escape => false,
        Key::Char(char) => WRITING.contains(char),
        _ => true,
    }
}

/// How the button at `place` looks on the gamepad of its console, where it is called `name`. There
/// is none where its name is what is written on it.
pub fn symbol(place: Control, name: Option<&str>) -> Option<&'static str> {
    use Control::*;
    match (place, name) {
        (_, Some("Cross")) => Some("×"),
        (_, Some("Circle")) => Some("○"),
        (_, Some("Square")) => Some("□"),
        (_, Some("Triangle")) => Some("△"),
        (_, Some("Y up")) => Some("↑"),
        (_, Some("Y down")) => Some("↓"),
        (_, Some("Y left")) => Some("←"),
        (_, Some("Y right")) => Some("→"),
        // There is nothing on it for that.
        (_, Some(name)) if name.starts_with("Tilt") => None,
        (Up | LeftStickUp | RightStickUp, _) => Some("↑"),
        (Down | LeftStickDown | RightStickDown, _) => Some("↓"),
        (Left | LeftStickLeft | RightStickLeft, _) => Some("←"),
        (Right | LeftStickRight | RightStickRight, _) => Some("→"),
        _ => None,
    }
}

fn index(place: Control) -> usize {
    // As they are in `ALL`, which a test looks after.
    place as usize
}

const PAD: [(Control, &str); 4] = [
    (Control::Up, ""),
    (Control::Down, ""),
    (Control::Left, ""),
    (Control::Right, ""),
];
const LEFT_STICK: [(Control, &str); 4] = [
    (Control::LeftStickUp, ""),
    (Control::LeftStickDown, ""),
    (Control::LeftStickLeft, ""),
    (Control::LeftStickRight, ""),
];
const RIGHT_STICK: [(Control, &str); 4] = [
    (Control::RightStickUp, ""),
    (Control::RightStickDown, ""),
    (Control::RightStickLeft, ""),
    (Control::RightStickRight, ""),
];

impl System {
    /// What is on its gamepad: where that is on one of today, and what it is called there.
    /// `None` is for what is called the same on every gamepad.
    pub fn controls(self) -> Vec<(Control, Option<&'static str>)> {
        let sticks: &[_] = match self {
            System::Nintendo64
            | System::Dreamcast
            | System::Vectrex
            | System::PlayStationPortable => &[LEFT_STICK],
            System::GameCube
            | System::PlayStation
            | System::PlayStation2
            | System::PlayStation3
            | System::Xbox
            | System::Xbox360
            | System::Pc => &[LEFT_STICK, RIGHT_STICK],
            _ => &[],
        };
        let all = PAD.iter().chain(self.buttons());
        let all = all.chain(sticks.iter().flatten());
        let named = |(place, name): &(Control, &'static str)| {
            (*place, Some(*name).filter(|name| !name.is_empty()))
        };
        all.map(named).collect()
    }

    /// Whether most of its games are played with a stick.
    const fn needs_stick(self) -> bool {
        matches!(
            self,
            System::Nintendo64
                | System::GameCube
                | System::Dreamcast
                | System::PlayStation2
                | System::PlayStation3
                | System::Xbox
                | System::Xbox360
                | System::Pc
        )
    }

    /// What is on it besides directions. The places are those that the usual cores have it on,
    /// by what they say themselves; the others that come with Hub have the same.
    const fn buttons(self) -> &'static [(Control, &'static str)] {
        use Control::*;
        match self {
            System::Atari2600 => &[
                (South, "Fire"),
                (East, "Trigger"),
                (West, "Booster"),
                (Select, ""),
                (Start, "Reset"),
                (LeftShoulder, "Left difficulty A"),
                (LeftTrigger, "Left difficulty B"),
                (RightShoulder, "Right difficulty A"),
                (RightTrigger, "Right difficulty B"),
                (LeftStick, "Color"),
                (RightStick, "Black and white"),
            ],
            System::Atari5200 => &[
                (East, "Fire 1"),
                (South, "Fire 2"),
                (Start, ""),
                (Select, "Pause"),
                (West, "*"),
                (North, "#"),
                (RightShoulder, "0"),
                (RightTrigger, "1"),
                (LeftTrigger, "3"),
                (RightStick, "5"),
                (LeftStick, "7"),
            ],
            System::Atari7800 => &[
                (South, "1"),
                (East, "2"),
                (Select, ""),
                (Start, "Pause"),
                (North, "Reset"),
                (LeftShoulder, "Left difficulty"),
                (RightShoulder, "Right difficulty"),
            ],
            System::Lynx => &[
                (East, "A"),
                (South, "B"),
                (LeftShoulder, "Option 1"),
                (RightShoulder, "Option 2"),
                (Start, "Pause"),
            ],
            System::Jaguar => &[
                (East, "A"),
                (South, "B"),
                (West, "C"),
                (Start, "Option"),
                (Select, "Pause"),
                (North, "0"),
                (LeftShoulder, "1"),
                (RightShoulder, "2"),
                (LeftTrigger, "3"),
                (RightTrigger, "4"),
                (LeftStick, "5"),
                (RightStick, "6"),
            ],
            System::ColecoVision => &[
                (South, "Left button"),
                (East, "Right button"),
                (West, "1"),
                (North, "2"),
                (LeftShoulder, "3"),
                (RightShoulder, "4"),
                (LeftTrigger, "5"),
                (RightTrigger, "6"),
                (LeftStick, "7"),
                (RightStick, "8"),
                (Start, "*"),
                (Select, "#"),
            ],
            System::Intellivision => &[
                (East, "Left action"),
                (South, "Right action"),
                (West, "Top action"),
                (North, "Last key"),
                (LeftShoulder, "Keypad"),
                (LeftTrigger, "Clear"),
                (RightTrigger, "Enter"),
                (LeftStick, "0"),
                (RightStick, "5"),
                (Start, "Pause"),
                (Select, "Swap controllers"),
            ],
            System::Vectrex => &[(East, "1"), (South, "2"), (North, "3"), (West, "4")],
            System::Nes | System::FamicomDisk | System::GameBoy => &[
                (East, "A"),
                (South, "B"),
                (North, "Turbo A"),
                (West, "Turbo B"),
                (Select, ""),
                (Start, ""),
            ],
            System::Snes => &[
                (East, "A"),
                (South, "B"),
                (North, "X"),
                (West, "Y"),
                (LeftShoulder, "L"),
                (RightShoulder, "R"),
                (Select, ""),
                (Start, ""),
            ],
            System::NintendoDs => &[
                (East, "A"),
                (South, "B"),
                (North, "X"),
                (West, "Y"),
                (LeftShoulder, "L"),
                (RightShoulder, "R"),
                (Select, ""),
                (Start, ""),
                (RightTrigger, "Touch"),
                (RightStickUp, "Pointer up"),
                (RightStickDown, "Pointer down"),
                (RightStickLeft, "Pointer left"),
                (RightStickRight, "Pointer right"),
                (LeftStick, "Microphone"),
                (RightStick, "Next screen layout"),
            ],
            System::Nintendo64 => &[
                (South, "A"),
                (West, "B"),
                (LeftTrigger, "Z"),
                (LeftShoulder, "L"),
                (RightShoulder, "R"),
                (Start, ""),
                (RightStickUp, "C-up"),
                (RightStickDown, "C-down"),
                (RightStickLeft, "C-left"),
                (RightStickRight, "C-right"),
            ],
            System::GameCube => &[
                (East, "A"),
                (South, "B"),
                (North, "X"),
                (West, "Y"),
                (RightShoulder, "Z"),
                (LeftTrigger, "L"),
                (RightTrigger, "R"),
                (Start, ""),
            ],
            System::Wii => &[
                (East, "A"),
                (South, "B"),
                (North, "1"),
                (West, "2"),
                (Start, "+"),
                (Select, "-"),
                (RightStick, "Home"),
                (RightTrigger, "Shake"),
                (LeftStickUp, "Tilt forward"),
                (LeftStickDown, "Tilt back"),
                (LeftStickLeft, "Tilt left"),
                (LeftStickRight, "Tilt right"),
            ],
            System::GameBoyAdvance => &[
                (East, "A"),
                (South, "B"),
                (LeftShoulder, "L"),
                (RightShoulder, "R"),
                (North, "Turbo A"),
                (West, "Turbo B"),
                (Select, ""),
                (Start, ""),
            ],
            System::VirtualBoy => &[
                (East, "A"),
                (South, "B"),
                (LeftShoulder, "L"),
                (RightShoulder, "R"),
                (Select, ""),
                (Start, ""),
                (RightStickUp, "Right D-pad up"),
                (RightStickDown, "Right D-pad down"),
                (RightStickLeft, "Right D-pad left"),
                (RightStickRight, "Right D-pad right"),
            ],
            System::Sg1000 | System::MasterSystem => &[(South, "1"), (East, "2"), (Start, "Pause")],
            System::GameGear => &[(South, "1"), (East, "2"), (Start, "")],
            System::Genesis | System::SegaCd | System::Sega32x => &[
                (West, "A"),
                (South, "B"),
                (East, "C"),
                (LeftShoulder, "X"),
                (North, "Y"),
                (RightShoulder, "Z"),
                (Start, ""),
                (Select, "Mode"),
            ],
            System::Saturn => &[
                (South, "A"),
                (East, "B"),
                (RightShoulder, "C"),
                (West, "X"),
                (North, "Y"),
                (LeftShoulder, "Z"),
                (LeftTrigger, "L"),
                (RightTrigger, "R"),
                (Start, ""),
            ],
            System::Dreamcast => &[
                (South, "A"),
                (East, "B"),
                (West, "X"),
                (North, "Y"),
                (LeftTrigger, "L"),
                (RightTrigger, "R"),
                (Start, ""),
            ],
            System::PcEngine | System::PcEngineCd => &[
                (East, "I"),
                (South, "II"),
                (West, "III"),
                (North, "IV"),
                (LeftShoulder, "V"),
                (RightShoulder, "VI"),
                (Select, ""),
                (Start, "Run"),
                (LeftTrigger, "Mode"),
            ],
            System::NeoGeo => &[
                (South, "A"),
                (East, "B"),
                (West, "C"),
                (North, "D"),
                (Start, ""),
                (Select, "Coin"),
            ],
            System::NeoGeoPocket => &[(South, "A"), (East, "B"), (Start, "Option")],
            System::WonderSwan => &[
                (East, "A"),
                (South, "B"),
                (Start, ""),
                (RightTrigger, "Y up"),
                (LeftTrigger, "Y down"),
                (LeftShoulder, "Y left"),
                (RightShoulder, "Y right"),
                (Select, "Rotate screen"),
            ],
            System::ThreeDo => &[
                (West, "A"),
                (South, "B"),
                (East, "C"),
                (LeftShoulder, "L"),
                (RightShoulder, "R"),
                (Start, "Play"),
                (Select, "Stop"),
            ],
            System::Arcade => &[
                (South, "1"),
                (East, "2"),
                (West, "3"),
                (North, "4"),
                (RightShoulder, "5"),
                (LeftShoulder, "6"),
                (Start, ""),
                (Select, "Coin"),
            ],
            System::PlayStation | System::PlayStation2 | System::PlayStation3 => &[
                (South, "Cross"),
                (East, "Circle"),
                (West, "Square"),
                (North, "Triangle"),
                (LeftShoulder, "L1"),
                (RightShoulder, "R1"),
                (LeftTrigger, "L2"),
                (RightTrigger, "R2"),
                (LeftStick, "L3"),
                (RightStick, "R3"),
                (Select, ""),
                (Start, ""),
            ],
            System::PlayStationPortable => &[
                (South, "Cross"),
                (East, "Circle"),
                (West, "Square"),
                (North, "Triangle"),
                (LeftShoulder, "L"),
                (RightShoulder, "R"),
                (Select, ""),
                (Start, ""),
            ],
            System::Xbox => &[
                (South, "A"),
                (East, "B"),
                (West, "X"),
                (North, "Y"),
                (LeftShoulder, "White"),
                (RightShoulder, "Black"),
                (LeftTrigger, "L"),
                (RightTrigger, "R"),
                (Select, "Back"),
                (Start, ""),
                (LeftStick, ""),
                (RightStick, ""),
            ],
            System::Xbox360 | System::Pc => &[
                (South, "A"),
                (East, "B"),
                (West, "X"),
                (North, "Y"),
                (LeftShoulder, "LB"),
                (RightShoulder, "RB"),
                (LeftTrigger, "LT"),
                (RightTrigger, "RT"),
                (Select, "Back"),
                (Start, ""),
                (LeftStick, ""),
                (RightStick, ""),
            ],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_pressed_is_never_the_same_for_two() {
        for (at, place) in Control::ALL.into_iter().enumerate() {
            assert_eq!(index(place), at);
        }
        let buttons = Buttons::default()
            .with(Control::South, Control::East)
            .with(Control::West, Control::East)
            .with(Control::LeftStickUp, Control::RightTrigger)
            .with(Control::Up, Control::Up);
        // It went on from the first to the second, which had its own.
        assert_eq!(buttons.of(Control::West), Control::East);
        assert_eq!(buttons.of(Control::South), Control::West);
        assert_eq!(buttons.of(Control::East), Control::South);
        assert_eq!(buttons.of(Control::RightTrigger), Control::LeftStickUp);
        let again = Buttons::from_each(|place| Some(buttons.of(place)));
        assert_eq!(again, Some(buttons));

        let keys = Keys::usual(System::Snes).with(Control::South, Key::Space);
        assert_eq!(keys.of(Control::South), Key::Space);
        let free = keys.iter().all(|(_, key)| key != Key::Char('z'));
        assert!(free, "nothing needs it any more");
    }

    #[test]
    fn one_that_is_missing_or_there_twice_is_refused() {
        assert_eq!(Buttons::from_each(|_| Some(Control::Up)), None);
        let without = |place| (place != Control::Start).then_some(place);
        assert_eq!(Buttons::from_each(without), None);
    }

    #[test]
    fn usual_keys_can_be_assigned() {
        for system in System::ALL {
            let keys = Keys::usual(system);
            assert!(keys.iter().all(|(_, key)| can_be_assigned(key)));
            assert!(Keys::from_each(|place| Some(keys.of(place))).is_some());
        }
        for key in [Key::Escape, Key::Char('é'), Key::Char('A')] {
            assert!(!can_be_assigned(key));
        }
    }

    #[test]
    fn each_console_has_directions_and_buttons_once() {
        for system in System::ALL {
            let controls = system.controls();
            let mut places: Vec<_> = controls.iter().map(|(place, _)| *place).collect();
            let all = places.len();
            places.sort_unstable();
            places.dedup();
            assert_eq!(places.len(), all, "{system:?}");
            assert!(all > 6, "{system:?}");
            let named: Vec<_> = controls.iter().filter_map(|(_, name)| *name).collect();
            let twice = named.iter().any(|name| {
                let same = named.iter().filter(|other| *other == name);
                same.count() > 1
            });
            assert!(!twice, "{system:?}");
        }
    }
}
