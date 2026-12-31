//! What there is to show on, and how (ADR-0096). The compositor finds out which display that means:
//! it has to know that while Hub is busy, too.

use std::collections::{BTreeMap, BTreeSet};

/// How a display shows something.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DisplayMode {
    /// In pixels.
    pub width: u32,
    pub height: u32,
    /// How often it shows something new, in thousandths of a hertz.
    pub refresh: u32,
}

/// A display that is connected.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct Display {
    /// What it is known by.
    pub id: String,
    pub name: String,
    /// Where it is connected.
    pub port: String,
    /// Whether it is a part of the machine.
    pub is_built_in: bool,
    /// What it can show, the one it prefers first. None on a desktop, which sees to that.
    pub modes: Vec<DisplayMode>,
    /// Whether another graphics card has it than the one that draws now.
    pub is_at_other_card: bool,
    /// Whether it can wait for the frames of a game or a video.
    pub is_variable: bool,
    /// Whether it can show HDR.
    pub has_hdr: bool,
}

/// What the user wants of displays, whether they are connected or not.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct DisplayChoice {
    /// The id of the one to show on, if that is not to be found out.
    pub display: Option<String>,
    /// How displays are to show something, by their ids, where that is not what they prefer.
    pub modes: BTreeMap<String, DisplayMode>,
    /// The ids of those that are to wait for the frames of games and videos.
    pub variable: BTreeSet<String>,
    /// The ids of those that are to show films with HDR so.
    pub hdr: BTreeSet<String>,
}

/// The displays there are, and what is chosen.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct Displays {
    pub all: Vec<Display>,
    /// The id of the one that shows, and how. Nothing on a desktop, or if none does.
    pub shown: Option<(String, DisplayMode)>,
    /// Whether that is only tried out, and goes back by itself.
    pub is_on_trial: bool,
    pub choice: DisplayChoice,
}

/// What is to be done about displays.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum DisplayRequest {
    /// Go by this, which changes nothing that is seen now.
    Set(DisplayChoice),
    /// Try this out.
    Try(DisplayChoice),
    /// Go on with what is tried out.
    Keep,
    /// Go back to what was before it.
    Back,
}

impl DisplayMode {
    pub fn size(self) -> (u32, u32) {
        (self.width, self.height)
    }
}

impl Displays {
    /// The display that shows, and how, if there is more to say about it.
    pub(crate) fn shown(&self) -> Option<(&Display, DisplayMode)> {
        let (id, mode) = self.shown.as_ref()?;
        let display = self.all.iter().find(|display| display.id == *id)?;
        Some((display, *mode))
    }

    /// The sizes that `display` can show, the widest first.
    pub(crate) fn sizes(display: &Display) -> Vec<(u32, u32)> {
        let mut sizes: Vec<_> = display.modes.iter().map(|mode| mode.size()).collect();
        sizes.sort_unstable_by(|one, other| other.cmp(one));
        sizes.dedup();
        sizes
    }

    /// How `display` can show something of this `size`, the fastest first.
    pub(crate) fn modes_of(display: &Display, size: (u32, u32)) -> Vec<DisplayMode> {
        let modes = display.modes.iter().copied();
        let mut modes: Vec<_> = modes.filter(|mode| mode.size() == size).collect();
        modes.sort_unstable_by_key(|mode| std::cmp::Reverse(mode.refresh));
        modes
    }

    /// What to ask for, to have this display shown on, or the best one.
    pub(crate) fn on(&self, display: Option<&Display>) -> DisplayRequest {
        let choice = DisplayChoice {
            display: display.map(|display| display.id.clone()),
            ..self.choice.clone()
        };
        let may_be_at_other_card = match display {
            Some(display) => display.is_at_other_card,
            None => self.all.iter().any(|display| display.is_at_other_card),
        };
        // Hub starts anew for that, and nothing would be left of a trial.
        match may_be_at_other_card {
            true => DisplayRequest::Set(choice),
            false => self.ask(choice),
        }
    }

