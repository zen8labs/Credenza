//! `hub-desktop` — the desktop adapter and composition root (ADR-0013).
//!
//! This binary is the only place that knows every crate. It implements each
//! `hub-traits` port with a concrete desktop backend and wires them into
//! `hub-core`, which then runs as a Slint app:
//!
//! - [`clock::DesktopClock`] — [`Clock`](hub_traits::Clock) over `std::time`.
//! - [`fs::DesktopFs`] — [`FileSystem`](hub_traits::FileSystem) over `std::fs`.
//! - [`http::DesktopHttp`] — [`HttpClient`](hub_traits::HttpClient) and
//!   [`Downloads`](hub_traits::Downloads) over `ureq`.
//! - [`PlayerSupervisor`](hub_supervisor::PlayerSupervisor) —
//!   [`Supervisor`](hub_traits::Supervisor), from `hub-supervisor`.
//! - [`input::SharedInput`] — [`InputSource`](hub_traits::InputSource) over
//!   `hub-input`, which reads the gamepads and is given what the window reports.
//! - [`SlintRenderer`](hub_display::window::render::SlintRenderer) — [`Renderer`](hub_traits::Renderer) onto the
//!   runtime-loaded `.slint` window, from `hub-display`.
//!
//! [`App`] opens the parts and connects them. While Hub gets ready, a boot screen is up ([`Boot`], ADR-0023).
//!
//! The data flow is: the window reports a key → the composition root maps it to
//! a [`NavInput`] and ticks the [`Session`](session::Session) → the hub applies it and presents
//! the new view through the renderer. The library is scanned from disk by
//! `hub-library` on a thread of its own and handed to the hub when done. If the
//! user enabled it, `hub-metadata` then looks up what is missing online.
//! What is activated is handed to its player by [`handoff`]. Music goes on while Hub is used,
//! which that follows, too.

mod app;
mod appearance;
mod awake;
mod candidates;
mod captures;
mod cli;
mod clock;
mod commands;
mod config;
mod connections;
#[cfg(target_os = "linux")]
mod console;
mod covers;
mod dates;
mod dirs;
mod displays;
mod drivers;
mod enrichment;
mod first_installs;
mod folders;
mod frontend;
mod fs;
mod gallery;
mod graphics;
mod handoff;
mod hardware;
mod http;
mod input;
mod key_and_mouse;
mod key_layouts;
mod lookups;
mod overlay_key;
mod own_screen;
mod players;
mod power;
mod programs;
mod recovery;
mod remote;
mod restart;
mod scans;
mod sdk;
mod session;
mod setup;
mod sounds;
mod storage;
mod surround;
mod system_sound;
mod system_update;
mod thumbnails;
mod trial;
mod when;

use std::cell::RefCell;
use std::io::IsTerminal;
use std::path::PathBuf;
use std::process::ExitCode;
use std::rc::Rc;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};
use hub_audio::Audio;
use hub_display::theme::look;
use hub_display::window::boot::Boot;
use hub_store::OpenError;
use hub_supervisor::{Backend, PlayerSupervisor};
use hub_traits::NavInput;
use slint_interpreter::{ComponentHandle, ComponentInstance};
use tracing_subscriber::fmt::writer::BoxMakeWriter;

use app::{App, Booting};
use cli::{Action, Command, Start};
use commands::Commands;
use dirs::Dirs;
use input::SharedInput;
use own_screen::{OnOwnScreen, OwnScreen};
use remote::Asked;
use session::Scan;
use setup::Setup;
use storage::Storage;

/// How often to look what gamepads do.
const POLL_EVERY: Duration = Duration::from_millis(16);
/// How often to look for what a scan, lookups or a program in the background have found.
const LOOK_EVERY: Duration = Duration::from_millis(50);
/// How often to show what is found: often enough to feel live, while a burst of results
/// redraws only once.
const SHOW_FOUND_EVERY: Duration = Duration::from_millis(500);
/// How long the boot screen gets to be drawn before the event loop is kept busy.
const DRAW_BOOT_FOR: Duration = Duration::from_millis(60);

fn main() -> ExitCode {
    match act() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Error: {error:#}");
            ExitCode::FAILURE
        }
    }
}

