//! The `hub-compositor`, in which Hub and all that it opens are shown (ADR-0088, ADR-0091).
//!
//! What it says is described in `crates/hub-pipe/README.md`.

use std::path::Path;

use hub_core::decor::Area;
use hub_core::{Display, DisplayChoice, DisplayMode, Filter, KeyLayout, MouseStyle, Source};
use hub_traits::LaunchPlan;

use hub_pipe::compositor::{self as pipe, Asked};
pub use hub_pipe::compositor::{Layer, Light, Said};

/// The file name of the compositor, without what the platform adds to it.
pub const PROGRAM: &str = "hub-compositor";

/// Tells the player that something of its colors is behind it, where it shows nothing itself.
const GLOW: &str = "HUB_GLOW";

/// What of the screen the player has.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Part {
    pub area: Area,
    /// How bright its colors are around it, if they are.
    pub glow: Option<Light>,
}

/// Where the compositor shows what it does.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum On {
    /// All over the screen of the desktop.
    Desktop,
    /// In a window of it.
    Window,
    /// On the console, as there is no desktop.
    Console,
}

/// How to start the `compositor`, which opens its displays in this `folder`. On the console the `display` that
/// is chosen says which graphics card does the work.
pub fn plan(compositor: &Path, folder: &Path, on: On, display: Option<&str>) -> LaunchPlan {
    let option = match on {
        On::Desktop => None,
        On::Window => Some("--windowed"),
        On::Console => Some("--direct"),
    };
    let display = display.filter(|_| on == On::Console);
    let plan = LaunchPlan::new(compositor)
        .args(option)
        .args(display.into_iter().flat_map(|id| ["--display", id]))
        .arg("--folder")
        .arg(folder);
    plan.piped(hub_pipe::quit())
}

/// Has what `plan` starts come to the display at `socket`. A program of the system may only know X11, and
/// then the desktop shows it. All others know Wayland, and are not to take anything else.
pub fn come(plan: LaunchPlan, socket: &Path) -> LaunchPlan {
    let plan = plan.env("WAYLAND_DISPLAY", socket.to_string_lossy());
    let ask = |plan: LaunchPlan, (name, value): &(&str, &str)| plan.env(*name, *value);
    let asked = match plan.is_of_system() {
        true => RATHER_WAYLAND,
        false => ONLY_WAYLAND,
    };
    asked.iter().fold(plan, ask)
}

/// What has toolkits take Wayland if they can, where some would rather have X11.
const RATHER_WAYLAND: &[(&str, &str)] = &[
    ("QT_QPA_PLATFORM", "wayland;xcb"),
    ("GDK_BACKEND", "wayland,x11"),
    // SDL 2 and SDL 3.
    ("SDL_VIDEODRIVER", "wayland,x11"),
    ("SDL_VIDEO_DRIVER", "wayland,x11"),
];

const ONLY_WAYLAND: &[(&str, &str)] = &[
    ("DISPLAY", ""),
    ("XDG_SESSION_TYPE", "wayland"),
    ("QT_QPA_PLATFORM", "wayland"),
    ("GDK_BACKEND", "wayland"),
    ("SDL_VIDEODRIVER", "wayland"),
    ("SDL_VIDEO_DRIVER", "wayland"),
];

/// Has a player know that something of its colors may be behind it.
pub fn may_glow(plan: LaunchPlan) -> LaunchPlan {
    plan.env(GLOW, "1")
}

/// The line that says that a player comes. If `overlay_key`, Shift+Tab is heard by the compositor and not by
/// the player, and a display may wait for its frames if it has an `own_pace`.
pub fn plays(overlay_key: bool, own_pace: bool) -> Option<String> {
    hub_pipe::line(&Asked::Plays {
        on: true,
        overlay_key,
        own_pace,
    })
}

/// The line that says that the player is over.
pub fn is_over() -> Option<String> {
    hub_pipe::line(&Asked::Plays {
        on: false,
        overlay_key: false,
        own_pace: false,
    })
}

/// The line that says that the player was asked to end.
pub fn ends() -> Option<String> {
    hub_pipe::line(&Asked::Ends)
}

/// The line that has it fill the screen of the desktop, or not.
pub fn fullscreen(on: bool) -> Option<String> {
    hub_pipe::line(&Asked::Fullscreen { on })
}

