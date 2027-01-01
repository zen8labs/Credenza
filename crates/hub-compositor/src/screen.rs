//! What programs speak to: the protocols of Wayland that they need, and the windows they open.

use std::os::unix::io::OwnedFd;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow};
use calloop::generic::Generic;
use calloop::timer::{TimeoutAction, Timer};
use calloop::{
    EventLoop, Interest, LoopHandle, LoopSignal, Mode as Trigger, PostAction, RegistrationToken,
};
use hub_pipe::Pipe;
use hub_pipe::compositor::{Asked, Layer, Light, Said};
use smithay::backend::allocator::dmabuf::Dmabuf;
use smithay::backend::drm::DrmNode;
use smithay::backend::egl::{EGLDevice, EGLDisplay};
use smithay::backend::renderer::damage::OutputDamageTracker;
use smithay::backend::renderer::element::RenderElementStates;
use smithay::backend::renderer::utils::{on_commit_buffer_handler, with_renderer_surface_state};
use smithay::backend::renderer::{ImportDma, ImportMemWl};
use smithay::desktop::{
    PopupKind, PopupManager, find_popup_root_surface, get_popup_toplevel_coords,
};
use smithay::input::keyboard::Keycode;
use smithay::input::pointer::CursorImageStatus;
use smithay::input::{Seat, SeatHandler, SeatState};
use smithay::output::{Mode, Output, PhysicalProperties, Subpixel};
use smithay::reexports::wayland_protocols::xdg::decoration::zv1::server::zxdg_toplevel_decoration_v1::Mode as Decoration;
use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel::State;
use smithay::reexports::wayland_server::backend::{ClientData, ClientId, DisconnectReason};
use smithay::reexports::wayland_server::protocol::{wl_buffer, wl_output::WlOutput, wl_seat, wl_surface::WlSurface};
use smithay::reexports::wayland_server::{Client, Display, DisplayHandle, Resource};
use smithay::utils::{Clock, Logical, Monotonic, Point, Rectangle, SERIAL_COUNTER, Serial, Size};
use smithay::wayland::buffer::BufferHandler;
use smithay::wayland::compositor::{
    CompositorClientState, CompositorHandler, CompositorState, get_parent, is_sync_subsurface,
    with_states,
};
use smithay::wayland::cursor_shape::CursorShapeManagerState;
use smithay::wayland::dmabuf::{
    DmabufFeedbackBuilder, DmabufGlobal, DmabufHandler, DmabufState, ImportNotifier,
};
use smithay::wayland::fifo::FifoManagerState;
use smithay::wayland::idle_inhibit::{IdleInhibitHandler, IdleInhibitManagerState};
use smithay::wayland::output::{OutputHandler, OutputManagerState};
use smithay::wayland::pointer_constraints::PointerConstraintsState;
use smithay::wayland::presentation::PresentationState;
use smithay::wayland::relative_pointer::RelativePointerManagerState;
use smithay::wayland::selection::SelectionHandler;
use smithay::wayland::selection::data_device::{
    ClientDndGrabHandler, DataDeviceHandler, DataDeviceState, ServerDndGrabHandler,
    set_data_device_focus,
};
use smithay::wayland::shell::xdg::decoration::{XdgDecorationHandler, XdgDecorationState};
use smithay::wayland::shell::xdg::{
    PopupSurface, PositionerState, SurfaceCachedState, ToplevelSurface, XdgShellHandler,
    XdgShellState,
};
use smithay::wayland::shm::{ShmHandler, ShmState};
use smithay::wayland::single_pixel_buffer::SinglePixelBufferState;
use smithay::wayland::socket::ListeningSocketSource;
use smithay::wayland::tablet_manager::TabletSeatHandler;
use smithay::wayland::viewporter::ViewporterState;

use crate::arrow::Arrow;
use crate::backend::{Backend, MouseStyle};
use crate::capture::Captures;
use crate::color::{Colors, Encoding, encoding_of};
use crate::displays::{Wanted, Wishes};
use crate::filter::{Filters, Look};
use crate::glow::Glow;
use crate::hdr::Hdr;
use crate::input::Pointer;
use crate::lock::Lock;
use crate::pace::{CatchUp, Pace, SOON};
use crate::region::{Fitted, Region};

/// What the screen is taken to do, if nobody says, in thousandths of a hertz.
const USUAL_REFRESH: i32 = 60_000;

