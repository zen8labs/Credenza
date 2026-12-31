//! The screen of Hub: the `hub-compositor`, in which its own window and all that it opens are
//! (ADR-0091). It is there for as long as Hub is, and so Hub can record all of it by itself.

use std::cell::Cell;
use std::path::PathBuf;
use std::process::Command;
use std::rc::Rc;
use std::sync::OnceLock;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, anyhow, bail};
use hub_players::compositor::{self, Layer, On, Said};
use hub_supervisor::{PlayerSupervisor, is_in_flatpak};
use hub_traits::{LaunchPlan, Report, Reporter, Running, Supervisor};

use crate::programs::own_program;

/// Leaves it out if it is `off`: the desktop shows every window by itself then.
const VARIABLE: &str = "CREDENZA_COMPOSITOR";
/// Where programs look for a display.
const DISPLAY: &str = "WAYLAND_DISPLAY";
/// How long it has to open. At the start of a machine it may wait for the driver of the graphics card.
const OPENS_WITHIN: Duration = Duration::from_secs(30);

/// Where its displays are, if there is one. Set once, before anything else is opened.
static PLACE: OnceLock<Place> = OnceLock::new();

struct Place {
    folder: PathBuf,
    /// The display of the desktop.
    outside: String,
    /// Whether there is a desktop at all.
    has_desktop: bool,
    /// Whether no graphics card draws, once that is known.
    by_processor: OnceLock<bool>,
    /// The unit of systemd that everything ends with, if there is one (ADR-0104).
    unit: OnceLock<String>,
}

/// Whether this was started on a desktop. Only true to that before [`prepare`].
pub fn has_desktop() -> bool {
    let is_set = |name| std::env::var_os(name).is_some_and(|value| !value.is_empty());
    is_set(DISPLAY) || is_set("DISPLAY")
}

/// Whether there is one, which there can be on Linux only.
pub fn is_on() -> bool {
    PLACE.get().is_some()
}

/// Whether there is no desktop, so that nothing can be seen but on it (ADR-0092).
pub fn is_all_there_is() -> bool {
    PLACE.get().is_some_and(|place| !place.has_desktop)
}

/// Whether it is known that no graphics card draws here, so that the processor has to.
pub fn is_by_processor() -> bool {
    let place = PLACE.get();
    place.is_some_and(|place| place.by_processor.get() == Some(&true))
}

/// Where windows for this `layer` go, if there is one.
pub fn socket(layer: Layer) -> Option<PathBuf> {
    PLACE.get().map(|place| place.folder.join(layer.socket()))
}

/// Has Hub, and what it starts, look for displays in a folder that is still to be filled by
/// [`open`](OwnScreen::open), unless there is to be no such screen. To be called before there is another
/// thread. Fails if nothing could be seen then.
pub fn prepare() -> Result<()> {
    let is_off = std::env::var_os(VARIABLE).is_some_and(|value| value == "off");
    // Empty on a desktop that only has X11.
    let outside = std::env::var(DISPLAY).unwrap_or_default();
    let has_desktop = has_desktop();
    if is_off || !cfg!(target_os = "linux") {
        return Ok(());
    }
    let Some(folder) = new_folder() else {
        if has_desktop {
            return Ok(());
        }
        bail!(
            "this login is no session of systemd (XDG_RUNTIME_DIR is not set), so it has no screen"
        );
    };
    let hub = folder.join(Layer::Hub.socket());
    if PLACE
        .set(Place {
            folder,
            outside,
            has_desktop,
            by_processor: OnceLock::new(),
            unit: OnceLock::new(),
        })
        .is_ok()
    {
        // SAFETY: there is no other thread yet that could read the environment.
        #[allow(
            unsafe_code,
            reason = "windows are opened where this says, and nothing else"
        )]
        unsafe {
            std::env::set_var(DISPLAY, hub);
        }
    }
    Ok(())
}

/// Has the Hub that `command` starts in place of this one find the desktop again.
pub fn leave(command: &mut Command) {
    if let Some(place) = PLACE.get() {
        command.env(DISPLAY, &place.outside);
    }
}

/// A folder that is not there yet, where programs of the system find it from outside of the sandbox of
/// a Flatpak too.
fn new_folder() -> Option<PathBuf> {
    let folder = PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR")?);
    let folder = match std::env::var_os("FLATPAK_ID") {
        // The one that is the same on both sides.
        Some(id) if is_in_flatpak() => folder.join("app").join(id),
        _ => folder,
    };
    let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?;
    Some(folder.join(format!("credenza-{}", now.as_millis())))
}

/// What the compositor is called where it is said that it is gone.
pub const COMPOSITOR: &str = "the hub-compositor";

/// The compositor, for as long as Hub runs.
pub struct OwnScreen {
    running: Box<dyn Running>,
    reports: Receiver<Report>,
    /// Whether it fills the screen of the desktop.
    fills: Cell<bool>,
    has_focus: Cell<bool>,
    /// What ended before Hub, which nobody had asked for.
    lost: Cell<Option<&'static str>>,
}

