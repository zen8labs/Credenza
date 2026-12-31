//! What is played on the [screen of Hub](crate::own_screen), and what Hub has around it: the program of
//! [`surround`].

use std::cell::{Cell, Ref, RefCell};
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use hub_core::{Filter, Mode};
use hub_display::window::decor;
use hub_display::window::overlay::{Choice, Shown};
use hub_players::compositor::{self, Layer, Part, Said};
use hub_traits::{Ended, LaunchError, LaunchPlan, NavInput, Report, Running};
use slint_interpreter::ComponentHandle;

use super::decorated::Played;
use super::{Handoff, reporter};
use crate::awake::Awake;
use crate::own_screen;
use crate::surround::{self, Asked, Press};

/// How something is shown.
pub struct Frame {
    pub mode: Mode,
    /// The filter its picture is seen through. Nothing if there can be none, as it has one of its own.
    pub filter: Option<Filter>,
    /// What it is, unless there is nothing to show around it.
    pub played: Option<Played>,
}

impl Frame {
    /// All over the screen, with nothing around.
    pub fn whole() -> Self {
        Self {
            mode: Mode::Fullscreen,
            filter: None,
            played: None,
        }
    }
}

/// How soon after its start a program ends that cannot be shown. Later it was seen, perhaps by the
/// desktop.
const FAILS_WITHIN: Duration = Duration::from_secs(5);

/// What is on the screen of Hub, or is about to be.
pub(super) struct Framed {
    /// How to have the desktop show it instead, if that is worth trying.
    plain: Option<LaunchPlan>,
    pub(super) mode: Mode,
    pub(super) filter: Option<Filter>,
    pub(super) played: Option<Played>,
    started: Instant,
    /// When it was seen first.
    pub(super) since: Option<Instant>,
    /// Not for what the user only looks something up in.
    _awake: Option<Awake>,
}

/// Has what is called `title` shown like `frame` says, or else all over the screen. Returns how to start
/// it by its `plan`.
pub(super) fn frame(title: &str, plan: LaunchPlan, frame: Option<Frame>) -> (LaunchPlan, Framed) {
    let plain = frame.is_some().then(|| plan.clone());
    // Without a desktop nobody turns the screen off.
    let has_desktop = !own_screen::is_all_there_is();
    let awake = (frame.is_some() && has_desktop).then(|| Awake::keep(title));
    let Frame {
        mode,
        filter,
        played,
    } = frame.unwrap_or_else(Frame::whole);
    let plan = match played {
        // It can get another mode while it plays.
        Some(Played::Video(_)) => compositor::may_glow(plan),
        _ => plan,
    };
    let framed = Framed {
        plain,
        mode,
        filter,
        played,
        started: Instant::now(),
        since: None,
        _awake: awake,
    };
    (plan, framed)
}

impl Framed {
    /// Which part of the screen it has now, if not all of it.
    pub(super) fn part(&self) -> Option<Part> {
        self.played.as_ref()?.part(self.mode)
    }

    /// What has the compositor show it through its filter, if there can be one.
    pub(super) fn filtered(&self) -> Option<String> {
        let source = self.played.as_ref()?.source();
        compositor::filter(self.filter?, source)
    }

    /// Takes in that it ended as `report` says. Returns how to start it for the desktop, if it seems
    /// that it could not be shown here.
    pub(super) fn end(self, report: &Report) -> Option<LaunchPlan> {
        let has_failed = match report {
            Report::Ended(Ended::Exited(code)) => *code != 0,
            Report::Ended(Ended::Crashed(_) | Ended::Unknown) => true,
            Report::Failed(error) => !matches!(error, LaunchError::Script),
            Report::Ended(Ended::Stopped) | Report::Running { .. } | Report::Said(_) => false,
        };
        let was_seen = self.since.is_some() || self.started.elapsed() > FAILS_WITHIN;
        self.plain.filter(|_| has_failed && !was_seen)
    }
}

/// The program that shows what is around players. It is there for as long as Hub is, so that nobody
/// waits for it.
pub(super) struct Around {
    running: Box<dyn Running>,
    reports: Receiver<Report>,
    /// What it shows beside the player.
    decor: RefCell<decor::Shown>,
    /// What the overlay shows, while it is open.
    overlay: RefCell<Option<Shown>>,
    /// Whether that has the focus.
    pub(super) has_focus: Cell<bool>,
}

impl Around {
    fn say(&self, asked: &Asked) {
        if let Some(line) = hub_pipe::line(asked) {
            self.running.say(line);
        }
    }

    /// Has this beside the player.
    pub(super) fn decorate(&self, shown: decor::Shown) {
        if *self.decor.borrow() != shown {
            self.say(&Asked::Decorate(shown.clone()));
            self.decor.replace(shown);
        }
    }

    pub(super) fn has_overlay(&self) -> bool {
        self.overlay.borrow().is_some()
    }

    /// Opens the overlay, or has it show what is so now.
    pub(super) fn show(&self, shown: Shown) {
        if self.overlay.borrow().as_ref() != Some(&shown) {
            self.say(&Asked::Show(shown.clone()));
            self.overlay.replace(Some(shown));
        }
    }

    pub(super) fn hide(&self) {
        if self.overlay.take().is_some() {
            self.say(&Asked::Hide);
        }
    }