/// The screen that programs have, and all that is on it.
///
/// A pixel is a pixel here: nothing is enlarged for a dense screen, so that a game is drawn as fine as
/// it can be shown.
pub struct Screen {
    pub pace: Pace,
    pub(crate) backend: Backend,
    pub(crate) damage: OutputDamageTracker,
    pub(crate) output: Output,
    /// Which display that is to be.
    pub(crate) wishes: Wishes,
    /// Which part of it the player has.
    region: Region,
    /// How bright the colors of the player are around it, if they are.
    light: Option<Light>,
    /// What makes them, once that was needed. Nothing if it cannot be done.
    pub(crate) glow: Option<Option<Glow>>,
    /// How the player is to look, if not as it is.
    pub(crate) look: Option<Look>,
    /// What makes it look so, once that was needed.
    pub(crate) filters: Option<Filters>,
    /// What players are told of colors.
    pub(crate) colors: Colors,
    /// What makes usual colors of HDR and the other way around, once that was needed.
    pub(crate) hdr: Option<Hdr>,
    /// Whether what is played had HDR when that was looked at last.
    pub(crate) had_hdr: bool,
    /// Whether the display did not take HDR, so that it is not tried again for this player.
    pub(crate) is_refused: bool,
    /// Speaks with Hub, if that is there.
    pub pipe: Option<Pipe>,
    /// Whether Shift+Tab is for Hub.
    pub has_overlay_key: bool,
    /// Those of each [`Layer`], in the order they were opened. The last one is in front.
    windows: [Vec<ToplevelSurface>; Layer::ALL.len()],
    /// Those that opened after the player was asked to end. Some show their menus once more.
    late: Vec<ToplevelSurface>,
    /// Whether something is played, as Hub says.
    plays: bool,
    /// Whether that has a pace of its own.
    is_paced: bool,
    is_ending: bool,
    pub(crate) popups: PopupManager,
    pub(crate) seat: Seat<Self>,
    pub(crate) pointer: Pointer,
    pub(crate) arrow: Arrow,
    /// How far the mouse scrolls, for each that is usual.
    pub(crate) scroll: f64,
    /// What keeps the pointer where it is, if something does.
    pub(crate) lock: Option<Lock>,
    /// The key that was kept from the player, while it is held.
    pub(crate) taken_key: Option<Keycode>,
    pub(crate) clock: Clock<Monotonic>,
    pub(crate) events: LoopHandle<'static, Self>,
    /// Whether something is to be drawn, or to be answered at least.
    pub(crate) is_due: bool,
    /// What draws something without the next frame of the player, if that does not come soon.
    pub(crate) goes_along: Option<RegistrationToken>,
    /// Whether the desktop wants a frame.
    pub(crate) is_wanted: bool,
    pub(crate) catch_up: CatchUp,
    /// What was drawn last, until that shows.
    pub(crate) drawn: Option<RenderElementStates>,
    /// Whether the player has shown anything yet.
    is_shown: bool,
    /// What Hub records.
    pub(crate) captures: Captures,
    /// Whether the window has the keyboard.
    has_focus: bool,
    signal: LoopSignal,
    display: DisplayHandle,
    protocols: Protocols,
}

/// The protocols, each of which smithay does most of.
struct Protocols {
    compositor: CompositorState,
    shell: XdgShellState,
    shm: ShmState,
    dmabuf: DmabufState,
    data_device: DataDeviceState,
    seats: SeatState<Screen>,
}

/// What is known of each program that is connected.
#[derive(Default)]
struct Connected {
    layer: Layer,
    /// Whether it once wanted a window to be maximized. So it is no player, but has something around
    /// what it shows, such as the tabs of a browser, that it leaves out in full screen.
    is_maximized: AtomicBool,
    compositor: CompositorClientState,
}

impl ClientData for Connected {
    fn initialized(&self, _: ClientId) {}
    fn disconnected(&self, _: ClientId, _: DisconnectReason) {}
}