impl OwnScreen {
    /// Opens it, if it was [prepared](prepare), for the display with this id if one is chosen.
    pub fn open(
        supervisor: &PlayerSupervisor,
        windowed: bool,
        display: Option<&str>,
    ) -> Result<Option<Rc<Self>>> {
        let Some(place) = PLACE.get() else {
            return Ok(None);
        };
        let program = own_program(compositor::PROGRAM);
        let on = match place.has_desktop {
            false => On::Console,
            true if windowed => On::Window,
            true => On::Desktop,
        };
        let plan = compositor::plan(&program, &place.folder, on, display);
        let plan = plan.env(DISPLAY, &place.outside);
        let (sender, reports) = channel();
        // Nobody is left to tell once Hub has ended.
        let report = move |report| drop(sender.send(report));
        let screen = Self {
            running: supervisor.start(&plan, Box::new(report)),
            reports,
            fills: Cell::new(!windowed),
            has_focus: Cell::new(true),
            lost: Cell::default(),
        };
        let until = Instant::now() + OPENS_WITHIN;
        loop {
            let left = until.saturating_duration_since(Instant::now());
            let report = screen.reports.recv_timeout(left);
            match report.context("it does not say that it is ready")? {
                Report::Said(line) => match compositor::read(&line) {
                    Some(Said::Listens { by_processor }) => {
                        let _ = place.by_processor.set(by_processor);
                        return Ok(Some(Rc::new(screen)));
                    }
                    Some(Said::Fails { why }) => bail!(why),
                    _ => {}
                },
                Report::Running { unit } => {
                    if let Some(unit) = unit.or_else(own_scope) {
                        let _ = place.unit.set(unit);
                    }
                }
                Report::Ended(ended) => bail!("it ended: {ended:?}"),
                Report::Failed(error) => return Err(anyhow!("{error}")),
            }
        }
    }

    /// What it said since the last time. Ends Hub if it is gone.
    pub fn take(&self) -> Vec<Said> {
        let mut said = Vec::new();
        for report in self.reports.try_iter() {
            match report {
                Report::Said(line) => said.extend(compositor::read(&line)),
                Report::Running { .. } => {}
                Report::Ended(_) | Report::Failed(_) => {
                    tracing::error!(?report, "the screen of Credenza is gone");
                    self.lose(COMPOSITOR);
                }
            }
        }
        said
    }

    /// Ends Hub, as `part` of it is gone: they all end together (ADR-0104).
    pub fn lose(&self, part: &'static str) {
        self.lost.set(Some(part));
        let _ = slint::quit_event_loop();
    }

    /// The part that is gone, if one is.
    pub fn lost(&self) -> Option<&'static str> {
        self.lost.get()
    }

    /// Says a `line` to it.
    pub fn say(&self, line: Option<String>) {
        if let Some(line) = line {
            self.running.say(line);
        }
    }

    /// Has it fill the screen of the desktop, or not.
    pub fn fill(&self, on: bool) {
        self.fills.set(on);
        self.say(compositor::fullscreen(on));
    }

    /// Whether the user is in its window. Without a desktop there is nothing else to be in.
    pub fn has_focus(&self) -> bool {
        self.has_focus.get()
    }

    /// Takes in what it says about that.
    pub fn set_focus(&self, on: bool) {
        self.has_focus.set(on);
    }

    pub fn fills(&self) -> bool {
        self.fills.get()
    }

    /// Ends it.
    pub fn close(&self) {
        self.running.stop();
        let until = Instant::now() + Duration::from_secs(1);
        // What comes in its place is not to find it.
        while let Ok(report) = self
            .reports
            .recv_timeout(until.saturating_duration_since(Instant::now()))
        {
            if matches!(report, Report::Ended(_) | Report::Failed(_)) {
                return;
            }
        }
    }
}

/// The scope that a Flatpak runs in, which is over with the last of its processes. What runs outside
/// of the sandbox can end with that.
fn own_scope() -> Option<String> {
    let place = std::fs::read_to_string("/proc/self/cgroup").ok()?;
    let unit = place.trim().rsplit('/').next()?;
    (is_in_flatpak() && unit.ends_with(".scope")).then(|| unit.into())
}

/// Starts programs so that they are shown there, unless their plan says something else, and end with
/// it.
pub struct OnOwnScreen(pub PlayerSupervisor);

impl Supervisor for OnOwnScreen {
    fn start(&self, plan: &LaunchPlan, report: Reporter) -> Box<dyn Running> {
        let unit = PLACE.get().and_then(|place| place.unit.get());
        let plan = &match unit {
            Some(unit) => plan.clone().ends_with(unit),
            None => plan.clone(),
        };
        let has_display = plan.env_slice().iter().any(|(name, _)| name == DISPLAY);
        match socket(Layer::Player).filter(|_| !has_display) {
            Some(socket) => self
                .0
                .start(&compositor::come(plan.clone(), &socket), report),
            None => self.0.start(plan, report),
        }
    }
}

/// Has what `plan` starts shown by the desktop.
pub fn on_desktop(plan: LaunchPlan) -> LaunchPlan {
    match PLACE.get() {
        Some(place) => plan.env(DISPLAY, &place.outside),
        None => plan,
    }
}

/// Has what `plan` starts shown in this `layer`, if there is one.
pub fn in_layer(plan: LaunchPlan, layer: Layer) -> LaunchPlan {
    match socket(layer) {
        Some(socket) => compositor::come(plan, &socket),
        None => plan,
    }
}
