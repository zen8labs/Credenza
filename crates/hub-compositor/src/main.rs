//! `hub-compositor` — the screen of Hub: all that shows is a window in here (ADR-0091).
//!
//! It is a Wayland compositor, itself in a window of the desktop, that is there for as long as Hub is.
//! Programs hand it their finished frames in the memory of the graphics card, as they would to the
//! desktop, so nothing is put into them. [`screen`] is what they speak to, [`draw`] puts their windows
//! where [`region`] says, [`glow`] makes light of them, [`filter`] shows them as on another screen, [`input`] passes on the keyboard and the mouse,
//! whose pointer a game can [`lock`], [`color`] and [`hdr`] are about films with a high dynamic range, [`displays`] is about where all this shows, and [`capture`] gives
//! Hub what is on the screen, to be recorded.
//! It starts nothing, and gamepads are read by the programs from the system and never come by here.

#![deny(unsafe_code)]

mod arrow;
mod backend;
mod capture;
#[cfg(feature = "direct")]
mod cards;
mod color;
mod desktop;
#[cfg(feature = "direct")]
mod direct;
#[cfg(not(feature = "direct"))]
#[path = "no_direct.rs"]
mod direct;
mod displays;
mod draw;
#[cfg(feature = "direct")]
mod edid;
mod filter;
mod glow;
mod hdr;
mod input;
mod lock;
mod mouse;
mod options;
mod pace;
mod region;
mod screen;

use std::process::ExitCode;

use anyhow::{Context, Result, anyhow};
use calloop::EventLoop;
use calloop::channel::{Event, channel};
use calloop::signals::{Signal, Signals};
use smithay::backend::winit::{self, WinitEvent};
use smithay::reexports::wayland_server::Display;
use smithay::reexports::winit::dpi::PhysicalSize;
use smithay::reexports::winit::platform::wayland::WindowAttributesExtWayland;
use smithay::reexports::winit::window::{Fullscreen, Window};
use tracing_subscriber::EnvFilter;

use backend::{Backend, InWindow};
use direct::Direct;
use hub_pipe::compositor::{Layer, Said};
use hub_pipe::{Heard, Pipe};
use mouse::Mouse;
use options::{Options, USAGE};
use screen::Screen;

/// What the desktop knows Hub by; see `packaging/flatpak`.
const APP_ID: &str = "io.github.magiskboy.Credenza";

fn main() -> ExitCode {
    // Mesa and smithay tell much about themselves.
    let usual = || EnvFilter::new("warn,hub_compositor=info");
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| usual());
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .init();
    let arguments: Vec<_> = std::env::args_os().skip(1).collect();
    if arguments.first().is_some_and(|first| first == "--help") {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    match Options::parse(arguments).and_then(|options| run(&options)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!("{error:#}");
            ExitCode::FAILURE
        }
    }
}