impl Screen {
    /// Makes one that is shown by `backend`.
    pub fn new(
        display: Display<Self>,
        events: &EventLoop<'static, Self>,
        mut backend: Backend,
    ) -> Result<Self> {
        let handle = display.handle();
        let mut seats = SeatState::new();
        let mut seat = seats.new_wl_seat(&handle, "seat0");
        // How keys repeat, as with GNOME.
        seat.add_keyboard(Default::default(), 500, 30)
            .map_err(|error| anyhow!("there is no keyboard: {error}"))?;
        seat.add_pointer();
        let clock = Clock::new();
        let protocols = Protocols {
            compositor: CompositorState::new::<Self>(&handle),
            shell: XdgShellState::new::<Self>(&handle),
            shm: ShmState::new::<Self>(&handle, backend.renderer().shm_formats()),
            dmabuf: share_memory(&handle, &mut backend)?,
            data_device: DataDeviceState::new::<Self>(&handle),
            seats,
        };
        // These need nothing more than to be there.
        OutputManagerState::new_with_xdg_output::<Self>(&handle);
        XdgDecorationState::new::<Self>(&handle);
        ViewporterState::new::<Self>(&handle);
        PresentationState::new::<Self>(&handle, clock.id() as u32);
        // Without it, SDL 3 takes X11 instead.
        FifoManagerState::new::<Self>(&handle);
        SinglePixelBufferState::new::<Self>(&handle);
        CursorShapeManagerState::new::<Self>(&handle);
        IdleInhibitManagerState::new::<Self>(&handle);
        PointerConstraintsState::new::<Self>(&handle);
        RelativePointerManagerState::new::<Self>(&handle);
        Captures::offer(&handle);
        Colors::offer(&handle);

        let properties = PhysicalProperties {
            size: (0, 0).into(),
            subpixel: Subpixel::Unknown,
            make: "Credenza".into(),
            model: "Screen".into(),
        };
        let output = Output::new("Credenza".into(), properties);
        output.create_global::<Self>(&handle);

        hear(&events.handle(), display)?;
        let mut screen = Self {
            pace: Pace::default(),
            damage: backend.damage(),
            backend,
            output,
            wishes: Wishes::default(),
            region: Region::Whole,
            light: None,
            glow: None,
            look: None,
            filters: None,
            colors: Colors::default(),
            hdr: None,
            had_hdr: false,
            is_refused: false,
            pipe: None,
            has_overlay_key: false,
            windows: Default::default(),
            late: Vec::new(),
            plays: false,
            is_paced: false,
            is_ending: false,
            popups: PopupManager::default(),
            seat,
            pointer: Pointer::default(),
            arrow: Arrow::default(),
            scroll: 1.0,
            lock: None,
            taken_key: None,
            clock,
            events: events.handle(),
            is_due: false,
            goes_along: None,
            is_wanted: true,
            catch_up: CatchUp::default(),
            drawn: None,
            is_shown: false,
            captures: Captures::default(),
            has_focus: false,
            signal: events.get_signal(),
            display: handle,
            protocols,
        };
        screen.resize();
        Ok(screen)
    }

    pub(crate) fn display(&self) -> DisplayHandle {
        self.display.clone()
    }

    /// The part of the screen that windows of this `layer` have.
    pub(crate) fn area(&self, layer: Layer) -> Rectangle<i32, Logical> {
        let size = self.backend.size();
        let region = match layer {
            Layer::Player => self.region,
            Layer::Hub | Layer::Around | Layer::Over => Region::Whole,
        };
        region.on((size.w, size.h).into())
    }

    pub(crate) fn layer_of(&self, surface: &WlSurface) -> Layer {
        let client = surface.client();
        client.as_ref().map_or(Layer::default(), layer_of)
    }

    pub(crate) fn of(&self, layer: Layer) -> &[ToplevelSurface] {
        &self.windows[layer as usize]
    }

    /// The windows of this `layer` that have something to show, the last one first.
    fn seen(&self, layer: Layer) -> impl Iterator<Item = &ToplevelSurface> {
        let windows = self.of(layer).iter().rev();
        windows.filter(|window| frame_of(window.wl_surface()).is_some())
    }

    /// Whether the player shows something now.
    pub(crate) fn has_player(&self) -> bool {
        self.seen(Layer::Player).next().is_some()
    }

    /// Whether what is played has shown something, at a pace of its own. It still counts while that is held, as some
    /// displays go dark for a moment with each change.
    pub(crate) fn has_own_pace(&self) -> bool {
        self.is_paced && self.is_shown
    }

    /// Whether what is played is written as HDR.
    pub(crate) fn plays_hdr(&self) -> bool {
        match self.film() {
            Some(window) => encoding_of(window) == Encoding::Hdr,
            // Another window of it may come.
            None => self.had_hdr && self.plays && !self.is_ending,
        }
    }

    /// The window of the player that is no dialog of it.
    pub(crate) fn film(&self) -> Option<&WlSurface> {
        let mut windows = self.seen(Layer::Player);
        let window = windows.find(|window| window.parent().is_none());
        window.map(ToplevelSurface::wl_surface)
    }

    /// Whether the player is between two windows, or is about to end. What it showed stays.
    pub(crate) fn is_between(&self) -> bool {
        self.plays && self.is_shown && !self.has_player()
    }

