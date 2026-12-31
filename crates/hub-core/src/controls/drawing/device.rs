//! A gamepad or a handheld as it lies there beside or around a game (ADR-0113): in the colors of the
//! real one, with light on it. In Settings the gamepads have the colors of the interface.
//!
//! In the SVGs `class` says what takes the light: `lit` is a body, `edge` what is let into one, and
//! `key` a cross that stands out.

use super::*;

/// What a game was played with.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Device {
    drawing: &'static Drawing,
    /// The colors of a gamepad. A handheld is drawn in its own.
    paint: Option<Paint>,
    /// How wide and high the sheet is that it is on.
    size: (i16, i16),
    /// Whether what is behind its D-pad is so light that white cannot be told from it.
    is_light: bool,
}

/// A button that is pressed.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Pressed {
    /// Its edge, as the commands of an SVG path.
    pub outline: String,
    /// Where its middle is.
    pub at: (i16, i16),
    /// How wide and high it is.
    pub size: (i16, i16),
    /// Its color as it shines, as `0xRRGGBB`.
    pub color: u32,
    /// That of the light around it.
    pub light: u32,
}

/// What the colors of the drawings are on the real gamepad.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Paint {
    body: u32,
    /// What is let into the body.
    plate: u32,
    /// Smaller parts, and the cable.
    part: u32,
    dark: u32,
    button: u32,
    light: u32,
    red: u32,
}

// What the bodies are drawn in, beside the colors of the buttons.
const SHADE: u32 = 0x1a2138;
const BODY: u32 = 0x323d60;
const PLATE: u32 = 0x232c48;
const PART: u32 = 0x2b3554;

const BRIGHT_RED: u32 = 0xd0263a;

const BLACK: Paint = Paint {
    body: 0x35363d,
    plate: 0x232429,
    part: 0x212227,
    dark: 0x0e0f12,
    button: 0x62656f,
    light: 0xc9ccd4,
    red: BRIGHT_RED,
};
const NES: Paint = Paint {
    body: 0xcdc9c2,
    plate: 0x222226,
    part: 0x77757a,
    dark: 0x1b1b20,
    ..BLACK
};
const FAMICOM: Paint = Paint {
    body: 0x94232f,
    plate: 0xc9a866,
    part: 0xa8894d,
    dark: 0x1f1b1d,
    red: 0x2a2427,
    ..BLACK
};
const SNES: Paint = Paint {
    body: 0xd2d0d6,
    plate: 0xaeacb6,
    part: 0xb7b5be,
    dark: 0x3a3942,
    button: 0xa5a3ad,
    ..BLACK
};
const N64: Paint = Paint {
    body: 0xb1b3b8,
    plate: 0x8f9197,
    part: 0x8f9197,
    dark: 0x3a3b41,
    button: 0x868890,
    ..BLACK
};
const GAMECUBE: Paint = Paint {
    body: 0x5d54a4,
    plate: 0x4a4388,
    part: 0x4a4388,
    dark: 0x26233f,
    button: 0x9093a0,
    ..BLACK
};
const WII: Paint = Paint {
    body: 0xeceef2,
    plate: 0x9aa0ab,
    part: 0xb4b9c3,
    dark: 0x9aa0ab,
    button: 0xc3c7d0,
    light: 0xcdd1d9,
    ..BLACK
};
const DREAMCAST: Paint = Paint {
    body: 0xd7d9de,
    plate: 0xbfc2c9,
    part: 0xbfc2c9,
    dark: 0x4a4e59,
    button: 0xa9adb7,
    ..BLACK
};
const PC_ENGINE: Paint = Paint {
    body: 0xe4e0d6,
    plate: 0xc8c4b9,
    part: 0xada99e,
    dark: 0x3a3a3e,
    button: 0x77757a,
    ..BLACK
};
const INTELLIVISION: Paint = Paint {
    body: 0x5f3f2b,
    plate: 0x2a211c,
    part: 0x8a6b3c,
    dark: 0x2b1d14,
    button: 0xc8a05c,
    light: 0xe0bd78,
    ..BLACK
};
const COLECOVISION: Paint = Paint {
    plate: 0x4a4c54,
    button: 0xb9bcc4,
    ..BLACK
};
const PLAYSTATION: Paint = Paint {
    body: 0xc4c6cb,
    plate: 0x9a9ca3,
    part: 0xa9abb2,
    dark: 0x2c2d33,
    button: 0x74767e,
    ..BLACK
};
const XBOX_360: Paint = Paint {
    body: 0xe4e6ea,
    plate: 0xc6c9d0,
    part: 0xc6c9d0,
    dark: 0x3b3d45,
    button: 0xa4a8b2,
    ..BLACK
};

