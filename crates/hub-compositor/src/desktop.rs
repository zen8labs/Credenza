//! Which displays the desktop has, for a window that is to fill one of them.
//!
//! Asked over a connection of its own. On that of the window, the desktop would name these too when
//! that comes to another display, and winit takes whatever is named for one that it asked for itself.

use std::thread;

use anyhow::{Context, Result};
use calloop::channel::{Channel, Sender, channel};
use hub_pipe::compositor::Display;
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::wl_output::{self, WlOutput};
use wayland_client::protocol::wl_registry::{self, WlRegistry};
use wayland_client::{Connection, Dispatch, EventQueue, Proxy, QueueHandle};

use crate::displays::is_built_in;

/// Says all displays there are, now and whenever these are others.
pub fn displays() -> Result<Channel<Vec<Display>>> {
    let connection = Connection::connect_to_env().context("asking the desktop")?;
    let (globals, queue) = registry_queue_init::<Heard>(&connection)?;
    let handle = queue.handle();
    let mut heard = Heard::default();
    globals.contents().with_list(|all| {
        for global in all {
            let interface = &global.interface;
            heard.meet(
                globals.registry(),
                (global.name, interface, global.version),
                &handle,
            );
        }
    });
    let (sender, displays) = channel();
    thread::Builder::new()
        .name("displays".to_owned())
        .spawn(move || listen(queue, heard, &sender))?;
    Ok(displays)
}

/// Passes on what the desktop says, for as long as there is one.
fn listen(mut queue: EventQueue<Heard>, mut heard: Heard, sender: &Sender<Vec<Display>>) {
    loop {
        if let Err(error) = queue.blocking_dispatch(&mut heard) {
            return tracing::debug!(%error, "the desktop is not heard any more");
        }
        if std::mem::take(&mut heard.has_others) && sender.send(heard.displays()).is_err() {
            return;
        }
    }
}

#[derive(Default)]
struct Heard {
    outputs: Vec<Output>,
    /// Whether these are others now.
    has_others: bool,
}

/// A display of the desktop, and the number it is announced by.
struct Output {
    number: u32,
    output: WlOutput,
    /// Where it is connected. Older desktops do not say it, and then it cannot be told from others.
    port: Option<String>,
    name: Option<String>,
}

impl Heard {
    /// Asks a display about itself, if that is what the desktop has under this `number`.
    fn meet(
        &mut self,
        registry: &WlRegistry,
        (number, interface, version): (u32, &str, u32),
        queue: &QueueHandle<Self>,
    ) {
        if interface == WlOutput::interface().name {
            let version = version.min(wl_output::EVT_DESCRIPTION_SINCE);
            self.outputs.push(Output {
                number,
                output: registry.bind(number, version, queue, number),
                port: None,
                name: None,
            });
        }
    }

    fn displays(&self) -> Vec<Display> {
        let displays = self.outputs.iter().filter_map(|output| {
            let port = output.port.clone()?;
            Some(Display {
                id: port.clone(),
                name: output.name.clone().unwrap_or_else(|| port.clone()),
                built_in: is_built_in(&port),
                port,
                modes: Vec::new(),
                other_card: false,
                variable: false,
                hdr: false,
            })
        });
        let mut displays: Vec<_> = displays.collect();
        displays.sort_by(|one, other| one.port.cmp(&other.port));
        displays
    }
}

impl Dispatch<WlOutput, u32> for Heard {
    fn event(
        heard: &mut Self,
        _: &WlOutput,
        event: wl_output::Event,
        number: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let mut outputs = heard.outputs.iter_mut();
        let Some(output) = outputs.find(|output| output.number == *number) else {
            return;
        };
        match event {
            wl_output::Event::Name { name } => output.port = Some(name),
            wl_output::Event::Description { description } => output.name = Some(description),
            wl_output::Event::Done => heard.has_others = true,
            _ => {}
        }
    }
}

impl Dispatch<WlRegistry, GlobalListContents> for Heard {
    fn event(
        heard: &mut Self,
        registry: &WlRegistry,
        event: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        queue: &QueueHandle<Self>,
    ) {
        match event {
            wl_registry::Event::Global {
                name,
                interface,
                version,
            } => heard.meet(registry, (name, &interface, version), queue),
            wl_registry::Event::GlobalRemove { name } => {
                let gone = heard.outputs.iter().position(|it| it.number == name);
                if let Some(gone) = gone {
                    let gone = heard.outputs.remove(gone).output;
                    if gone.version() >= wl_output::REQ_RELEASE_SINCE {
                        gone.release();
                    }
                    heard.has_others = true;
                }
            }
            _ => {}
        }
    }
}