    /// Does what Hub asks for.
    pub fn follow(&mut self, asked: Asked) {
        match asked {
            Asked::Plays {
                on,
                overlay_key,
                own_pace,
            } => {
                if self.plays && !on && self.is_shown {
                    tracing::info!("the player is over: {}", self.pace);
                }
                self.plays = on;
                self.is_paced = on && own_pace;
                self.has_overlay_key = on && overlay_key;
                (self.is_shown, self.is_ending) = (false, false);
                (self.pace, self.catch_up) = (Pace::default(), CatchUp::default());
                self.place(Region::Whole, None);
                self.look = None;
                self.is_refused = false;
                self.settle();
                self.is_due = true;
            }
            Asked::Ends => self.is_ending = true,
            Asked::Region { part, glow } => match part {
                None => self.place(Region::Whole, glow),
                Some(part) => match Region::part(part.map(f64::from)) {
                    Some(region) => self.place(region, glow),
                    None => tracing::warn!(?part, "this is no part of the screen"),
                },
            },
            Asked::Filter {
                filter,
                shape,
                columns,
                lines,
            } => {
                self.look = filter.map(|filter| Look {
                    filter,
                    shape: shape.filter(|(wide, high)| *wide > 0 && *high > 0),
                    columns: columns.filter(|columns| *columns > 0),
                    lines: lines.filter(|lines| *lines > 0),
                });
                self.settle();
                self.is_due = true;
            }
            Asked::Fullscreen { on } => self.backend.set_fullscreen(on),
            Asked::Display {
                display,
                modes,
                variable,
                hdr,
                trial,
            } => {
                let wanted = Wanted {
                    display,
                    modes,
                    variable,
                    hdr,
                };
                self.want(wanted, trial);
            }
            Asked::Keyboard {
                layout,
                variant,
                delay,
                rate,
            } => self.set_keyboard((&layout, &variant), delay, rate),
            Asked::Mouse {
                speed,
                accelerates,
                scroll,
                natural,
                left_handed,
            } => {
                self.scroll = f64::from(scroll) / 100.0;
                self.backend.set_mouse(MouseStyle {
                    // At -1 the pointer hardly moves any more where it does not accelerate.
                    speed: f64::from(speed.clamp(-5, 5)) / 6.0,
                    accelerates,
                    natural,
                    left_handed,
                });
            }
        }
    }

    /// Takes in how large the window is. The player takes its part for a whole screen.
    pub fn resize(&mut self) {
        self.damage = self.backend.damage();
        self.tell_mode();
        self.captures.resize(self.backend.size());
        for window in self.windows.iter().flatten() {
            if window.is_initial_configure_sent() {
                self.fit(window);
            }
        }
        self.is_due = true;
    }

    /// Tells programs how large the part of the player is, and how often the display shows something new, if that
    /// is not as before.
    pub(crate) fn tell_mode(&mut self) {
        let area = self.area(Layer::Player);
        let mode = Mode {
            size: (area.size.w, area.size.h).into(),
            refresh: self.refresh(),
        };
        if self.output.current_mode() != Some(mode) {
            tracing::info!(?area, refresh = mode.refresh, "the player's screen");
            for other in self.output.modes() {
                self.output.delete_mode(other);
            }
            let place = Some((0, 0).into());
            self.output
                .change_current_state(Some(mode), None, None, place);
            self.output.set_preferred(mode);
        }
    }

    /// Gives the player another `region`, with this `light` around it or none.
    fn place(&mut self, region: Region, light: Option<Light>) {
        self.light = light;
        if region != self.region {
            self.region = region;
            self.resize();
        }
    }

    /// How bright its colors are around the player, if they are to be seen.
    pub(crate) fn light(&self) -> Option<Light> {
        self.light.filter(|_| self.region != Region::Whole)
    }

    fn refresh(&self) -> i32 {
        self.backend.refresh().unwrap_or(USUAL_REFRESH)
    }

    /// How long a frame shows.
    pub(crate) fn frame_time(&self) -> Duration {
        let refresh = self.output.current_mode().map(|mode| mode.refresh);
        Duration::from_secs_f64(1000.0 / f64::from(refresh.unwrap_or(USUAL_REFRESH)))
    }

