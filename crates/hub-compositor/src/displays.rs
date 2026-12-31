//! Which display shows, and how (ADR-0096). Hub says once what the user wants of every display it
//! knows. What that means for those that are connected is found out here, so that it is so even
//! while Hub is busy, or gone.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use calloop::RegistrationToken;
use calloop::timer::{TimeoutAction, Timer};
use hub_pipe::compositor::{Display, DisplayMode, Said, TRIAL};

use crate::color::Best;
use crate::screen::Screen;

/// How the names begin of where displays are connected that are part of the machine.
const BUILT_IN: [&str; 3] = ["eDP-", "LVDS-", "DSI-"];

/// How long Hub has to say what is wanted, before the first display is turned on without that.
pub const SAID_WITHIN: Duration = Duration::from_millis(500);

/// Whether a display at this `port` is a part of the machine.
pub fn is_built_in(port: &str) -> bool {
    BUILT_IN.iter().any(|begin| port.starts_with(begin))
}

/// What the user wants.
#[derive(Clone, PartialEq, Default, Debug)]
pub struct Wanted {
    /// The id of the display that is chosen.
    pub display: Option<String>,
    /// How displays are to show something, by their ids.
    pub modes: BTreeMap<String, DisplayMode>,
    /// The ids of those that are to wait for the frames of what is played.
    pub variable: BTreeSet<String>,
    /// The ids of those that are to have HDR while something with that is played.
    pub hdr: BTreeSet<String>,
}

/// One way to show something: on which of the displays, and how.
pub type Attempt = (usize, DisplayMode);

impl Wanted {
    /// What to try with the displays that are `there`, the best first. Not all that a display says
    /// it can do does the graphics card do.
    ///
    /// The one that is chosen comes first, and then those that are not built in. Each has the mode that
    /// is wanted for it, if it knows that, and then the one it prefers.
    pub fn attempts(&self, there: &[Display]) -> Vec<Attempt> {
        let mut order: Vec<_> = there.iter().enumerate().collect();
        order.sort_by_key(|(_, display)| {
            let is_chosen = self.display.as_ref() == Some(&display.id);
            (!is_chosen, display.built_in)
        });
        let of_one = |(at, display): (usize, &Display)| {
            let own = self.modes.get(&display.id);
            let own = own.and_then(|own| nearest(*own, &display.modes));
            let usual = display.modes.first().copied();
            let usual = usual.filter(|usual| own != Some(*usual));
            own.into_iter().chain(usual).map(move |mode| (at, mode))
        };
        order.into_iter().flat_map(of_one).collect()
    }
}

/// The one of `modes` that is `wanted`. Rates are not always counted to the same thousandth, and people
/// write 60 for much that is only near to it.
fn nearest(wanted: DisplayMode, modes: &[DisplayMode]) -> Option<DisplayMode> {
    let far = |mode: &DisplayMode| mode.refresh.abs_diff(wanted.refresh);
    let same = |mode: &&DisplayMode| {
        (mode.width, mode.height) == (wanted.width, wanted.height) && far(mode) < 500
    };
    modes
        .iter()
        .filter(same)
        .min_by_key(|mode| far(mode))
        .copied()
}

/// The displays there are.
#[derive(Default)]
pub struct There {
    pub all: Vec<Display>,
    /// Which one shows, and how, if that is known.
    pub shown: Option<(String, DisplayMode)>,
    /// Whether the one that is wanted is at another graphics card.
    pub is_elsewhere: bool,
}

/// What came of looking for a display.
#[derive(Default)]
pub struct Looked {
    /// Whether another one shows now, or in another way.
    pub is_other: bool,
    /// Whether the best one could not be had.
    pub is_refused: bool,
}

/// What was asked for, and what Hub knows of it.
#[derive(Default)]
pub struct Wishes {
    kept: Wanted,
    /// What is tried out, and what ends that.
    trial: Option<(Wanted, RegistrationToken)>,
    /// Whether anything was looked for yet.
    has_looked: bool,
    /// What Hub was told last.
    told: Option<Said>,
}

impl Wishes {
    /// Whether the display with this `id` is to wait for frames now. Those of Hub itself come whenever
    /// something moves, and some displays flicker with that, so it is only for a player that `has_pace`.
    /// While just this is tried out, it is seen at once whether the display bears it.
    fn varies(&self, id: &str, has_pace: bool) -> bool {
        self.counts(|wanted| wanted.variable.contains(id), has_pace)
    }

    /// Whether the display with this `id` is to have HDR now. That is for what is played with it, `has_hdr`: what
    /// is usual looks best on a display that is as usual.
    fn has_hdr(&self, id: &str, has_hdr: bool) -> bool {
        self.counts(|wanted| wanted.hdr.contains(id), has_hdr)
    }

    /// Whether what is wanted by `is_on` counts now, if it is `needed`. It always does while just that is tried.
    fn counts(&self, is_on: impl Fn(&Wanted) -> bool, needed: bool) -> bool {
        let is_kept = is_on(&self.kept);
        match &self.trial {
            Some((tried, _)) => is_on(tried) && (needed || !is_kept),
            None => is_kept && needed,
        }
    }
}