impl Paint {
    fn of(system: System) -> Self {
        match system {
            System::Nes => NES,
            System::FamicomDisk => FAMICOM,
            System::Snes => SNES,
            System::Nintendo64 => N64,
            System::GameCube => GAMECUBE,
            System::Wii => WII,
            System::Dreamcast => DREAMCAST,
            System::PcEngine | System::PcEngineCd => PC_ENGINE,
            System::Intellivision => INTELLIVISION,
            System::ColecoVision => COLECOVISION,
            System::PlayStation => PLAYSTATION,
            System::Xbox360 | System::Pc => XBOX_360,
            _ => BLACK,
        }
    }

    /// What `color` of a drawing is on the real one.
    fn real(&self, color: u32) -> u32 {
        match color {
            BODY => self.body,
            SHADE => mix(self.body, 0, 0.36),
            PLATE => self.plate,
            PART => self.part,
            DARK => self.dark,
            BUTTON => self.button,
            LIGHT => self.light,
            RED => self.red,
            GREEN => 0x2fa35a,
            BLUE => 0x2f6be0,
            YELLOW => 0xe8b325,
            other => other,
        }
    }
}

/// `one` with this much of `other`.
fn mix(one: u32, other: u32, share: f32) -> u32 {
    let [one, other] = [one, other].map(u32::to_be_bytes);
    let mixed = [0, 1, 2, 3].map(|part| {
        let (one, other) = (f32::from(one[part]), f32::from(other[part]));
        (one + (other - one) * share).round() as u8
    });
    u32::from_be_bytes(mixed)
}

/// How light it looks, from 0 to 1.
fn lightness(color: u32) -> f32 {
    let [_, red, green, blue] = color.to_be_bytes().map(f32::from);
    (0.3 * red + 0.59 * green + 0.11 * blue) / 255.0
}

/// What the light does: from above, on the whole of a body, on the edge of it, and on a button.
const LIGHTS: &str = r##"<linearGradient id="sheen" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#fff" stop-opacity=".3"/><stop offset=".35" stop-color="#fff" stop-opacity=".04"/><stop offset="1" stop-color="#000" stop-opacity=".26"/></linearGradient><linearGradient id="rim" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#fff" stop-opacity=".6"/><stop offset=".3" stop-color="#fff" stop-opacity=".08"/><stop offset="1" stop-color="#000" stop-opacity=".2"/></linearGradient><linearGradient id="key" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#fff" stop-opacity=".3"/><stop offset=".5" stop-color="#fff" stop-opacity=".03"/><stop offset="1" stop-color="#000" stop-opacity=".22"/></linearGradient>"##;

/// What turns what is under a button dark.
const UNDER: &str = r##"fill="#000" fill-opacity=".38" transform="translate(0 5)""##;

/// The `element` of an SVG, filled with something else.
fn filled(element: &str, with: &str) -> String {
    let Some(start) = element.find("fill=\"") else {
        return element.to_string();
    };
    let end = element[start + 6..].find('"');
    let end = end.map_or(element.len(), |end| start + 6 + end + 1);
    format!("{}{with}{}", &element[..start], &element[end..])
}

impl Device {
    /// How much room there is around the sheet for the shadow.
    pub const ROOM: i16 = 48;

    /// The handheld of `system`, or else its gamepad.
    pub fn of(system: System) -> Self {
        match Handheld::of(system) {
            Some(handheld) => Self {
                drawing: &handheld.drawing,
                paint: None,
                size: (1280, 720),
                is_light: handheld.is_light,
            },
            None => {
                let paint = Paint::of(system);
                Self {
                    drawing: Drawing::of(system),
                    paint: Some(paint),
                    size: (Drawing::WIDTH, Drawing::HEIGHT),
                    is_light: lightness(paint.plate) > 0.5,
                }
            }
        }
    }

    fn real(&self, color: u32) -> u32 {
        self.paint.map_or(color, |paint| paint.real(color))
    }

    /// The `element` of a drawing in the real colors.
    fn painted(&self, element: &str) -> String {
        let mut painted = String::with_capacity(element.len());
        let mut rest = element;
        while let Some(at) = rest.find('#') {
            let (before, color) = rest.split_at(at);
            painted.push_str(before);
            let digits = color.get(1..7);
            match digits.and_then(|digits| u32::from_str_radix(digits, 16).ok()) {
                Some(color) => {
                    let _ = write!(painted, "#{:06x}", self.real(color));
                    rest = &rest[at + 7..];
                }
                None => {
                    painted.push('#');
                    rest = &rest[at + 1..];
                }
            }
        }
        painted + rest
    }