    /// Has `window` fill the part of the player, unless it belongs to another one, and says so.
    fn fit(&self, window: &ToplevelSurface) {
        let layer = self.layer_of(window.wl_surface());
        let fills = window.parent().is_none() && layer != Layer::Over;
        let size = fills.then(|| self.area(layer).size);
        let client = window.wl_surface().client();
        let connected = client.as_ref().and_then(Client::get_data::<Connected>);
        let is_maximized =
            connected.is_some_and(|connected| connected.is_maximized.load(Ordering::Relaxed));
        window.with_pending_state(|state| {
            state.size = size;
            state.states.set(State::Activated);
            if !fills {
                state.states.unset(State::Fullscreen);
            } else if is_maximized {
                // It is in full screen only while it wants to be.
                state.states.set(State::Maximized);
            } else {
                state.states.set(State::Fullscreen);
            }
        });
        window.send_configure();
    }

    /// Answers a wish of `window` for another size with the one it has.
    fn insist(&self, window: &ToplevelSurface) {
        // Else that is said when it asks what size it is to begin with.
        if window.is_initial_configure_sent() {
            self.fit(window);
        }
    }

    /// The windows that show, from the front to the back, and where they are. That of the player is
    /// as large as its part of the screen allows, whatever size it has; those that belong to it, and
    /// those over everything, are no larger than they want to be.
    pub(crate) fn shown(&self) -> impl Iterator<Item = (&WlSurface, Fitted)> {
        let (under, over) = match self.of(Layer::Around) {
            [under, over @ ..] => (Some(under), over),
            [] => (None, &[][..]),
        };
        let has_player = self.has_player();
        let on = |layer| {
            let area = self.area(layer);
            move |window| (window, area, layer)
        };
        let windows = self.seen(Layer::Over).map(on(Layer::Over));
        let windows = windows.chain(over.iter().rev().map(on(Layer::Around)));
        let windows = windows.chain(self.seen(Layer::Player).map(on(Layer::Player)));
        let under = under.filter(|_| has_player).map(on(Layer::Around));
        // Hub itself is behind what is played, all over the screen, and draws nothing meanwhile.
        let hub = self.seen(Layer::Hub).next().filter(|_| !has_player);
        let windows = windows.chain(under).chain(hub.map(on(Layer::Hub)));
        windows.filter_map(|(window, area, layer)| {
            let surface = window.wl_surface();
            let belongs = window.parent().is_some() || layer == Layer::Over;
            Some((surface, Fitted::new(frame_of(surface)?, area, belongs)))
        })
    }

    /// Takes in whether the window has the keyboard.
    pub fn focus(&mut self, on: bool) {
        self.has_focus = on;
        self.say(&Said::Focus { on });
        if !on {
            self.let_go_of_keys();
        }
    }

    /// The window of the player that is in front, if nothing is over it and it has the keyboard.
    pub(crate) fn played(&self) -> Option<&WlSurface> {
        let is_front = self.of(Layer::Around).len() <= 1 && self.of(Layer::Over).is_empty();
        let window = self.played_window();
        window.filter(|_| self.has_focus && is_front)
    }

    /// The window of the player that is in front of its others.
    pub(crate) fn played_window(&self) -> Option<&WlSurface> {
        self.seen(Layer::Player)
            .next()
            .map(ToplevelSurface::wl_surface)
    }

    /// The window that is shown as [`look`](Self::look) says: not a dialog of the player.
    pub(crate) fn filtered_window(&self) -> Option<&WlSurface> {
        self.look?;
        // It is about to have the usual colors, as it is told.
        self.film().filter(|_| !self.plays_hdr())
    }

    /// Gives the keyboard to the window in front.
    fn refocus(&mut self) {
        let front = self.shown().next().filter(|_| self.has_focus);
        let front = front.map(|(surface, _)| surface.clone());
        if let Some(keyboard) = self.seat.get_keyboard()
            && keyboard.current_focus() != front
        {
            keyboard.set_focus(self, front, SERIAL_COUNTER.next_serial());
        }
    }

    /// Tells Hub, if that is there.
    pub(crate) fn say(&self, message: &Said) {
        if let Some(pipe) = &self.pipe {
            pipe.say(message);
        }
    }

    /// Ends this, and what is still shown loses its screen.
    pub fn stop(&mut self) {
        if self.is_shown {
            tracing::info!("the player is left: {}", self.pace);
        }
        self.signal.stop();
    }

    /// Does what closing the window means, which the user did with something of the desktop.
    pub fn close(&mut self) {
        let front = match self.has_player() {
            true => Layer::Player,
            false => Layer::Hub,
        };
        for window in self.of(front) {
            window.send_close();
        }
    }