/// Shows what comes until Hub ends it, or is gone itself.
fn run(options: &Options) -> Result<()> {
    // Before there is another thread, which would hear them in the usual way.
    let signals = Signals::new(&[Signal::SIGTERM, Signal::SIGINT])?;
    let mut events: EventLoop<'static, Screen> = EventLoop::try_new()?;
    let handle = events.handle();

    let screen = match options.direct {
        true => on_console(&events, options.display.as_deref()),
        false => in_window(&events, options.windowed),
    };
    let mut screen = match screen {
        Ok(screen) => screen,
        Err(error) => {
            if let Ok(pipe) = Pipe::open() {
                let why = format!("{error:#}");
                pipe.say(&Said::Fails { why });
            }
            return Err(error);
        }
    };
    let insert = |error: String| anyhow!("cannot follow what happens: {error}");
    handle
        .insert_source(signals, |_, _, screen| screen.stop())
        .map_err(|error| insert(error.to_string()))?;

    std::fs::create_dir_all(&options.folder)
        .with_context(|| format!("cannot create {}", options.folder.display()))?;
    for layer in Layer::ALL {
        screen::listen(&handle, layer, &options.folder.join(layer.socket()))?;
    }
    let mut pipe = Pipe::open().context("cannot speak with Hub")?;
    let (sender, heard) = channel();
    pipe.listen(move |heard| drop(sender.send(heard)))?;
    handle
        .insert_source(heard, |event, (), screen| match event {
            Event::Msg(Heard::Asked(asked)) => screen.follow(asked),
            Event::Msg(Heard::Quit) => screen.stop(),
            Event::Closed => {}
        })
        .map_err(|error| insert(error.to_string()))?;
    let by_processor = screen.backend.draws_by_processor();
    pipe.say(&Said::Listens { by_processor });
    screen.pipe = Some(pipe);
    screen.look_soon();
    let ended = events
        .run(None, &mut screen, Screen::go_on)
        .context("the loop of events broke");
    // The sockets are gone with it.
    drop((screen, events, handle));
    for layer in Layer::ALL {
        let lock = format!("{}.lock", layer.socket());
        let _ = std::fs::remove_file(options.folder.join(lock));
    }
    // Which does nothing if there is something else in it.
    if let Err(error) = std::fs::remove_dir(&options.folder) {
        tracing::debug!(%error, "the folder stays");
    }
    ended
}

/// Has the console, without a desktop, to show on the display that is `chosen` if it can.
fn on_console(events: &EventLoop<'static, Screen>, chosen: Option<&str>) -> Result<Screen> {
    let direct = Direct::open(&events.handle(), chosen)?;
    let mut screen = Screen::new(Display::new()?, events, Backend::Direct(Box::new(direct)))?;
    // Nothing else could have the keyboard.
    screen.focus(true);
    Ok(screen)
}

/// Opens a window of the desktop.
fn in_window(events: &EventLoop<'static, Screen>, windowed: bool) -> Result<Screen> {
    let attributes = Window::default_attributes()
        .with_title("Credenza")
        .with_name(APP_ID, "")
        .with_inner_size(PhysicalSize::new(1280, 720))
        .with_fullscreen((!windowed).then_some(Fullscreen::Borderless(None)));
    // It shows once something is drawn, so not before Hub does.
    let (backend, window) = winit::init_from_attributes(attributes)
        .map_err(|error| anyhow!("there can be no window: {error}"))?;
    let mouse = Mouse::of(backend.window());
    let backend = Backend::Window(Box::new(InWindow::new(backend, !windowed)));
    let screen = Screen::new(Display::new()?, events, backend)?;
    let handle = events.handle();
    let insert = |error: String| anyhow!("cannot follow what happens: {error}");
    handle
        .insert_source(window, |event, (), screen| match event {
            WinitEvent::Resized { .. } => screen.resize(),
            WinitEvent::Focus(on) => screen.focus(on),
            WinitEvent::Input(event) => screen.input(event),
            WinitEvent::CloseRequested => screen.close(),
            WinitEvent::Redraw => screen.wanted(),
        })
        .map_err(|error| insert(error.to_string()))?;
    match mouse {
        // After the window, which reads what comes for both.
        Ok(mouse) => {
            handle
                .insert_source(mouse, |moved, (), screen| screen.moved(moved))
                .map_err(|error| insert(error.to_string()))?;
        }
        Err(error) => tracing::warn!("how the mouse moves is not known: {error:#}"),
    }
    match desktop::displays() {
        Ok(displays) => {
            handle
                .insert_source(displays, |displays, (), screen| {
                    let Event::Msg(displays) = displays else {
                        // winit does not say it, and what is played would go on unseen.
                        tracing::info!("the desktop is gone");
                        return screen.stop();
                    };
                    if let Backend::Window(window) = &mut screen.backend {
                        window.set_displays(displays);
                        screen.look_again();
                    }
                })
                .map_err(|error| insert(error.to_string()))?;
        }
        Err(error) => tracing::warn!("which displays there are is not known: {error:#}"),
    }
    Ok(screen)
}