impl Screen {
    /// The display that shows, if that is known.
    fn shown_display(&self) -> Option<Display> {
        let There { all, shown, .. } = self.backend.displays();
        let (id, _) = shown?;
        all.into_iter().find(|display| display.id == id)
    }

    /// Has the display wait for the frames of what is played, and have HDR, if it is to do that now, or not any
    /// more.
    pub(crate) fn settle(&mut self) {
        self.settle_hdr();
        // After that, which may have the display begin anew.
        let varies = self.shown_display().is_some_and(|display| {
            display.variable && self.wishes.varies(&display.id, self.has_own_pace())
        });
        self.backend.vary(varies);
    }

    fn settle_hdr(&mut self) {
        let display = self.shown_display().filter(|display| display.hdr);
        let wants = |has_hdr| {
            let display = display.as_ref();
            display.is_some_and(|display| self.wishes.has_hdr(&display.id, has_hdr))
        };
        // A filter is for usual colors. A player that is told so has them.
        let may = self.look.is_none() && !self.is_refused && wants(true);
        let brightness = self.backend.brightness().filter(|_| may);
        let has_hdr = self.plays_hdr();
        let is_on = brightness.is_some() && wants(has_hdr);
        self.had_hdr = has_hdr;
        self.colors
            .prefer(brightness.map_or(Best::Usual, Best::Hdr));
        if is_on == self.backend.has_hdr() {
            return;
        }
        tracing::info!(is_on, "HDR");
        if !self.backend.set_hdr(is_on) {
            // It is not tried again for each frame, and the player is told.
            self.is_refused = true;
            self.colors.prefer(Best::Usual);
        }
        // What was on its way is gone.
        self.is_due = true;
        self.wanted();
    }

    /// Shows on what is `wanted`, from now on or on `trial`.
    pub fn want(&mut self, wanted: Wanted, trial: bool) {
        self.end_trial();
        self.is_refused = false;
        if trial {
            let timer = Timer::from_duration(TRIAL);
            let ended = self.events.insert_source(timer, |_, (), screen| {
                tracing::info!("nobody kept the display");
                screen.wishes.trial = None;
                screen.look();
                TimeoutAction::Drop
            });
            match ended {
                Ok(token) => self.wishes.trial = Some((wanted, token)),
                Err(error) => tracing::error!(%error, "a trial would not end"),
            }
        } else {
            self.wishes.kept = wanted;
        }
        self.look();
    }

    /// Turns on what is there, if Hub says nothing about it for a while.
    pub fn look_soon(&mut self) {
        let timer = Timer::from_duration(SAID_WITHIN);
        let looked = self.events.insert_source(timer, |_, (), screen| {
            if !screen.wishes.has_looked {
                screen.look();
            }
            TimeoutAction::Drop
        });
        if let Err(error) = looked {
            tracing::error!(%error, "nothing waits for Hub");
            self.look();
        }
    }

    fn end_trial(&mut self) {
        if let Some((_, timer)) = self.wishes.trial.take() {
            self.events.remove(timer);
        }
    }

    /// Finds out which displays there are now, and shows on the right one.
    pub fn look(&mut self) {
        self.wishes.has_looked = true;
        let mut looked = self.look_once();
        if looked.is_refused && self.wishes.trial.is_some() {
            tracing::warn!("this cannot be tried");
            self.end_trial();
            looked.is_other |= self.look_once().is_other;
        }
        if looked.is_other {
            self.resize();
            self.wanted();
        }
        self.settle();
        self.tell_displays();
    }

    /// Displays came or went, which matters once anything was looked for.
    pub fn look_again(&mut self) {
        if self.wishes.has_looked {
            self.look();
        }
    }

    fn look_once(&mut self) -> Looked {
        let trial = self.wishes.trial.as_ref().map(|(wanted, _)| wanted);
        self.backend.look(trial.unwrap_or(&self.wishes.kept))
    }

