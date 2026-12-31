//! Where games and videos are when they do not have the whole screen, and what is around them (ADR-0090,
//! ADR-0113).
//!
//! All is on a sheet of [`WIDTH`] by [`HEIGHT`], which is as large as it can be in the middle of
//! the screen.

use hub_traits::Control;

use crate::controls::{Buttons, Handheld};
use crate::player::Aspect;
use crate::system::System;

/// How wide the sheet is.
pub const WIDTH: u16 = 1280;
/// How high it is.
pub const HEIGHT: u16 = 720;

/// What is around a game.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Decor {
    /// A television on a shelf, with its box and the gamepad of its console beside it.
    Console,
    /// The handheld it was played on, with the game on its screen.
    Handheld(&'static Handheld),
    /// What it is, below it.
    Pc,
}

/// A part of the sheet.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Area {
    /// How far it is from the left.
    pub x: u16,
    /// How far it is from the top.
    pub y: u16,
    /// How wide it is.
    pub width: u16,
    /// How high it is.
    pub height: u16,
}

/// The most that a game can have on a television with a tube.
const ON_TUBE: Area = Area {
    x: 88,
    y: 54,
    width: 720,
    height: 540,
};
/// The most that it can have on a flat one.
const ON_FLAT: Area = Area {
    x: 44,
    y: 44,
    width: 912,
    height: 513,
};
/// Where videos are, with what comes next beside them.
const BESIDE_EPISODES: Area = Area {
    x: 48,
    y: 48,
    width: 928,
    height: 522,
};
const ABOVE_TITLE: Area = Area {
    x: 112,
    y: 36,
    width: 1056,
    height: 594,
};

impl Area {
    /// It in fractions of the sheet: how far from the left and from the top, how wide and how high.
    pub fn fractions(self) -> [f32; 4] {
        let along = |part: u16, whole: u16| f32::from(part) / f32::from(whole);
        [
            along(self.x, WIDTH),
            along(self.y, HEIGHT),
            along(self.width, WIDTH),
            along(self.height, HEIGHT),
        ]
    }

    /// Whether something of its shape is shown on a flat television, and not on one with a tube.
    pub const fn is_wide(self) -> bool {
        self.width as u32 * 5 >= self.height as u32 * 8
    }

    /// The largest part in the middle of it with this shape: how wide for how high.
    fn shaped(self, (wide, high): (u16, u16)) -> Self {
        let by = |length: u16, times: u16, parts: u16| {
            let length = u32::from(length) * u32::from(times) / u32::from(parts.max(1));
            u16::try_from(length).unwrap_or(u16::MAX)
        };
        let width = self.width.min(by(self.height, wide, high));
        let height = self.height.min(by(self.width, high, wide));
        Self {
            x: self.x + (self.width - width) / 2,
            y: self.y + (self.height - height) / 2,
            width,
            height,
        }
    }
}

impl Decor {
    /// What is around the games of `system`.
    pub fn of(system: System) -> Self {
        match (system, Handheld::of(system)) {
            (_, Some(handheld)) => Self::Handheld(handheld),
            (System::Pc, None) => Self::Pc,
            _ => Self::Console,
        }
    }
}

/// The shape a game of `system` has if it is shown in `aspect`: how wide for how high.
pub(crate) fn shape(system: System, aspect: Aspect) -> (u16, u16) {
    match aspect {
        Aspect::Standard => (4, 3),
        Aspect::Wide => (16, 9),
        Aspect::Core | Aspect::SquarePixels | Aspect::Stretched => system.shape(),
    }
}

/// Where a game of `system` is, if its picture has the shape `aspect`. So there is nothing black
/// beside it.
pub fn area(system: System, aspect: Aspect) -> Area {
    let shape = shape(system, aspect);
    match Decor::of(system) {
        Decor::Console => {
            let on_flat = ON_FLAT.shaped(shape);
            match on_flat.is_wide() {
                true => on_flat,
                false => ON_TUBE.shaped(shape),
            }
        }
        Decor::Handheld(handheld) => handheld.screen.shaped(shape),
        // Games for it take any size, and most are made for a wide one.
        Decor::Pc => ABOVE_TITLE,
    }
}

/// How many of the episodes that come next there is room for.
pub const NEXT_EPISODES: usize = 3;

/// Where a video is: in the middle, unless it is one of several `episodes`.
pub fn area_of_video(episodes: bool) -> Area {
    let x = match episodes {
        true => BESIDE_EPISODES.x,
        false => (WIDTH - BESIDE_EPISODES.width) / 2,
    };
    Area {
        x,
        ..BESIDE_EPISODES
    }
}

/// The places on the gamepad of a console that are pressed, where this is `held` on the one of the
/// user, and `buttons` says what is pressed for each.
pub fn pressed(buttons: &Buttons, held: &[Control]) -> Vec<Control> {
    let places = buttons.iter();
    let pressed = places.filter(|(_, press)| held.contains(press));
    pressed.map(|(place, _)| place).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_game_is_on_the_sheet_with_room_for_what_is_around() {
        let shapes = [Aspect::Core, Aspect::Standard, Aspect::Wide];
        for system in System::ALL {
            for aspect in shapes {
                let area = area(system, aspect);
                assert!(area.x + area.width < WIDTH, "{system:?} {area:?}");
                assert!(area.y + area.height < HEIGHT, "{system:?} {area:?}");
                assert!(area.width >= 400 && area.height >= 200, "{system:?}");
            }
        }
    }

    #[test]
    fn a_game_has_the_shape_of_its_console_unless_the_user_says_another() {
        let of = |system, aspect| {
            let Area {
                x,
                y,
                width,
                height,
            } = area(system, aspect);
            (x, y, width, height)
        };
        assert_eq!(of(System::Snes, Aspect::Core), (88, 54, 720, 540));
        assert_eq!(of(System::Snes, Aspect::Wide), (44, 44, 912, 513));
        assert_eq!(of(System::Wii, Aspect::Core), (44, 44, 912, 513));
        assert_eq!(of(System::Wii, Aspect::Standard), (88, 54, 720, 540));
        assert_eq!(of(System::Vectrex, Aspect::Core), (232, 54, 432, 540));
        assert_eq!(of(System::Pc, Aspect::Standard), (112, 36, 1056, 594));
        assert_eq!(
            area(System::Snes, Aspect::Core).fractions()[2..],
            [0.5625, 0.75]
        );
    }

    #[test]
    fn a_game_fills_the_screen_of_its_handheld() {
        for system in System::ALL {
            if let Decor::Handheld(handheld) = Decor::of(system) {
                let (game, screen) = (area(system, Aspect::Core), handheld.screen);
                assert!(screen.width - game.width <= 2, "{system:?} {game:?}");
                assert!(screen.height - game.height <= 2, "{system:?} {game:?}");
            }
        }
    }

    #[test]
    fn what_is_pressed_is_found_where_the_user_put_it() {
        let usual = Buttons::default();
        let held = [Control::South, Control::Left];
        assert_eq!(pressed(&usual, &held), [Control::Left, Control::South]);
        let other = usual.with(Control::East, Control::South);
        assert_eq!(pressed(&other, &held), [Control::Left, Control::East]);
        assert!(pressed(&other, &[]).is_empty());
    }
}