    /// What to ask for, to have `display` show something in this `mode`.
    pub(crate) fn as_mode(&self, display: &Display, mode: DisplayMode) -> DisplayRequest {
        let mut choice = self.choice.clone();
        match display.modes.first() {
            // Whatever that will be.
            Some(preferred) if *preferred == mode => choice.modes.remove(&display.id),
            _ => choice.modes.insert(display.id.clone(), mode),
        };
        self.ask(choice)
    }

    /// The same for one of this `size`, as fast as now, or as near to that as it can.
    pub(crate) fn as_size(&self, display: &Display, size: (u32, u32)) -> DisplayRequest {
        let now = self.shown.as_ref().map_or(0, |(_, mode)| mode.refresh);
        let modes = Self::modes_of(display, size).into_iter();
        match modes.min_by_key(|mode| mode.refresh.abs_diff(now)) {
            Some(mode) => self.as_mode(display, mode),
            None => DisplayRequest::Set(self.choice.clone()),
        }
    }

    /// Whether the display that shows waits for the frames of games and videos.
    pub fn is_variable(&self) -> bool {
        let shown = self.shown();
        shown.is_some_and(|(it, _)| it.is_variable && self.choice.variable.contains(&it.id))
    }

    /// What to ask for, to have `display`, which shows now, wait for frames or not.
    pub(crate) fn as_variable(&self, display: &Display, on: bool) -> DisplayRequest {
        self.turned(display, on, |choice| &mut choice.variable)
    }

    /// Whether the display that shows has HDR for films with that.
    pub(crate) fn has_hdr(&self) -> bool {
        let shown = self.shown();
        shown.is_some_and(|(it, _)| it.has_hdr && self.choice.hdr.contains(&it.id))
    }

    /// What to ask for, to have films with HDR be shown so on `display`, which shows now, or not.
    pub(crate) fn as_hdr(&self, display: &Display, on: bool) -> DisplayRequest {
        self.turned(display, on, |choice| &mut choice.hdr)
    }

    fn turned(
        &self,
        display: &Display,
        on: bool,
        those: impl Fn(&mut DisplayChoice) -> &mut BTreeSet<String>,
    ) -> DisplayRequest {
        let mut choice = self.choice.clone();
        if on {
            those(&mut choice).insert(display.id.clone());
        } else {
            those(&mut choice).remove(&display.id);
        }
        // Not every display bears it. Without it, all is as Hub itself always shows.
        match on {
            true => DisplayRequest::Try(choice),
            false => DisplayRequest::Set(choice),
        }
    }