    /// It as an SVG, with a shadow and [`ROOM`](Self::ROOM) for that on each side. Nothing is
    /// written on it.
    pub fn svg(&self) -> String {
        let (room, (wide, high)) = (Self::ROOM, self.size);
        let (all_wide, all_high) = (wide + 2 * room, high + 2 * room);
        let area = format!(r#"x="-{room}" y="-{room}" width="{all_wide}" height="{all_high}""#);
        let mut svg = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="-{room} -{room} {all_wide} {all_high}"><defs>{LIGHTS}<filter id="shadow" filterUnits="userSpaceOnUse" {area}><feDropShadow dx="0" dy="14" stdDeviation="13" flood-color="#000" flood-opacity=".5"/></filter></defs><g filter="url(#shadow)">"##
        );
        let elements = self.drawing.body.lines().map(str::trim);
        for element in elements.filter(|line| !line.contains("svg")) {
            let plain = self.painted(element);
            let has = |class: &str| element.contains(&format!(r#"class="{class}""#));
            if has("key") {
                svg += &filled(&plain, UNDER);
            }
            svg += &plain;
            for (class, light) in [
                ("lit", r#"fill="url(#sheen)""#),
                ("key", r#"fill="url(#key)""#),
            ] {
                if has(class) {
                    svg += &filled(&plain, light);
                }
            }
            if has("lit") || has("edge") {
                svg += &filled(&plain, r#"fill="none" stroke="url(#rim)" stroke-width="3""#);
            }
        }
        for spot in self.drawing.spots().filter(|spot| !spot.is_extra) {
            let (outline, color) = (spot.outline(), self.real(spot.color));
            // The arms of a cross are drawn with it, and the ring of a stick is flat.
            let is_flat = matches!(spot.shape, Shape::Ring(_)) || self.is_arm(spot);
            // Writing to a string does not fail.
            let _ = match is_flat {
                true => Ok(()),
                false => write!(
                    svg,
                    r##"<path d="{outline}" {UNDER}/><path d="{outline}" fill="#{color:06x}"/><path d="{outline}" fill="url(#key)"/>"##
                ),
            };
        }
        svg + "</g></svg>"
    }

    /// Whether it is a part of a cross that is in the body.
    fn is_arm(&self, spot: &Spot) -> bool {
        let is_square = matches!(spot.shape, Shape::Rounded(4, 0));
        is_square && spot.color == DARK && self.drawing.body.contains(r#"class="key""#)
    }

    /// How the button at `place` looks while it is pressed, if there is one.
    pub fn pressed(&self, place: Control) -> Option<Pressed> {
        let spot = self.drawing.spot(place).filter(|spot| !spot.is_extra)?;
        let own = self.real(spot.color);
        let (color, light) = match lightness(own) {
            0.0..0.32 if self.is_light => (0xffc93c, 0xffb01f),
            0.0..0.2 => (0xffffff, 0xdbe6ff),
            _ => (mix(own, 0xffffff, 0.86), own),
        };
        Some(Pressed {
            outline: spot.outline(),
            at: spot.at,
            size: spot.size,
            color,
            light,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_is_painted_in_real_colors_and_has_light() {
        for system in System::ALL {
            let svg = Device::of(system).svg();
            assert!(svg.contains("url(#sheen)"), "{system:?}");
            if Handheld::of(system).is_none() {
                for color in [BODY, SHADE, PLATE, PART] {
                    let color = format!("#{color:06x}");
                    assert!(!svg.contains(&color), "{system:?} has {color}");
                }
            }
        }
    }

    #[test]
    fn what_is_pressed_is_told_from_what_is_not() {
        for system in System::ALL {
            let device = Device::of(system);
            for spot in device.drawing.spots().filter(|spot| !spot.is_extra) {
                let pressed = device.pressed(spot.place).unwrap();
                let parts = |color: u32| color.to_be_bytes().map(i32::from);
                let (own, now) = (parts(device.real(spot.color)), parts(pressed.color));
                let apart: i32 = own.iter().zip(now).map(|(a, b)| (a - b).abs()).sum();
                assert!(apart > 60, "{system:?} {:?}", spot.place);
            }
        }
    }

    #[test]
    fn what_a_gamepad_does_not_have_is_never_pressed() {
        assert_eq!(Device::of(System::Nes).pressed(Control::North), None);
        assert!(Device::of(System::Nes).pressed(Control::East).is_some());
    }
}