/// Does what the command line says.
fn act() -> Result<()> {
    let started = Instant::now();
    let arguments = std::env::args_os().skip(1).map(|text| text.into_string());
    let arguments = arguments.collect::<Result<Vec<_>, _>>();
    let arguments = arguments.map_err(|text| anyhow!("{text:?} is not valid text"))?;
    let (data, action) = cli::parse(&arguments, activation_token())?;
    // A command prints its result; the log is only for what goes wrong with it, and goes elsewhere.
    let (level, log) = match action {
        Action::Start(_) => ("info", BoxMakeWriter::new(std::io::stdout)),
        _ => ("warn", BoxMakeWriter::new(std::io::stderr)),
    };
    // The journal would keep the colors as they are written.
    let is_colored = match action {
        Action::Start(_) => own_screen::has_desktop() && std::io::stdout().is_terminal(),
        _ => std::io::stderr().is_terminal(),
    };
    tracing_subscriber::fmt()
        .with_writer(log)
        .with_ansi(is_colored)
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new(level))
                // Its debug output includes URLs, and with them API keys.
                .add_directive("ureq=warn".parse()?)
                .add_directive("ureq_proto=warn".parse()?)
                // It warns each time that a connection is closed.
                .add_directive("zbus=error".parse()?),
        )
        .init();
    match action {
        Action::Say(text) => cli::say(&text),
        Action::Theme(rest) => sdk::run(&rest, data),
        Action::Surround => {
            name_windows();
            surround::run()
        }
        Action::Start(start) => {
            own_screen::prepare()?;
            #[cfg(target_os = "linux")]
            let quiet = own_screen::is_all_there_is().then(|| {
                let quiet = console::Quiet::begin();
                quiet.unwrap_or_else(|error| {
                    tracing::warn!(%error, "the log is on the console");
                    None
                })
            });
            // Found out now, as another build may take its place meanwhile.
            let anew = restart::command(data.as_deref(), start.fullscreen);
            let after = run(started, start, data);
            // Whatever comes now is for whoever is at the console.
            #[cfg(target_os = "linux")]
            drop(quiet);
            match after? {
                After::End => Ok(()),
                After::Restart => restart::run(anew?),
            }
        }
        action => cli::run(action, &Dirs::resolve(data)?),
    }
}

/// What the system gave whoever starts this for having the focus, on Wayland or X11.
fn activation_token() -> Option<String> {
    let mut names = restart::TOKENS.into_iter();
    names.find_map(|name| std::env::var(name).ok().filter(|token| !token.is_empty()))
}

/// What Hub is called among the applications of a system; see `packaging/flatpak`.
const APP_ID: &str = "io.github.magiskboy.Credenza";

/// What comes once Hub has ended.
enum After {
    End,
    Restart,
}

/// Gives windows the name of the desktop entry, by which the system knows whose they are. There
/// has to be something to give windows a name by then.
fn name_windows() {
    let named = slint::BackendSelector::new().select();
    if let Err(error) = named.and_then(|()| slint::set_xdg_app_id(APP_ID)) {
        tracing::warn!(%error, "the window has no name for the system");
    }
}

/// Runs Hub itself, with its data in the folder `data` if that is named, unless it runs already.
fn run(started: Instant, start: Start, data: Option<PathBuf>) -> Result<After> {
    let windowed = start.fullscreen == Some(false);
    let open_screen = |display: Option<&str>| OwnScreen::open(&supervisor().0, windowed, display);
    let dirs = match Dirs::resolve(data) {
        Ok(dirs) => dirs,
        Err(error) => {
            let screen = open_screen(None)?;
            name_windows();
            let error = recovery::say(error, windowed);
            screen.iter().for_each(|screen| screen.close());
            return Err(error);
        }
    };
    let show = Command::Show {
        token: activation_token(),
    };
    let wanted = start.first.as_ref().unwrap_or(&show);
    if let Asked::Answer(answer) = remote::ask(&dirs.bus_name, wanted)? {
        return cli::say(&answer?).map(|()| After::End);
    }
    // Which display is chosen is in there, and the user is asked about it on the screen if there is a need.
    let opened = recovery::open(&dirs.database, &dirs.own_images);
    let displays = opened
        .as_ref()
        .ok()
        .map(|it| it.settings.borrow().displays());
    let display = displays.and_then(|displays| displays.display);
    // Every window of Hub is on it.
    let screen = open_screen(display.as_deref()).context("the screen cannot be had")?;
    tracing::debug!(elapsed = ?started.elapsed(), "own screen open");
    if own_screen::is_all_there_is() {
        system_update::say_what_draws(own_screen::is_by_processor());
    }
    let after = run_on(screen.clone(), (started, start), dirs, opened);
    screen.iter().for_each(|screen| screen.close());
    after
}