    /// Draws, and has everything told that is waiting to be. To be called after whatever happens.
    pub fn go_on(&mut self) {
        self.refocus();
        self.look_under_pointer();
        self.follow_lock();
        self.draw();
        self.popups.cleanup();
        self.colors.answer();
        if let Err(error) = self.display.flush_clients() {
            tracing::warn!(%error, "a program cannot be told");
        }
    }
}

/// The layer that the windows of a program are in.
pub(crate) fn layer_of(client: &Client) -> Layer {
    let connected = client.get_data::<Connected>();
    connected.map_or(Layer::default(), |connected| connected.layer)
}

/// What a window is of its surface, without shadows, once it has drawn anything.
pub(crate) fn frame_of(surface: &WlSurface) -> Option<Rectangle<i32, Logical>> {
    let size: Size<i32, Logical> =
        with_renderer_surface_state(surface, |state| state.surface_size())??;
    let said = with_states(surface, |states| {
        let mut state = states.cached_state.get::<SurfaceCachedState>();
        state.current().geometry
    });
    Some(said.unwrap_or_else(|| Rectangle::from_size(size)))
}

/// Lets players share memory of the graphics card, and says which card that is.
fn share_memory(display: &DisplayHandle, backend: &mut Backend) -> Result<DmabufState> {
    let renderer = backend.renderer();
    let formats = renderer.dmabuf_formats();
    let mut state = DmabufState::new();
    match graphics_card(renderer.egl_context().display()) {
        Ok(node) => {
            tracing::info!(%node, "drawing with this graphics card");
            let feedback = DmabufFeedbackBuilder::new(node.dev_id(), formats).build()?;
            state.create_global_with_default_feedback::<Screen>(display, &feedback);
        }
        Err(error) => {
            tracing::warn!("it is not known which graphics card draws: {error:#}");
            state.create_global::<Screen>(display, formats);
        }
    }
    Ok(state)
}

/// Which graphics card draws on `display`.
fn graphics_card(display: &EGLDisplay) -> Result<DrmNode> {
    let device = EGLDevice::device_for_display(display);
    let node = device.and_then(|device| device.try_get_render_node());
    match node {
        Ok(Some(node)) => Ok(node),
        // The driver of NVIDIA does not say, and players that use it show nothing without knowing.
        Ok(None) => card_of_nvidia().context("it has no name"),
        Err(error) => card_of_nvidia().context(error),
    }
}

/// The card that the driver of NVIDIA has, if there is one.
fn card_of_nvidia() -> Option<DrmNode> {
    let cards = std::fs::read_dir("/sys/class/drm").ok()?.flatten();
    let mut names = cards.filter_map(|card| {
        let driver = std::fs::read_link(card.path().join("device/driver")).ok()?;
        let name = card.file_name().into_string().ok()?;
        (name.starts_with("renderD") && driver.ends_with("nvidia")).then_some(name)
    });
    DrmNode::from_path(format!("/dev/dri/{}", names.next()?)).ok()
}

/// Has what programs say on `display` heard from now on.
fn hear(events: &LoopHandle<'static, Screen>, display: Display<Screen>) -> Result<()> {
    let said = Generic::new(display, Interest::READ, Trigger::Level);
    let heard = events.insert_source(said, |_, display, screen| {
        // SAFETY: it is not dropped, but stays in the loop.
        #[allow(unsafe_code, reason = "there is no other way to hear programs")]
        unsafe { display.get_mut() }.dispatch_clients(screen)?;
        Ok(PostAction::Continue)
    });
    heard.map_err(|error| anyhow!("nobody can be heard: {error}"))?;
    Ok(())
}

/// Lets programs connect at `path`, whose windows are in this `layer`.
pub fn listen(events: &LoopHandle<'static, Screen>, layer: Layer, path: &Path) -> Result<()> {
    // A whole path is taken as it is.
    let socket = ListeningSocketSource::with_name(path.to_str().context("not UTF-8")?)?;
    let connected = events.insert_source(socket, move |stream, (), screen| {
        let data = Connected {
            layer,
            ..Connected::default()
        };
        if let Err(error) = screen.display.insert_client(stream, Arc::new(data)) {
            tracing::warn!(%error, "a program cannot be connected");
        }
    });
    connected.map_err(|error| anyhow!("nobody can connect: {error}"))?;
    Ok(())
}

impl CompositorHandler for Screen {
    fn compositor_state(&mut self) -> &mut CompositorState {
        &mut self.protocols.compositor
    }

