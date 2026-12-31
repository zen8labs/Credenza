//! What Hub asks the `hub-compositor` for, and what that says.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use serde::{Deserialize, Serialize};

/// How long a display is on trial, before all is as it was again.
pub const TRIAL: Duration = Duration::from_secs(15);

/// Whose windows are where. Each has a Wayland display of its own, so that nobody has to guess whose
/// a window is, and only Hub can have the screen recorded.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Layer {
    /// Hub itself, behind all others.
    Hub,
    /// What Hub has around a player: the first window is under that, and any other over it.
    Around,
    /// What is played, or any other program that Hub opens.
    #[default]
    Player,
    /// What is opened from the overlay, over everything.
    Over,
}

impl Layer {
    pub const ALL: [Self; 4] = [Self::Hub, Self::Around, Self::Player, Self::Over];

    /// The name of its display, in the folder that the compositor was given.
    pub fn socket(self) -> &'static str {
        match self {
            Self::Hub => "hub",
            Self::Around => "around",
            Self::Player => "player",
            Self::Over => "over",
        }
    }
}

/// How a display shows something.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Debug)]
pub struct DisplayMode {
    /// In pixels, here and below.
    pub width: u32,
    pub height: u32,
    /// How often it shows something new, in thousandths of a hertz.
    pub refresh: u32,
}

/// A display that is connected.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub struct Display {
    /// What it is known by, also when it is connected somewhere else if it has a number of its own.
    pub id: String,
    /// What its maker or the desktop calls it, or else where it is connected.
    pub name: String,
    /// Where it is connected.
    pub port: String,
    /// Whether it is a part of the machine.
    #[serde(default)]
    pub built_in: bool,
    /// What it can show, the one it prefers first. None on a desktop, which sees to that.
    #[serde(default)]
    pub modes: Vec<DisplayMode>,
    /// Whether it is plugged into another graphics card than the one that draws. How it can show
    /// something is not known then.
    #[serde(default)]
    pub other_card: bool,
    /// Whether it can wait for a frame, rather than show one at its own rate. A desktop does not say.
    #[serde(default)]
    pub variable: bool,
    /// Whether it can show HDR. A desktop does not say.
    #[serde(default)]
    pub hdr: bool,
}

/// How what is played is to look.
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
#[serde(rename_all = "kebab-case")]
pub enum Filter {
    /// As on a tube, with its lines and its mask.
    Crt,
    /// The same behind glass that bends.
    CurvedCrt,
    /// As on the screen of a handheld, with a gap between its pixels.
    Lcd,
    /// With pixels that are all as large as each other, and have straight edges.
    Sharp,
}

/// How bright the colors of the player are around it.
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
#[serde(rename_all = "kebab-case")]
pub enum Light {
    /// Text can be read on it, whatever the player shows.
    Soft,
    /// As on a wall behind it. What is to be read has something darker below it.
    Bright,
}

/// What Hub asks the compositor for.
#[derive(Clone, PartialEq, Serialize, Deserialize, Debug)]
#[serde(tag = "method", content = "params", rename_all = "kebab-case")]
pub enum Asked {
    /// A player is about to come, or is over. Between two windows of one that was seen, what it
    /// showed last stays. With `overlay_key`, Shift+Tab is for Hub meanwhile. One with a pace of its own,
    /// as a game or a video has, is what a display waits for, if it does that.
    Plays {
        on: bool,
        #[serde(default)]
        overlay_key: bool,
        #[serde(default)]
        own_pace: bool,
    },
    /// The player was asked to end. What it opens from now on is not to be seen.
    Ends,
    /// The player is to have this part of the sheet, or all of the screen: how far from the left
    /// and from the top, how wide and how high, in fractions of it.
    /// With a `glow`, what is around it has its colors, and the first window is over that.
    Region {
        part: Option<[f32; 4]>,
        #[serde(default)]
        glow: Option<Light>,
    },
    /// The player is to look so, until the next one plays. Its picture has this shape, how wide for how
    /// high, and is as large as it can be in the middle of its window, or fills that. The console had this
    /// many pixels, as far as that is known: without, there is no [`Filter::Lcd`] and no [`Filter::Sharp`].
    Filter {
        filter: Option<Filter>,
        #[serde(default)]
        shape: Option<(u16, u16)>,
        #[serde(default)]
        columns: Option<u16>,
        #[serde(default)]
        lines: Option<u16>,
    },
    /// The window is to fill the screen of the desktop, or not.
    Fullscreen { on: bool },
    /// What to show on, now and whenever displays come and go.
    Display {
        /// The id of the one that is chosen, if one is. Without that one it is as if none was.
        display: Option<String>,
        /// How they are to show something, by their ids. The others do as they prefer.
        #[serde(default)]
        modes: BTreeMap<String, DisplayMode>,
        /// The ids of those that are to wait for the frames of what is played, as far as they can.
        #[serde(default)]
        variable: BTreeSet<String>,
        /// The ids of those that are to have HDR while something with that is played, as far as they can.
        #[serde(default)]
        hdr: BTreeSet<String>,
        /// Whether it is as before again after [`TRIAL`], unless this is asked for without a trial until
        /// then.
        #[serde(default)]
        trial: bool,
    },
    /// How keys are read, for all windows: by this layout of XKB, and held ones repeat after `delay`
    /// milliseconds, `rate` times a second.
    Keyboard {
        layout: String,
        variant: String,
        delay: u32,
        rate: u32,
    },
    /// How the mouse moves the pointer and scrolls. What is not said of it stays with the desktop, if
    /// there is one.
    Mouse {
        /// From -5 to 5.
        speed: i32,
        accelerates: bool,
        /// In percent of what is usual.
        scroll: u32,
        natural: bool,
        left_handed: bool,
    },
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, Debug)]
#[serde(tag = "method", content = "params", rename_all = "kebab-case")]
pub enum Said {
    /// Windows can come, to the displays of all [layers](Layer).
    Listens {
        /// Whether there is no graphics card that draws, so that the processor has to.
        #[serde(default)]
        by_processor: bool,
    },
    /// There is no screen to be had, for this reason. It ends.
    Fails { why: String },
    /// What there is to show on, whenever that is something else.
    Displays {
        all: Vec<Display>,
        /// The id of the one that shows, and how. A desktop does not say.
        #[serde(default)]
        shown: Option<(String, DisplayMode)>,
        /// Whether that is on trial.
        #[serde(default)]
        trial: bool,
        /// Whether the one to show on is at another graphics card. One card does all the work, so
        /// that takes a compositor that is started anew.
        #[serde(default)]
        elsewhere: bool,
    },
    /// The player shows something.
    Shown,
    /// Shift+Tab was pressed, which the player does not hear if it was started so.
    Overlay,
    /// The user went to the window of the compositor on the desktop, or to another one.
    Focus { on: bool },
}
