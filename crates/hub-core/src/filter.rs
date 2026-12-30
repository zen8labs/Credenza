//! What is done to the picture of games and videos before it is seen, and what has to be known of it for
//! that (ADR-0109).

use crate::controls::Handheld;
use crate::decor;
use crate::player::Aspect;
use crate::system::System;

/// How the picture of a game or a video is to look.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Filter {
    /// As it is.
    #[default]
    Off,
    /// As on a tube, with its lines and its mask.
    Crt,
    /// The same behind glass that bends.
    CurvedCrt,
    /// As on the screen of a handheld, with a gap between its pixels.
    Lcd,
    /// With pixels that are all as large as each other.
    Sharp,
}

impl Filter {
    /// Those there are for videos, and for games of which nobody knows the pixels.
    pub const PLAIN: [Self; 3] = [Self::Off, Self::Crt, Self::CurvedCrt];
    /// All of them.
    pub const ALL: [Self; 5] = [
        Self::Off,
        Self::Crt,
        Self::CurvedCrt,
        Self::Lcd,
        Self::Sharp,
    ];

    /// Those there are for the games of `system`, or for those of more than one.
    pub fn of(system: Option<System>) -> &'static [Self] {
        match system.map(System::pixels) {
            Some((None, _) | (_, None)) => &Self::PLAIN,
            _ => &Self::ALL,
        }
    }

    /// The one after it among `all`.
    #[must_use]
    pub fn next(self, all: &[Self]) -> Self {
        let at = all.iter().position(|filter| *filter == self);
        let next = at.and_then(|at| all.get(at + 1)).or(all.first());
        next.copied().unwrap_or_default()
    }
}

/// What is known of a picture, whatever size it is shown in.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Source {
    /// Its shape, how wide for how high, if there may be something black beside it.
    pub shape: Option<(u16, u16)>,
    /// How many pixels it has from left to right.
    pub columns: Option<u16>,
    /// How many it has from top to bottom.
    pub lines: Option<u16>,
}

impl Source {
    /// The `filter` it is seen through if that one was chosen, maybe for all games at once.
    pub fn seen_through(self, filter: Filter) -> Filter {
        let is_there = self.filters().contains(&filter);
        if is_there { filter } else { Filter::Off }
    }

    /// The filters there are for it.
    pub fn filters(self) -> &'static [Filter] {
        match (self.columns, self.lines) {
            (Some(_), Some(_)) => &Filter::ALL,
            _ => &Filter::PLAIN,
        }
    }

    /// The picture of a game for `system` that is shown in the shape `aspect`.
    pub fn of(system: System, aspect: Aspect) -> Self {
        if system == System::Pc {
            return Self::default();
        }
        let (columns, lines) = system.pixels();
        // Else the picture may be a little narrower than it is said here, and its pixels not be found.
        let is_exact = match aspect {
            Aspect::Standard | Aspect::Wide | Aspect::Stretched => true,
            Aspect::Core => Handheld::of(system).is_some(),
            Aspect::SquarePixels => false,
        };
        Self {
            // A picture that fills the screen has nothing beside it.
            shape: (aspect != Aspect::Stretched).then(|| decor::shape(system, aspect)),
            columns: columns.filter(|_| is_exact),
            lines,
        }
    }
}

impl System {
    /// How many pixels its pictures have from left to right and from top to bottom, as the emulators that
    /// come with Hub hand them over. Nothing where that is not the same for almost all games, or where
    /// nobody saw single pixels. A game that has a few lines more or less only looks a little softer.
    pub const fn pixels(self) -> (Option<u16>, Option<u16>) {
        match self {
            System::GameBoy | System::GameGear => (Some(160), Some(144)),
            System::GameBoyAdvance => (Some(240), Some(160)),
            // One screen below the other.
            System::NintendoDs => (Some(256), Some(384)),
            System::VirtualBoy => (Some(384), Some(224)),
            System::Lynx => (Some(160), Some(102)),
            System::NeoGeoPocket => (Some(160), Some(152)),
            System::WonderSwan => (Some(224), Some(144)),
            System::PlayStationPortable => (Some(480), Some(272)),
            System::Snes => (Some(256), Some(224)),
            System::ColecoVision | System::Sg1000 | System::MasterSystem => (Some(256), Some(192)),
            System::Genesis => (Some(320), Some(224)),
            System::Nes | System::FamicomDisk => (Some(256), Some(224)),
            // As wide as each game wants.
            System::SegaCd | System::Sega32x | System::NeoGeo => (None, Some(224)),
            System::Nintendo64
            | System::Jaguar
            | System::Saturn
            | System::PcEngine
            | System::PcEngineCd
            | System::ThreeDo
            | System::PlayStation => (None, Some(240)),
            System::GameCube
            | System::Wii
            | System::Dreamcast
            | System::PlayStation2
            | System::Xbox => (None, Some(480)),
            _ => (None, None),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_filter_comes_after_another() {
        let round = |all: &[Filter]| {
            let mut seen = vec![Filter::Off];
            loop {
                match seen.last().unwrap().next(all) {
                    Filter::Off => return seen,
                    next => seen.push(next),
                }
            }
        };
        let of = |system, aspect| round(Source::of(system, aspect).filters());
        assert_eq!(of(System::GameBoy, Aspect::Core), Filter::ALL);
        assert_eq!(of(System::Snes, Aspect::Standard), Filter::ALL);
        assert_eq!(of(System::Snes, Aspect::Core), Filter::PLAIN);
        assert_eq!(of(System::PlayStation, Aspect::Standard), Filter::PLAIN);
        assert_eq!(round(Source::default().filters()), Filter::PLAIN);
        let pc = Source::default();
        assert_eq!(pc.seen_through(Filter::Lcd), Filter::Off);
        assert_eq!(pc.seen_through(Filter::Crt), Filter::Crt);
        assert_eq!(Filter::of(None), Filter::ALL);
        assert_eq!(Filter::of(Some(System::Pc)), Filter::PLAIN);
        // One that was chosen for all games, and is none for this one.
        assert_eq!(Filter::Lcd.next(&Filter::PLAIN), Filter::Off);
    }

    #[test]
    fn what_is_known_of_a_picture_depends_on_how_it_is_shown() {
        let of = |system, aspect| {
            let Source {
                shape,
                columns,
                lines,
            } = Source::of(system, aspect);
            (shape, columns, lines)
        };
        assert_eq!(
            of(System::Snes, Aspect::Standard),
            (Some((4, 3)), Some(256), Some(224))
        );
        // Its emulator would show it a little narrower or wider.
        assert_eq!(
            of(System::Snes, Aspect::Core),
            (Some((4, 3)), None, Some(224))
        );
        assert_eq!(
            of(System::PlayStation2, Aspect::Wide),
            (Some((16, 9)), None, Some(480))
        );
        assert_eq!(of(System::GameBoy, Aspect::Stretched).0, None);
        assert_eq!(Source::of(System::Pc, Aspect::Core), Source::default());
    }

    #[test]
    fn the_pixels_of_a_handheld_have_the_shape_of_its_screen() {
        for system in System::ALL {
            let (Some(columns), Some(lines)) = system.pixels() else {
                continue;
            };
            if Handheld::of(system).is_some() && system != System::GameGear {
                let (wide, high) = system.shape();
                let own = f64::from(columns) / f64::from(lines);
                let shown = f64::from(wide) / f64::from(high);
                assert!((own - shown).abs() < 0.02, "{system:?} {own} {shown}");
            }
        }
    }
}