/// The line that gives the player this `part`, or all of the screen.
pub fn region(part: Option<Part>) -> Option<String> {
    hub_pipe::line(&Asked::Region {
        part: part.map(|part| part.area.fractions()),
        glow: part.and_then(|part| part.glow),
    })
}

/// The line that has the player look as this `filter` says, which shows something from this `source`.
pub fn filter(filter: Filter, source: Source) -> Option<String> {
    let filter = match filter {
        Filter::Off => None,
        Filter::Crt => Some(pipe::Filter::Crt),
        Filter::CurvedCrt => Some(pipe::Filter::CurvedCrt),
        Filter::Lcd => Some(pipe::Filter::Lcd),
        Filter::Sharp => Some(pipe::Filter::Sharp),
    };
    let Source {
        shape,
        columns,
        lines,
    } = source;
    hub_pipe::line(&Asked::Filter {
        filter,
        shape,
        columns,
        lines,
    })
}

/// The line that has keys read by this `layout`, and repeat after `delay` milliseconds, `rate` times a
/// second.
pub fn keyboard(layout: &KeyLayout, delay: u32, rate: u32) -> Option<String> {
    let KeyLayout { layout, variant } = layout.clone();
    hub_pipe::line(&Asked::Keyboard {
        layout,
        variant,
        delay,
        rate,
    })
}

/// The line that says how the mouse is set up.
pub fn mouse(style: &MouseStyle) -> Option<String> {
    let MouseStyle {
        speed,
        accelerates,
        scroll,
        natural,
        left_handed,
    } = *style;
    hub_pipe::line(&Asked::Mouse {
        speed,
        accelerates,
        scroll,
        natural,
        left_handed,
    })
}

/// The line that says what to show on, or to try that out until it is said without a `trial`.
pub fn displays(choice: &DisplayChoice, trial: bool) -> Option<String> {
    let modes = choice.modes.iter().map(|(id, mode)| {
        let DisplayMode {
            width,
            height,
            refresh,
        } = *mode;
        let mode = pipe::DisplayMode {
            width,
            height,
            refresh,
        };
        (id.clone(), mode)
    });
    hub_pipe::line(&Asked::Display {
        display: choice.display.clone(),
        modes: modes.collect(),
        variable: choice.variable.clone(),
        hdr: choice.hdr.clone(),
        trial,
    })
}

/// A display as it said it.
pub fn display(said: pipe::Display) -> Display {
    Display {
        id: said.id,
        name: said.name,
        port: said.port,
        is_built_in: said.built_in,
        is_at_other_card: said.other_card,
        is_variable: said.variable,
        has_hdr: said.hdr,
        modes: said.modes.into_iter().map(mode).collect(),
    }
}

/// How one shows something.
pub fn mode(said: pipe::DisplayMode) -> DisplayMode {
    DisplayMode {
        width: said.width,
        height: said.height,
        refresh: said.refresh,
    }
}

/// What it said with this `line`.
pub fn read(line: &str) -> Option<Said> {
    hub_pipe::read(line)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_told_where_programs_look_for_it() {
        let on = |on| plan("hub-compositor".as_ref(), "/run/a".as_ref(), on, Some("TV"));
        let window = on(On::Window);
        assert_eq!(window.args_slice(), ["--windowed", "--folder", "/run/a"]);
        assert!(window.pipe().is_some());
        let console = on(On::Console);
        assert_eq!(
            console.args_slice(),
            ["--direct", "--display", "TV", "--folder", "/run/a"]
        );
    }

    #[test]
    fn only_programs_of_the_system_may_take_x11() {
        let has = |plan: &LaunchPlan, name: &str, value: &str| {
            plan.env_slice().contains(&(name.into(), value.into()))
        };
        let socket = Path::new("/run/a/player");
        let game = LaunchPlan::new("/g/ninja").arg("-x");
        let own = come(game.clone(), socket);
        assert_eq!(own.args_slice(), game.args_slice());
        assert!(has(&own, "WAYLAND_DISPLAY", "/run/a/player"));
        assert!(has(&own, "DISPLAY", "") && has(&own, "SDL_VIDEODRIVER", "wayland"));
        let system = come(game.of_system(), socket);
        assert!(system.is_of_system() && has(&system, "WAYLAND_DISPLAY", "/run/a/player"));
        assert!(!has(&system, "DISPLAY", "") && has(&system, "GDK_BACKEND", "wayland,x11"));
    }
}