    pub(super) fn press(&self, nav: NavInput) {
        if let Some(press) = Press::of(nav) {
            self.say(&Asked::Press(press));
        }
    }
}

impl Handoff {
    /// Takes in what the screen of Hub said.
    pub(super) fn follow_screen(&self) {
        let Some(screen) = &self.screen else { return };
        for said in screen.take() {
            tracing::debug!(?said, "the compositor");
            match said {
                Said::Listens { .. } | Said::Fails { .. } => {}
                Said::Displays { .. } => self.frontend.hear_of_displays(said),
                Said::Shown => {
                    let mut playing = self.playing.borrow_mut();
                    if let Some(framed) = playing.as_mut().and_then(|it| it.framed.as_mut()) {
                        framed.since.get_or_insert_with(Instant::now);
                    }
                }
                Said::Overlay => self.over.asked.set(true),
                Said::Focus { on } => screen.set_focus(on),
            }
        }
        self.frontend.follow_display();
    }

    /// Starts what is around players once the window of Hub is there, before anything is played.
    pub(super) fn surround_early(&self) {
        let window = self.frontend.appearance().window();
        if !self.over.was_early.get() && window.window().is_visible() {
            self.over.was_early.set(true);
            self.surround();
        }
    }

    /// Starts what is around players, unless it is there. Ends Hub if that cannot be.
    pub(super) fn surround(&self) {
        let is_there = self.over.around.borrow().is_some();
        let Some(socket) = own_screen::socket(Layer::Around).filter(|_| !is_there) else {
            return;
        };
        let window = self.frontend.appearance().window();
        let plan = match surround::plan(&socket, window.window().size().height) {
            Ok(plan) => plan,
            Err(error) => {
                tracing::error!("nothing is around players: {error:#}");
                return self.lose_around();
            }
        };
        let (report, reports) = reporter();
        self.over.around.replace(Some(Around {
            running: self.supervisor.start(&plan, report),
            reports,
            decor: RefCell::default(),
            overlay: RefCell::default(),
            has_focus: Cell::default(),
        }));
    }

    /// What is around players, if that is there.
    pub(super) fn around(&self) -> Option<Ref<'_, Around>> {
        Ref::filter_map(self.over.around.borrow(), Option::as_ref).ok()
    }

    /// Has nothing around, as nothing is played.
    pub(super) fn clear_around(&self) {
        if let Some(around) = self.around() {
            around.decorate(decor::Shown::default());
        }
    }

    /// Ends that, with Hub.
    pub(super) fn end_around(&self) {
        self.drop_overlay();
        if let Some(around) = self.over.around.take() {
            around.running.stop();
        }
    }

    fn lose_around(&self) {
        if let Some(screen) = &self.screen {
            screen.lose("the program around players");
        }
    }

    /// Takes in what came from around the player. Returns what was chosen in the overlay. Ends Hub if
    /// the program is gone.
    pub(super) fn follow_around(&self) -> Vec<Choice> {
        let mut chosen = Vec::new();
        if let Some(around) = &*self.over.around.borrow() {
            for report in around.reports.try_iter() {
                match report {
                    Report::Running { .. } => {}
                    Report::Said(line) => match hub_pipe::read(&line) {
                        // What was chosen just before it was closed is too late.
                        Some(surround::Said::Chosen { choice }) if around.has_overlay() => {
                            chosen.push(choice);
                        }
                        Some(surround::Said::Focus { on }) => around.has_focus.set(on),
                        Some(surround::Said::Chosen { .. }) | None => {}
                    },
                    Report::Ended(_) | Report::Failed(_) => {
                        tracing::error!(?report, "nothing is around the player any more");
                        self.lose_around();
                    }
                }
            }
        }
        chosen
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn framed(plain: Option<LaunchPlan>, is_shown: bool) -> Framed {
        Framed {
            plain,
            mode: Mode::Fullscreen,
            filter: None,
            played: None,
            started: Instant::now(),
            since: is_shown.then(Instant::now),
            _awake: None,
        }
    }

    #[test]
    fn only_what_was_never_seen_is_started_again() {
        let plan = || Some(LaunchPlan::new("emulator"));
        let again = |is_shown, report| framed(plan(), is_shown).end(&report).is_some();
        assert!(again(false, Report::Ended(Ended::Exited(1))));
        assert!(again(false, Report::Ended(Ended::Crashed(11))));
        let missing = || LaunchError::NotFound("emulator".into());
        assert!(again(false, Report::Failed(missing())));
        // The user left it, or their own script refused.
        for report in [
            Report::Ended(Ended::Exited(0)),
            Report::Ended(Ended::Stopped),
            Report::Failed(LaunchError::Script),
        ] {
            assert!(!again(false, report));
        }
        assert!(!again(true, Report::Ended(Ended::Crashed(11))));
        let own = framed(None, false).end(&Report::Ended(Ended::Exited(1)));
        assert_eq!(own, None);
    }

    #[test]
    fn what_the_desktop_showed_is_not_started_again() {
        let mut framed = framed(Some(LaunchPlan::new("emulator")), false);
        framed.started = Instant::now().checked_sub(2 * FAILS_WITHIN).unwrap();
        assert_eq!(framed.end(&Report::Ended(Ended::Exited(1))), None);
    }
}