    fn client_compositor_state<'a>(&self, client: &'a Client) -> &'a CompositorClientState {
        let connected = client.get_data::<Connected>();
        #[allow(clippy::expect_used, reason = "every program is connected in `listen`")]
        &connected.expect("a program without data").compositor
    }

    fn commit(&mut self, surface: &WlSurface) {
        on_commit_buffer_handler::<Self>(surface);
        self.popups.commit(surface);
        if !is_sync_subsurface(surface) {
            let mut root = surface.clone();
            while let Some(parent) = get_parent(&root) {
                root = parent;
            }
            self.committed(&root);
        }
        if let Some(PopupKind::Xdg(popup)) = self.popups.find_popup(surface)
            && !popup.is_initial_configure_sent()
            && let Err(error) = popup.send_configure()
        {
            tracing::debug!(%error, "a menu cannot open");
        }
        let layer = self.layer_of(surface);
        if layer == Layer::Hub && self.has_player() {
            // Nobody sees it. It is answered once it shows again.
        } else if layer == Layer::Player {
            self.is_due = true;
        } else {
            self.go_along();
        }
    }
}

impl Screen {
    /// Has what changed around the player, or over it, drawn with the next frame of that, if there
    /// is one soon. By itself it would take the place of that frame, which would be seen later,
    /// and so would all after it.
    pub(crate) fn go_along(&mut self) {
        if !self.pace.goes_on(Instant::now()) {
            self.is_due = true;
            return;
        }
        // Counted from the first change that was not drawn yet.
        if self.goes_along.is_some() {
            return;
        }
        let late = |_, (): &mut (), screen: &mut Self| {
            screen.goes_along = None;
            screen.is_due = true;
            TimeoutAction::Drop
        };
        let timer = Timer::from_duration(SOON);
        match self.events.insert_source(timer, late) {
            Ok(timer) => self.goes_along = Some(timer),
            Err(_) => self.is_due = true,
        }
    }

    /// Takes in that a window that has this surface changed.
    fn committed(&mut self, surface: &WlSurface) {
        let mut windows = self.windows.iter().flatten().chain(&self.late);
        let Some(window) = windows.find(|window| window.wl_surface() == surface) else {
            return;
        };
        if !window.is_initial_configure_sent() {
            self.fit(window);
        } else if self.layer_of(surface) == Layer::Player && frame_of(surface).is_some() {
            if self.plays && !self.is_shown {
                tracing::info!("the player shows its first frame");
                self.is_shown = true;
                self.say(&Said::Shown);
                self.settle();
            }
            self.pace.came(Instant::now());
            if self.plays_hdr() != self.had_hdr {
                self.settle();
            }
        }
    }
}

impl Screen {
    /// Puts a menu where it wants to be, as far as that is within its window: nothing is to be over
    /// what Hub has around that.
    fn place_popup(&self, popup: &PopupSurface, positioner: PositionerState) {
        let kind = PopupKind::Xdg(popup.clone());
        let window = find_popup_root_surface(&kind).ok();
        let room = window.as_ref().and_then(frame_of).map(|frame| {
            let place = Point::default() - get_popup_toplevel_coords(&kind);
            Rectangle::new(place, frame.size)
        });
        popup.with_pending_state(|state| {
            state.geometry = match room {
                Some(room) => positioner.get_unconstrained_geometry(room),
                None => positioner.get_geometry(),
            };
            state.positioner = positioner;
        });
    }
}

impl BufferHandler for Screen {
    fn buffer_destroyed(&mut self, _: &wl_buffer::WlBuffer) {}
}

impl ShmHandler for Screen {
    fn shm_state(&self) -> &ShmState {
        &self.protocols.shm
    }
}

impl DmabufHandler for Screen {
    fn dmabuf_state(&mut self) -> &mut DmabufState {
        &mut self.protocols.dmabuf
    }

    fn dmabuf_imported(&mut self, _: &DmabufGlobal, memory: Dmabuf, notifier: ImportNotifier) {
        match self.backend.renderer().import_dmabuf(&memory, None) {
            Ok(_) => drop(notifier.successful::<Self>()),
            Err(error) => {
                tracing::warn!(%error, "memory of a player cannot be used");
                notifier.failed();
            }
        }
    }
}

impl XdgShellHandler for Screen {
    fn xdg_shell_state(&mut self) -> &mut XdgShellState {
        &mut self.protocols.shell
    }

    fn new_toplevel(&mut self, window: ToplevelSurface) {
        // Its size is said when it asks for that; until then it may still get a parent.
        match self.layer_of(window.wl_surface()) {
            Layer::Player if self.is_ending => self.late.push(window),
            layer => self.windows[layer as usize].push(window),
        }
    }