    /// Nobody has to say whether to keep what shows already.
    fn ask(&self, choice: DisplayChoice) -> DisplayRequest {
        let is_shown = self.shown().is_some_and(|(display, mode)| {
            let is_on = match &choice.display {
                Some(id) => *id == display.id,
                None => self.choice.display.is_none(),
            };
            let wanted = choice.modes.get(&display.id);
            is_on && wanted.or(display.modes.first()) == Some(&mode)
        });
        if is_shown || choice == self.choice {
            DisplayRequest::Set(choice)
        } else {
            DisplayRequest::Try(choice)
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) const fn mode(width: u32, height: u32, refresh: u32) -> DisplayMode {
        DisplayMode {
            width,
            height,
            refresh,
        }
    }

    const UHD: DisplayMode = mode(3840, 2160, 60_000);
    const FAST: DisplayMode = mode(1920, 1080, 119_880);
    const HD: DisplayMode = mode(1920, 1080, 60_000);
    const TALL: DisplayMode = mode(1920, 1200, 60_000);

    /// A television that shows as `now`, beside the display of a laptop.
    pub(crate) fn displays(now: DisplayMode) -> Displays {
        let tv = Display {
            id: "tv".into(),
            name: "BRAVIA".into(),
            port: "HDMI-A-1".into(),
            is_built_in: false,
            modes: vec![UHD, HD, FAST, mode(1920, 1080, 50_000)],
            is_at_other_card: false,
            is_variable: true,
            has_hdr: true,
        };
        let panel = Display {
            id: "panel".into(),
            port: "eDP-1".into(),
            is_built_in: true,
            modes: vec![TALL, HD],
            ..Display::default()
        };
        Displays {
            all: vec![tv, panel],
            shown: Some(("tv".into(), now)),
            ..Displays::default()
        }
    }

    fn choice(display: Option<&str>, modes: &[(&str, DisplayMode)]) -> DisplayChoice {
        let modes = modes.iter().map(|(id, mode)| ((*id).into(), *mode));
        DisplayChoice {
            display: display.map(Into::into),
            modes: modes.collect(),
            ..DisplayChoice::default()
        }
    }

    #[test]
    fn a_display_shows_what_it_can() {
        let displays = displays(UHD);
        let tv = &displays.all[0];
        assert_eq!(Displays::sizes(tv), [UHD.size(), HD.size()]);
        let rates = Displays::modes_of(tv, HD.size()).into_iter();
        let rates: Vec<_> = rates.map(|mode| mode.refresh).collect();
        assert_eq!(rates, [119_880, 60_000, 50_000]);
    }

    #[test]
    fn another_size_stays_as_fast_as_it_can() {
        let slow = displays(UHD);
        let tried = slow.as_size(&slow.all[0], HD.size());
        assert_eq!(tried, DisplayRequest::Try(choice(None, &[("tv", HD)])));
        let mut fast = displays(FAST);
        fast.choice = choice(None, &[("tv", FAST)]);
        // What it prefers needs no word.
        let tried = fast.as_size(&fast.all[0], UHD.size());
        assert_eq!(tried, DisplayRequest::Try(choice(None, &[])));
    }

    #[test]
    fn what_shows_already_needs_no_trial() {
        let mut displays = displays(UHD);
        let tv = displays.all[0].clone();
        let panel = displays.all[1].clone();
        let set = DisplayRequest::Set;
        assert_eq!(displays.on(Some(&tv)), set(choice(Some("tv"), &[])));
        assert_eq!(displays.on(None), set(choice(None, &[])));
        assert_eq!(displays.as_size(&tv, UHD.size()), set(choice(None, &[])));
        let tried = DisplayRequest::Try(choice(Some("panel"), &[]));
        assert_eq!(displays.on(Some(&panel)), tried);

        displays.choice = choice(Some("tv"), &[]);
        // Which one that is, is not known here.
        assert_eq!(displays.on(None), DisplayRequest::Try(choice(None, &[])));
    }

    #[test]
    fn waiting_for_frames_is_tried_but_not_doing_so_is_not() {
        let mut displays = displays(UHD);
        let tv = displays.all[0].clone();
        assert!(!displays.is_variable());
        let on = DisplayChoice {
            variable: ["tv".into()].into(),
            ..choice(None, &[])
        };
        let tried = DisplayRequest::Try(on.clone());
        assert_eq!(displays.as_variable(&tv, true), tried);
        displays.choice = on;
        assert!(displays.is_variable());
        let off = DisplayRequest::Set(choice(None, &[]));
        assert_eq!(displays.as_variable(&tv, false), off);
        // Nothing of that is about HDR.
        assert!(!displays.has_hdr());
        let hdr = DisplayChoice {
            hdr: ["tv".into()].into(),
            ..displays.choice.clone()
        };
        let tried = DisplayRequest::Try(hdr.clone());
        assert_eq!(displays.as_hdr(&tv, true), tried);
        displays.choice = hdr;
        assert!(displays.has_hdr());
        // It may be another one by the same name.
        displays.all[0].is_variable = false;
        displays.all[0].has_hdr = false;
        assert!(!displays.is_variable() && !displays.has_hdr());
    }

    #[test]
    fn a_display_of_another_card_cannot_be_tried() {
        let mut displays = displays(UHD);
        displays.choice = choice(Some("tv"), &[]);
        displays.all[1].is_at_other_card = true;
        let panel = displays.all[1].clone();
        let set = DisplayRequest::Set;
        assert_eq!(displays.on(Some(&panel)), set(choice(Some("panel"), &[])));
        assert_eq!(displays.on(None), set(choice(None, &[])));
    }
}