    fn tell_displays(&mut self) {
        let There {
            all,
            shown,
            is_elsewhere,
        } = self.backend.displays();
        let trial = self.wishes.trial.is_some();
        let said = Said::Displays {
            all,
            shown,
            trial,
            elsewhere: is_elsewhere,
        };
        if let Some(pipe) = &self.pipe
            && self.wishes.told.as_ref() != Some(&said)
        {
            pipe.say(&said);
            self.wishes.told = Some(said);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn mode(width: u32, height: u32, refresh: u32) -> DisplayMode {
        DisplayMode {
            width,
            height,
            refresh,
        }
    }

    const UHD: DisplayMode = mode(3840, 2160, 60_000);
    const FAST: DisplayMode = mode(1920, 1080, 120_000);
    const HD: DisplayMode = mode(1920, 1080, 60_000);
    const PANEL: DisplayMode = mode(1920, 1200, 60_000);

    fn display(id: &str, built_in: bool, modes: &[DisplayMode]) -> Display {
        Display {
            id: id.into(),
            name: id.into(),
            port: id.into(),
            built_in,
            modes: modes.into(),
            other_card: false,
            variable: false,
            hdr: false,
        }
    }

    fn panel() -> Display {
        display("panel", true, &[PANEL, HD])
    }

    fn tv() -> Display {
        display("tv", false, &[UHD, FAST, HD])
    }

    fn beamer() -> Display {
        display("beamer", false, &[HD])
    }

    fn wanted(display: Option<&str>, modes: &[(&str, DisplayMode)]) -> Wanted {
        let modes = modes.iter().map(|(id, mode)| ((*id).into(), *mode));
        Wanted {
            display: display.map(Into::into),
            modes: modes.collect(),
            ..Wanted::default()
        }
    }

    fn best(wanted: &Wanted, there: &[Display]) -> Option<(String, DisplayMode)> {
        let first = wanted.attempts(there).into_iter().next();
        first.map(|(at, mode)| (there[at].id.clone(), mode))
    }

    fn is(id: &str, mode: DisplayMode) -> Option<(String, DisplayMode)> {
        Some((id.into(), mode))
    }

    #[test]
    fn it_is_one_that_is_not_built_in_as_it_prefers() {
        let nothing = Wanted::default();
        assert_eq!(best(&nothing, &[panel(), tv()]), is("tv", UHD));
        assert_eq!(best(&nothing, &[panel()]), is("panel", PANEL));
    }

    #[test]
    fn it_goes_to_what_is_left_and_comes_back() {
        let wanted = wanted(Some("tv"), &[("tv", FAST), ("panel", HD)]);
        let all = [beamer(), panel(), tv()];
        assert_eq!(best(&wanted, &all), is("tv", FAST));
        // It is pulled out, and then the other.
        assert_eq!(best(&wanted, &all[..2]), is("beamer", HD));
        assert_eq!(best(&wanted, &all[1..2]), is("panel", HD));
        assert_eq!(best(&wanted, &[]), None);
        // It is there again, perhaps in another place.
        assert_eq!(best(&wanted, &[tv(), beamer(), panel()]), is("tv", FAST));
    }

    #[test]
    fn one_that_is_built_in_can_be_chosen() {
        let wanted = wanted(Some("panel"), &[]);
        assert_eq!(best(&wanted, &[panel(), tv()]), is("panel", PANEL));
    }

    #[test]
    fn what_a_display_does_not_do_is_what_it_prefers() {
        // Of a display that says something else now.
        let unknown = wanted(None, &[("beamer", UHD)]);
        assert_eq!(best(&unknown, &[beamer()]), is("beamer", HD));
        let faster = wanted(None, &[("beamer", FAST)]);
        assert_eq!(best(&faster, &[beamer()]), is("beamer", HD));
    }

    #[test]
    fn a_rate_is_the_nearest_one() {
        let film = mode(1920, 1080, 59_940);
        let tv = display("tv", false, &[UHD, HD, film]);
        let of = |refresh| {
            let wanted = wanted(None, &[("tv", mode(1920, 1080, refresh))]);
            best(&wanted, std::slice::from_ref(&tv))
        };
        assert_eq!(of(60_000), is("tv", HD));
        assert_eq!(of(59_939), is("tv", film));
        assert_eq!(of(60_004), is("tv", HD));
    }

    #[test]
    fn everything_is_tried_until_something_shows() {
        let wanted = wanted(Some("tv"), &[("tv", FAST), ("panel", PANEL)]);
        // The card can refuse any of it.
        assert_eq!(
            wanted.attempts(&[panel(), tv(), beamer()]),
            [(1, FAST), (1, UHD), (2, HD), (0, PANEL)]
        );
        let without_modes = [display("odd", false, &[])];
        assert!(wanted.attempts(&without_modes).is_empty());
    }

    #[test]
    fn a_display_waits_only_for_what_has_a_pace() {
        let with = |ids: &[&str]| Wanted {
            variable: ids.iter().map(|id| (*id).into()).collect(),
            ..Wanted::default()
        };
        let mut wishes = Wishes {
            kept: with(&["tv"]),
            ..Wishes::default()
        };
        assert!(wishes.varies("tv", true) && !wishes.varies("tv", false));
        assert!(!wishes.varies("panel", true));

        let mut events = calloop::EventLoop::<()>::try_new().unwrap();
        let timer = Timer::from_duration(TRIAL);
        let handle = events.handle();
        let token = handle.insert_source(timer, |_, (), ()| TimeoutAction::Drop);
        wishes.trial = Some((with(&["tv", "panel"]), token.unwrap()));
        // What is new in it shows at once, and the rest is as before.
        assert!(wishes.varies("panel", false) && !wishes.varies("tv", false));
        assert!(wishes.varies("tv", true));
        // Nothing of that is about HDR.
        assert!(!wishes.has_hdr("tv", true) && !wishes.has_hdr("panel", false));
        drop(events.dispatch(Duration::ZERO, &mut ()));
    }
}