    fn toplevel_destroyed(&mut self, window: ToplevelSurface) {
        for windows in self.windows.iter_mut().chain([&mut self.late]) {
            windows.retain(|other| *other != window);
        }
        self.is_due = true;
    }

    fn fullscreen_request(&mut self, window: ToplevelSurface, _: Option<WlOutput>) {
        window.with_pending_state(|state| state.states.set(State::Fullscreen));
        self.insist(&window);
    }

    fn unfullscreen_request(&mut self, window: ToplevelSurface) {
        window.with_pending_state(|state| state.states.unset(State::Fullscreen));
        self.insist(&window);
    }

    fn maximize_request(&mut self, window: ToplevelSurface) {
        let client = window.wl_surface().client();
        if let Some(connected) = client.as_ref().and_then(Client::get_data::<Connected>)
            && !connected.is_maximized.swap(true, Ordering::Relaxed)
            && window.is_initial_configure_sent()
        {
            // It was put there without wanting that.
            window.with_pending_state(|state| state.states.unset(State::Fullscreen));
        }
        self.insist(&window);
    }

    fn unmaximize_request(&mut self, window: ToplevelSurface) {
        self.insist(&window);
    }

    fn new_popup(&mut self, popup: PopupSurface, positioner: PositionerState) {
        self.place_popup(&popup, positioner);
        if let Err(error) = self.popups.track_popup(PopupKind::Xdg(popup)) {
            tracing::debug!(%error, "a menu belongs to nothing");
        }
    }

    fn reposition_request(&mut self, popup: PopupSurface, positioner: PositionerState, token: u32) {
        self.place_popup(&popup, positioner);
        popup.send_repositioned(token);
    }

    fn grab(&mut self, _: PopupSurface, _: wl_seat::WlSeat, _: Serial) {}
}

/// Windows are told that somebody else draws their borders, and nobody does.
impl XdgDecorationHandler for Screen {
    fn new_decoration(&mut self, window: ToplevelSurface) {
        window.with_pending_state(|state| state.decoration_mode = Some(Decoration::ServerSide));
        if window.is_initial_configure_sent() {
            window.send_pending_configure();
        }
    }

    fn request_mode(&mut self, window: ToplevelSurface, _: Decoration) {
        self.new_decoration(window);
    }

    fn unset_mode(&mut self, window: ToplevelSurface) {
        self.new_decoration(window);
    }
}

impl SeatHandler for Screen {
    type KeyboardFocus = WlSurface;
    type PointerFocus = WlSurface;
    type TouchFocus = WlSurface;

    fn seat_state(&mut self) -> &mut SeatState<Self> {
        &mut self.protocols.seats
    }

    fn cursor_image(&mut self, _: &Seat<Self>, image: CursorImageStatus) {
        self.pointer.image = image;
        self.show_pointer();
    }

    fn focus_changed(&mut self, seat: &Seat<Self>, focused: Option<&WlSurface>) {
        let client = focused.and_then(|surface| self.display.get_client(surface.id()).ok());
        set_data_device_focus(&self.display, seat, client);
    }
}

impl TabletSeatHandler for Screen {}

impl SelectionHandler for Screen {
    type SelectionUserData = ();
}

impl DataDeviceHandler for Screen {
    fn data_device_state(&self) -> &DataDeviceState {
        &self.protocols.data_device
    }
}

impl ClientDndGrabHandler for Screen {}

impl ServerDndGrabHandler for Screen {
    fn send(&mut self, _: String, _: OwnedFd, _: Seat<Self>) {}
}

impl OutputHandler for Screen {}

/// Hub keeps the screen on while something is played.
impl IdleInhibitHandler for Screen {
    fn inhibit(&mut self, _: WlSurface) {}
    fn uninhibit(&mut self, _: WlSurface) {}
}

smithay::delegate_compositor!(Screen);
smithay::delegate_shm!(Screen);
smithay::delegate_dmabuf!(Screen);
smithay::delegate_xdg_shell!(Screen);
smithay::delegate_xdg_decoration!(Screen);
smithay::delegate_seat!(Screen);
smithay::delegate_cursor_shape!(Screen);
smithay::delegate_data_device!(Screen);
smithay::delegate_output!(Screen);
smithay::delegate_viewporter!(Screen);
smithay::delegate_presentation!(Screen);
smithay::delegate_fifo!(Screen);
smithay::delegate_single_pixel_buffer!(Screen);
smithay::delegate_idle_inhibit!(Screen);
smithay::delegate_relative_pointer!(Screen);