/// Runs Hub on this `screen`, or on that of the desktop.
fn run_on(
    screen: Option<Rc<OwnScreen>>,
    (started, start): (Instant, Start),
    dirs: Dirs,
    opened: Result<Storage, OpenError>,
) -> Result<After> {
    let windowed = start.fullscreen == Some(false);
    name_windows();
    let storage = recovery::see_to(opened, (&dirs.database, &dirs.own_images), windowed)?;
    let mut setup = Setup::new(&storage.settings.borrow(), &dirs.default_roots);
    if let Some(fullscreen) = start.fullscreen {
        setup.display.fullscreen = fullscreen;
    }
    if let Some(screen) = &screen {
        // Before the first picture, so that it does not go from one display to another.
        screen.say(hub_players::compositor::displays(&setup.displays, false));
        // Its window opens with the first frame of Hub.
        screen.fill(setup.display.fullscreen);
    }
    // Only now that nothing can keep it from starting.
    let remote = remote::hear(&dirs.bus_name);
    tracing::info!(roots = ?setup.roots, "content directories");
    // While the themes are compiled, which takes this thread.
    let scan = Scan::start(&dirs, setup.roots.clone(), storage.store.clone())?;

    let input = SharedInput::new();
    // Without a boot screen Hub still works; it just appears later.
    let keys = |window: &ComponentInstance, press: Box<dyn Fn(NavInput)>| {
        let pressed = input.clone();
        let then = move || pressed.take().into_iter().for_each(&press);
        input.take_keys(window, then)
    };
    let boot = Boot::open(&programs::ui_folder(), setup.language, setup.display, keys)
        .inspect_err(|error| tracing::error!("no boot screen: {error:#}"))
        .ok();
    tracing::debug!(elapsed = ?started.elapsed(), "boot screen open");
    let is_booting = boot.is_some();
    let booting: Booting = Rc::new(RefCell::new(boot));

    let app = Rc::new(RefCell::new(None));
    let commands = Rc::new(RefCell::new(None));
    let start = {
        let (app, commands, screen) = (app.clone(), commands.clone(), screen.clone());
        let mut asked = Some((remote, start.first));
        move || {
            let forced = std::env::var(look::THEME_VARIABLE).unwrap_or_default();
            input.connect(storage.gamepads.clone());
            tracing::debug!(elapsed = ?started.elapsed(), "input open");
            let opened = (storage, setup, scan);
            let result = App::start(
                dirs,
                opened,
                (input, screen),
                audio,
                booting.clone(),
                started,
                &forced,
            );
            match &result {
                Ok(app) => {
                    let parts = (app.session.clone(), app.frontend.clone());
                    let (remote, first) = asked.take().unwrap_or_default();
                    commands.replace(Some(Commands::new(parts, remote, first, booting)));
                }
                Err(_) => {
                    let _ = slint::quit_event_loop();
                }
            }
            app.replace(Some(result));
        }
    };
    if is_booting {
        slint::Timer::single_shot(DRAW_BOOT_FOR, start);
    } else {
        start();
        // A loop that is not running yet cannot be told to quit.
        let failed = app.borrow_mut().take_if(|app| app.is_err());
        if let Some(Err(error)) = failed {
            return Err(error);
        }
    }
    // It also breaks if the screen is gone, and then there is still something to be ended.
    let ran = slint::run_event_loop().context("running the Slint event loop");
    let lost = screen.and_then(|it| it.lost().or(ran.is_err().then_some(own_screen::COMPOSITOR)));
    let failure = commands
        .take()
        .and_then(|commands: Rc<Commands>| commands.close());
    // The boot screen may have been closed before there was more.
    let Some(app) = app.take() else {
        return ran.map(|()| After::End);
    };
    let app = app?;
    let window = app.frontend.appearance().window();
    if let Err(error) = window.hide() {
        tracing::warn!(%error, "the window cannot be closed");
    }
    app.handoff.iter().for_each(|handoff| handoff.close());
    app.frontend.captures().close();
    app.frontend.close_installs();
    app.storage.store.close();
    if let Some(part) = lost {
        bail!("{part} has ended, and Credenza with it");
    }
    ran?;
    match failure {
        Some(failure) => bail!(failure),
        None if app.frontend.restarts() => Ok(After::Restart),
        None => Ok(After::End),
    }
}

/// What Hub is heard through, or nothing if `HUB_DESKTOP_MUTE` is set.
fn audio() -> Audio {
    match std::env::var_os("HUB_DESKTOP_MUTE") {
        Some(_) => Audio::silent(),
        None => Audio::open(),
    }
}

/// What starts players, on the screen of Hub if there is one: through the backend that `HUB_DESKTOP_SUPERVISOR` names, `best` or
/// `processes`.
fn supervisor() -> OnOwnScreen {
    let named = std::env::var("HUB_DESKTOP_SUPERVISOR").ok();
    let backend = named.as_deref().and_then(Backend::named);
    if let (Some(name), None) = (&named, backend) {
        tracing::warn!(name, "HUB_DESKTOP_SUPERVISOR is neither best nor processes");
    }
    OnOwnScreen(PlayerSupervisor::new(backend.unwrap_or_default()))
}
