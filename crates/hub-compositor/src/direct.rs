//! The screen itself, where there is no desktop (ADR-0092): the kernel shows what is drawn into its
//! memory, and libinput says what is done with the keyboard and the mouse. Who sits at the machine
//! may have both, which logind sees to; it takes them away while another console is on.

use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use calloop::LoopHandle;
use hub_pipe::compositor::{Display, DisplayMode};
use smithay::backend::allocator::Fourcc;
use smithay::backend::allocator::gbm::{GbmAllocator, GbmBufferFlags, GbmDevice};
use smithay::backend::drm::{
    DrmDevice, DrmDeviceFd, DrmDeviceNotifier, DrmEvent, DrmEventMetadata, DrmEventTime,
    GbmBufferedSurface,
};
use smithay::backend::egl::{EGLContext, EGLDisplay};
use smithay::backend::input::InputEvent;
use smithay::backend::libinput::{LibinputInputBackend, LibinputSessionInterface};
use smithay::backend::renderer::Bind;
use smithay::backend::renderer::damage::{Error as DamageError, OutputDamageTracker};
use smithay::backend::renderer::element::{RenderElement, RenderElementStates};
use smithay::backend::renderer::gles::GlesRenderer;
use smithay::backend::session::libseat::LibSeatSession;
use smithay::backend::session::{Event as SessionEvent, Session};
use smithay::backend::udev::{UdevBackend, UdevEvent, all_gpus};
use smithay::output::Mode as OutputMode;
use smithay::reexports::drm::control::atomic::AtomicModeReq;
use smithay::reexports::drm::control::{
    AtomicCommitFlags, Device, Mode, ModeFlags, ModeTypeFlags, connector, crtc, property,
};
use smithay::reexports::input::event::{DeviceEvent, EventTrait};
use smithay::reexports::input::{
    AccelProfile, Device as InputDevice, Event as InputEventOf, Libinput,
};
use smithay::reexports::rustix::fs::OFlags;
use smithay::utils::{Clock, DeviceFd, Monotonic, Physical, Size};

use crate::backend::{Backend, MouseStyle, Shown};
use crate::cards::{self, Card};
use crate::displays::{Looked, There, Wanted};
use crate::edid;
use crate::hdr::{Brightness, metadata};
use crate::screen::Screen;

/// How large the screen is taken to be while there is none.
const USUAL_SIZE: (i32, i32) = (1280, 720);
/// How long a frame shows while nobody says when the next one is wanted.
const USUAL_TIME: Duration = Duration::from_micros(16_667);
/// How the colors of a pixel are written, the best first. Every screen has one of these.
const COLORS: [Fourcc; 2] = [Fourcc::Xrgb8888, Fourcc::Argb8888];
/// The same for HDR, where steps are seen with fewer than 10 bits.
const FINE_COLORS: [Fourcc; 6] = [
    Fourcc::Xbgr2101010,
    Fourcc::Abgr2101010,
    Fourcc::Xrgb2101010,
    Fourcc::Argb2101010,
    COLORS[0],
    COLORS[1],
];
/// How many bits those have.
const FINE: u64 = 10;
/// What the kernel calls that which says how colors are written, for a display.
const METADATA: &str = "HDR_OUTPUT_METADATA";
const COLORSPACE: &str = "Colorspace";
const MOST_BITS: &str = "max bpc";
/// How often to look whether the driver of the graphics card is there.
const LOOK_EVERY: Duration = Duration::from_millis(50);
/// Takes any display to have HDR. It is seen as it is written, so too pale. For trials.
const PRETEND: &str = "HUB_COMPOSITOR_PRETEND_HDR";
const BLACK: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

type Surface = GbmBufferedSurface<GbmAllocator<DrmDeviceFd>, ()>;

/// A display that is connected.
struct Connected {
    connector: connector::Handle,
    display: Display,
    /// What the kernel calls the modes of the display, in the same order.
    modes: Vec<Mode>,
    /// How bright it gets with HDR, if it and the card can do that.
    brightness: Option<Brightness>,
}

/// The display that shows something.
struct Lit {
    connector: connector::Handle,
    surface: Surface,
    id: String,
    mode: DisplayMode,
    of_kernel: Mode,
    has_hdr: bool,
}

pub struct Direct {
    renderer: GlesRenderer,
    gbm: GbmDevice<DrmDeviceFd>,
    /// What the kernel calls the graphics card.
    card: String,
    /// Those that could not be had.
    broken: Vec<String>,
    /// What is connected to the other cards.
    others: Vec<Display>,
    /// Whether the display that is wanted is among those.
    is_elsewhere: bool,
    connected: Vec<Connected>,
    /// None while no display is connected, or it is not known yet which one is wanted.
    lit: Option<Lit>,
    /// What was tried for that, the best first.
    tried: Vec<(connector::Handle, String, DisplayMode)>,
    size: Size<i32, Physical>,
    refresh: Option<i32>,
    input: Libinput,
    session: LibSeatSession,
    /// Every keyboard, mouse and so on.
    devices: Vec<InputDevice>,
    /// How each mouse is to be, once Hub said that.
    mouse: Option<MouseStyle>,
    /// Whether this console is the one that is on.
    is_on: bool,
    /// Whether another console was asked for. This one can still be on for a moment, and must not get HDR again.
    is_leaving: bool,
    /// Whether the last frame could not be shown.
    has_failed: bool,
    // Last, as it puts back what the console showed.
    drm: DrmDevice,
}

/// How bright displays are taken to be with HDR for trials, if they are.
fn pretended() -> Option<Brightness> {
    std::env::var_os(PRETEND).map(|_| Brightness {
        most: Some(1000),
        least: 50,
    })
}

/// A graphics card that can draw and show.
struct Opened {
    name: String,
    drm: DrmDevice,
    flips: DrmDeviceNotifier,
    gbm: GbmDevice<DrmDeviceFd>,
    renderer: GlesRenderer,
}

impl Opened {
    fn new(session: &mut LibSeatSession, name: &str) -> Result<Self> {
        let path = Path::new("/dev/dri").join(name);
        let flags = OFlags::RDWR | OFlags::CLOEXEC | OFlags::NOCTTY | OFlags::NONBLOCK;
        let file = session.open(&path, flags);
        let file = file.with_context(|| format!("cannot open {}", path.display()))?;
        let file = DrmDeviceFd::new(DeviceFd::from(file));
        let (drm, flips) = DrmDevice::new(file.clone(), true)?;
        let gbm = GbmDevice::new(file)?;
        // SAFETY: the device is alive for as long as the renderer, which has a part of it.
        #[allow(unsafe_code, reason = "there is no other way to draw on a card")]
        let renderer = unsafe {
            let display = EGLDisplay::new(gbm.clone())?;
            GlesRenderer::new(EGLContext::new(&display)?)?
        };
        Ok(Self {
            name: name.into(),
            drm,
            flips,
            gbm,
            renderer,
        })
    }
}

/// The graphics cards of this `seat`, the best first for the display that is `chosen`.
fn find_cards(seat: &str, chosen: Option<&str>) -> Vec<Card> {
    let paths = all_gpus(seat).unwrap_or_else(|error| {
        tracing::error!(%error, "the graphics cards are not known");
        Vec::new()
    });
    let name = |path: PathBuf| Some(path.file_name()?.to_str()?.to_owned());
    let names = paths.into_iter().filter_map(name);
    let cards = names.map(|name| Card::read(Path::new(cards::PLACE), &name));
    let mut cards: Vec<_> = cards.collect();
    cards::sort(&mut cards, chosen);
    cards
}

/// The same, once the driver of the best one is there. At the start of a machine that can come after this.
fn wait_for_cards(seat: &str, chosen: Option<&str>) -> Vec<Card> {
    let mut has_waited = false;
    loop {
        let cards = find_cards(seat, chosen);
        // That clock begins when the machine starts.
        let since_start = Clock::<Monotonic>::new().now().into();
        if !cards::is_early(cards.first(), since_start) {
            return cards;
        }
        if !std::mem::replace(&mut has_waited, true) {
            tracing::info!("waiting for the driver of the graphics card");
        }
        std::thread::sleep(LOOK_EVERY);
    }
}

impl Direct {
    /// Takes the screen, the keyboard and the mouse of the console that this was started on. The graphics
    /// card is the one of the display that is `chosen`, if that is there.
    pub fn open(events: &LoopHandle<'static, Screen>, chosen: Option<&str>) -> Result<Self> {
        let (mut session, notifier) =
            LibSeatSession::new().context("it takes a login at the machine itself")?;
        let seat = session.seat();
        let mut broken = Vec::new();
        let mut opened = None;
        for card in wait_for_cards(&seat, chosen) {
            match Opened::new(&mut session, &card.name) {
                Ok(card) => {
                    opened = Some(card);
                    break;
                }
                Err(error) => {
                    tracing::error!(
                        card = card.name,
                        "this graphics card cannot be had: {error:#}"
                    );
                    broken.push(card.name);
                }
            }
        }
        let opened = opened.context("there is no graphics card that shows anything")?;
        let Opened {
            name: card,
            drm,
            flips,
            gbm,
            renderer,
        } = opened;
        tracing::info!(card, atomic = drm.is_atomic(), "drawing without a desktop");

        let mut input = Libinput::new_with_udev(LibinputSessionInterface::from(session.clone()));
        let seated = input.udev_assign_seat(&seat);
        seated.map_err(|()| anyhow!("there is no keyboard and no mouse"))?;

        // Those that are there already are told only with the first event otherwise.
        input.dispatch().context("the devices are not known")?;
        let there = input.by_ref().filter_map(|event| match event {
            InputEventOf::Device(DeviceEvent::Added(event)) => Some(event.device()),
            _ => None,
        });
        let devices = there.collect();

        let failed = |error: String| anyhow!("cannot follow what happens: {error}");
        let heard = LibinputInputBackend::new(input.clone());
        let heard = events.insert_source(heard, |mut event, (), screen| {
            match (&mut event, screen.direct()) {
                (InputEvent::DeviceAdded { device }, Some(direct)) => direct.meet(device),
                (InputEvent::DeviceRemoved { device }, Some(direct)) => {
                    direct.devices.retain(|other| other != device);
                }
                _ => {}
            }
            screen.input(event);
        });
        heard.map_err(|error| failed(error.to_string()))?;
        let flipped = events.insert_source(flips, |event, about, screen| match event {
            DrmEvent::VBlank(_) => screen.flipped(about.as_ref()),
            DrmEvent::Error(error) => tracing::error!(%error, "the screen does not go on"),
        });
        flipped.map_err(|error| failed(error.to_string()))?;
        let switched = events.insert_source(notifier, |event, &mut (), screen| {
            screen.switched(matches!(event, SessionEvent::ActivateSession));
        });
        switched.map_err(|error| failed(error.to_string()))?;
        let own = drm.device_id();
        let plugged = events.insert_source(UdevBackend::new(&seat)?, move |event, (), screen| {
            match event {
                // Nothing can be shown any more, nor can another card take over what is drawn (ADR-0104).
                UdevEvent::Removed { device_id } if device_id == own => {
                    tracing::error!("the graphics card is gone");
                    screen.stop();
                }
                _ => screen.look_again(),
            }
        });
        plugged.map_err(|error| failed(error.to_string()))?;

        Ok(Self {
            renderer,
            gbm,
            card,
            broken,
            others: Vec::new(),
            is_elsewhere: false,
            connected: Vec::new(),
            lit: None,
            tried: Vec::new(),
            size: USUAL_SIZE.into(),
            refresh: None,
            input,
            session,
            devices,
            mouse: None,
            is_on: true,
            is_leaving: false,
            has_failed: false,
            drm,
        })
    }

    pub fn renderer(&mut self) -> &mut GlesRenderer {
        &mut self.renderer
    }

    pub fn size(&self) -> Size<i32, Physical> {
        self.size
    }

    pub fn refresh(&self) -> Option<i32> {
        self.refresh
    }

    /// Has each mouse be so, also those that come later.
    pub fn set_mouse(&mut self, style: MouseStyle) {
        self.mouse = Some(style);
        for device in &mut self.devices {
            set_up(device, style);
        }
    }

    /// Takes in a `device` that was plugged in.
    fn meet(&mut self, device: &mut InputDevice) {
        if let Some(style) = self.mouse {
            set_up(device, style);
        }
        self.devices.push(device.clone());
    }

    /// Goes to the console with this number.
    pub fn go_to(&mut self, console: i32) {
        if std::env::var("XDG_VTNR").ok() == Some(console.to_string()) {
            return;
        }
        // It would be shown with the wrong colors. Once this one is away it is too late for that.
        self.set_hdr(false);
        self.is_leaving = true;
        if let Err(error) = self.session.change_vt(console) {
            tracing::warn!(%error, console, "cannot go to another console");
            self.is_leaving = false;
        }
    }

    /// Finds out which displays are connected, and shows on the one that this `wanted` means now.
    pub fn look(&mut self, wanted: &Wanted) -> Looked {
        // It is found out once this console is on again.
        if !self.is_on {
            return Looked::default();
        }
        self.connected = self.find();
        // After that, which has the kernel look again.
        self.look_elsewhere(wanted.display.as_deref());
        let displays: Vec<_> = self.connected.iter().map(|it| it.display.clone()).collect();
        let attempts = wanted.attempts(&displays);
        let to_try: Vec<_> = attempts
            .iter()
            .map(|(at, mode)| {
                (
                    self.connected[*at].connector,
                    displays[*at].id.clone(),
                    *mode,
                )
            })
            .collect();
        let shows = self.lit.as_ref();
        let shows = shows.map(|lit| (lit.connector, lit.id.clone(), lit.mode));
        // One that is not the best was shown on after the better ones were tried.
        if shows.is_some() && (to_try.first() == shows.as_ref() || to_try == self.tried) {
            self.tried = to_try;
            return Looked::default();
        }
        let was_dark = shows.is_none();
        self.tried = to_try;
        // Another display can only have what this one lets go of.
        self.darken();
        for (nth, (at, mode)) in attempts.into_iter().enumerate() {
            let Connected {
                connector,
                display,
                modes,
                ..
            } = &self.connected[at];
            let (connector, name, id) = (*connector, display.name.clone(), display.id.clone());
            let of_kernel = display.modes.iter().position(|other| *other == mode);
            let Some(of_kernel) = of_kernel.map(|at| modes[at]) else {
                continue;
            };
            match self.light(connector, of_kernel, None) {
                Ok(surface) => {
                    let shown = OutputMode::from(of_kernel);
                    tracing::info!(name, id, size = ?shown.size, refresh = shown.refresh, "showing on this display");
                    self.size = shown.size;
                    self.refresh = Some(shown.refresh);
                    self.lit = Some(Lit {
                        connector,
                        surface,
                        id,
                        mode,
                        of_kernel,
                        has_hdr: false,
                    });
                    return Looked {
                        is_other: true,
                        is_refused: nth > 0,
                    };
                }
                Err(error) => tracing::warn!(name, id, ?mode, "it does not show that: {error:#}"),
            }
        }
        tracing::info!(connected = displays.len(), "no display shows anything");
        Looked {
            is_other: !was_dark,
            is_refused: !displays.is_empty(),
        }
    }

    /// Finds out what is connected to other cards, and whether the display that is to show is there.
    fn look_elsewhere(&mut self, chosen: Option<&str>) {
        let mut cards = find_cards(&self.session.seat(), chosen);
        cards.retain(|card| !self.broken.contains(&card.name));
        self.is_elsewhere = cards::is_elsewhere(&cards, &self.card);
        let others = cards.into_iter().filter(|card| card.name != self.card);
        let others = others.flat_map(|card| card.displays).filter(|other| {
            // One display can be plugged into both.
            !self.connected.iter().any(|own| own.display.id == other.id)
        });
        self.others = others
            .map(|display| Display {
                other_card: true,
                ..display
            })
            .collect();
    }

    /// The displays there are, and which one shows, and how.
    pub fn displays(&self) -> There {
        let own = self.connected.iter().map(|it| &it.display);
        There {
            all: own.chain(&self.others).cloned().collect(),
            shown: self.lit.as_ref().map(|lit| (lit.id.clone(), lit.mode)),
            is_elsewhere: self.is_elsewhere,
        }
    }

    /// The displays that are connected, by where they are.
    fn find(&self) -> Vec<Connected> {
        let Ok(resources) = self.drm.resource_handles() else {
            return Vec::new();
        };
        let handles = resources.connectors().iter();
        let infos = handles.filter_map(|handle| self.drm.get_connector(*handle, true).ok());
        let infos = infos.filter(|info| info.state() == connector::State::Connected);
        let mut all: Vec<Connected> = infos.map(|info| self.describe(&info)).collect();
        all.sort_by(|one, other| one.display.port.cmp(&other.display.port));
        cards::tell_apart(all.iter_mut().map(|it| &mut it.display));
        all
    }

    fn describe(&self, info: &connector::Info) -> Connected {
        let port = format!("{}-{}", info.interface().as_str(), info.interface_id());
        // One that shows every other line at a time is for old televisions, and most cards do not.
        let is_whole = |mode: &&Mode| !mode.flags().contains(ModeFlags::INTERLACE);
        let mut modes: Vec<_> = info.modes().iter().filter(is_whole).copied().collect();
        // The kernel has the best first otherwise.
        modes.sort_by_key(|mode| !mode.mode_type().contains(ModeTypeFlags::PREFERRED));
        let mut shown: Vec<DisplayMode> = Vec::new();
        modes.retain(|mode| {
            let mode = shown_as(*mode);
            let is_new = !shown.contains(&mode);
            shown.extend(is_new.then_some(mode));
            is_new
        });
        let edid = self.edid(info.handle());
        let brightness = edid.as_deref().and_then(edid::brightness);
        let brightness = brightness.filter(|_| self.can_have_hdr(info.handle()));
        let brightness = brightness.or_else(pretended);
        Connected {
            connector: info.handle(),
            display: Display {
                modes: shown,
                variable: self.can_vary(info.handle()),
                hdr: brightness.is_some(),
                ..cards::display(port, edid.as_deref())
            },
            modes,
            brightness,
        }
    }

    /// What the display at `connector` says of itself, if it does.
    fn edid(&self, connector: connector::Handle) -> Option<Vec<u8>> {
        let (kind, value) = self.property(connector, "EDID")?;
        let property::Value::Blob(blob) = kind.convert_value(value) else {
            return None;
        };
        // There is none while nothing is connected.
        (blob != 0).then(|| self.drm.get_property_blob(blob).ok())?
    }

    /// Whether the display at `connector` can wait for frames. Cards without atomic changes cannot have it do so.
    fn can_vary(&self, connector: connector::Handle) -> bool {
        let can = self.property(connector, "vrr_capable");
        self.drm.is_atomic() && can.is_some_and(|(_, value)| value != 0)
    }

    /// Whether the card can have the display at `connector` show HDR.
    fn can_have_hdr(&self, connector: connector::Handle) -> bool {
        self.drm.is_atomic()
            && self.property(connector, METADATA).is_some()
            && self.colorspace(connector, "BT2020_RGB").is_some()
    }

    /// What the kernel says of the `connector` under this `name`, and what kind of value that is.
    fn property(
        &self,
        connector: connector::Handle,
        name: &str,
    ) -> Option<(property::ValueType, property::RawValue)> {
        let (info, value) = self.named(connector, name)?;
        Some((info.value_type(), value))
    }

    fn named(
        &self,
        connector: connector::Handle,
        name: &str,
    ) -> Option<(property::Info, property::RawValue)> {
        let properties = self.drm.get_properties(connector).ok()?;
        properties.iter().find_map(|(handle, value)| {
            let info = self.drm.get_property(*handle).ok()?;
            (info.name().to_bytes() == name.as_bytes()).then_some((info, *value))
        })
    }

    /// The number that the kernel has for this kind of colors, by its `name`.
    fn colorspace(&self, connector: connector::Handle, name: &str) -> Option<property::RawValue> {
        let (property::ValueType::Enum(all), _) = self.property(connector, COLORSPACE)? else {
            return None;
        };
        let (_, all) = all.values();
        let found = all
            .iter()
            .find(|it| it.name().to_bytes() == name.as_bytes());
        found.map(property::EnumValue::value)
    }

    /// Has the display at `connector` take what comes as HDR of this brightness, or as usual colors. smithay
    /// leaves that as it is. It counts at once for a display that shows something, so none does here.
    fn say_colors(&self, connector: connector::Handle, hdr: Option<Brightness>) -> Result<()> {
        if !self.can_have_hdr(connector) {
            // There is nothing to put back either.
            let is_fine = hdr.is_none() || pretended().is_some();
            return is_fine.then_some(()).context("the card has no HDR");
        }
        let blob = match hdr {
            Some(brightness) => {
                let blob = self.drm.create_property_blob(&metadata(brightness))?;
                property::RawValue::from(blob)
            }
            None => 0,
        };
        let done = self.commit_colors(connector, hdr.is_some(), blob);
        if blob != 0 {
            // The kernel keeps what is in use.
            let _ = self.drm.destroy_property_blob(blob);
        }
        done
    }

    fn commit_colors(
        &self,
        connector: connector::Handle,
        has_hdr: bool,
        blob: property::RawValue,
    ) -> Result<()> {
        let space = if has_hdr { "BT2020_RGB" } else { "Default" };
        let space = self.colorspace(connector, space);
        let space = space.context("the card does not know these colors")?;
        let mut wanted = vec![(METADATA, blob), (COLORSPACE, space)];
        // It is the most there may be, so nothing is lost if it stays.
        if has_hdr
            && let Some((property::ValueType::UnsignedRange(_, most), bits)) =
                self.property(connector, MOST_BITS)
            && bits < FINE
            && most >= FINE
        {
            wanted.push((MOST_BITS, FINE));
        }
        let mut request = AtomicModeReq::new();
        let mut is_other = false;
        for (name, value) in wanted {
            let (info, now) = self.named(connector, name).context("it is gone")?;
            is_other |= now != value;
            request.add_raw_property(connector.into(), info.handle(), value);
        }
        if is_other {
            let flags = AtomicCommitFlags::ALLOW_MODESET;
            self.drm.atomic_commit(flags, request)?;
        }
        Ok(())
    }

    /// Has the display show nothing, and take usual colors again.
    fn darken(&mut self) {
        if let Some(lit) = self.lit.take() {
            let (connector, had_hdr) = (lit.connector, lit.has_hdr);
            drop(lit);
            if had_hdr && let Err(error) = self.say_colors(connector, None) {
                tracing::warn!("the display may keep the wrong colors: {error:#}");
            }
        }
    }

    /// How bright the display that shows gets with HDR, if it has that.
    pub fn brightness(&self) -> Option<Brightness> {
        let lit = self.lit.as_ref();
        let lit = lit.filter(|_| self.is_on && !self.is_leaving)?;
        let mut connected = self.connected.iter();
        let connected = connected.find(|it| it.connector == lit.connector)?;
        connected.brightness
    }

    pub fn has_hdr(&self) -> bool {
        self.is_on && self.lit.as_ref().is_some_and(|lit| lit.has_hdr)
    }

    /// Has the display that shows have HDR, or not any more. It is dark for a moment. Returns whether it is so now.
    pub fn set_hdr(&mut self, on: bool) -> bool {
        if on == self.has_hdr() {
            return true;
        }
        let brightness = self.brightness();
        let Some(lit) = self.lit.take() else {
            return false;
        };
        let Lit {
            connector,
            surface,
            id,
            mode,
            of_kernel,
            ..
        } = lit;
        drop(surface);
        let mut has_hdr = on;
        let mut surface = self.light(connector, of_kernel, brightness.filter(|_| on));
        if on && let Err(error) = &surface {
            tracing::warn!(id, "it does not show HDR: {error:#}");
            has_hdr = false;
            surface = self.light(connector, of_kernel, None);
        }
        match surface {
            Ok(surface) => {
                self.lit = Some(Lit {
                    connector,
                    surface,
                    id,
                    mode,
                    of_kernel,
                    has_hdr,
                });
                has_hdr == on
            }
            Err(error) => {
                tracing::error!(id, "the display shows nothing any more: {error:#}");
                false
            }
        }
    }

    /// Has the display wait for frames from the next one on, or not any more.
    pub fn vary(&mut self, on: bool) {
        // Another surface is there once this console is on again.
        let lit = self.lit.as_ref().filter(|_| self.is_on);
        let Some(lit) = lit.filter(|lit| lit.surface.vrr_enabled() != on) else {
            return;
        };
        match lit.surface.use_vrr(on) {
            Ok(()) => tracing::info!(on, id = lit.id, "a variable refresh rate"),
            Err(error) => {
                tracing::warn!(on, id = lit.id, %error, "the refresh rate stays as it is")
            }
        }
    }

    pub fn varies(&self) -> bool {
        let lit = self.lit.as_ref();
        lit.is_some_and(|lit| lit.surface.vrr_enabled())
    }

    /// Has the display at `connector` show what is drawn from now on, which is `hdr` of this brightness or has
    /// the usual colors. It must not show anything yet.
    fn light(
        &mut self,
        connector: connector::Handle,
        mode: Mode,
        hdr: Option<Brightness>,
    ) -> Result<Surface> {
        // Also without HDR: a program that did not end well can have left it on.
        match self.say_colors(connector, hdr) {
            Err(error) if hdr.is_some() => return Err(error),
            Err(error) => tracing::warn!("the display may have the wrong colors: {error:#}"),
            Ok(()) => {}
        }
        let colors = hdr.map_or(&COLORS[..], |_| &FINE_COLORS);
        let crtc = self.crtc_for(connector)?;
        let surface = self.drm.create_surface(crtc, mode, &[connector])?;
        let flags = GbmBufferFlags::RENDERING | GbmBufferFlags::SCANOUT;
        let allocator = GbmAllocator::new(self.gbm.clone(), flags);
        let formats = self.renderer.egl_context().dmabuf_render_formats().clone();
        GbmBufferedSurface::new(surface, allocator, colors, formats)
            .map_err(|error| anyhow!("{error}"))
    }

    /// What of the card can drive the display at `connector`.
    fn crtc_for(&self, connector: connector::Handle) -> Result<crtc::Handle> {
        let resources = self.drm.resource_handles()?;
        let info = self.drm.get_connector(connector, false)?;
        for encoder in info.encoders() {
            let encoder = self.drm.get_encoder(*encoder)?;
            let fitting = resources.filter_crtcs(encoder.possible_crtcs());
            if let Some(crtc) = fitting.first() {
                return Ok(*crtc);
            }
        }
        bail!("the card cannot drive it")
    }

    /// Draws the `elements`, and has them shown next.
    pub fn show<E: RenderElement<GlesRenderer>>(
        &mut self,
        damage: &mut OutputDamageTracker,
        elements: &[E],
    ) -> Shown {
        if self.lit.is_none() || !self.is_on {
            return Shown::Nowhere(USUAL_TIME);
        }
        match self.queue(damage, elements) {
            Ok(states) => {
                self.has_failed = false;
                Shown::Yes(states)
            }
            // Such as while the console changes. It is drawn once more, as nothing else may come.
            Err(error) => {
                if !std::mem::replace(&mut self.has_failed, true) {
                    tracing::warn!(error, "a frame is lost");
                }
                // smithay does not find out before whether the card takes it, and no frame would show any more.
                self.vary(false);
                self.set_hdr(false);
                Shown::Nowhere(USUAL_TIME)
            }
        }
    }

    fn queue<E: RenderElement<GlesRenderer>>(
        &mut self,
        damage: &mut OutputDamageTracker,
        elements: &[E],
    ) -> Result<RenderElementStates, String> {
        let lit = self.lit.as_mut().ok_or("there is no display")?;
        let (mut memory, _) = lit
            .surface
            .next_buffer()
            .map_err(|error| error.to_string())?;
        let mut buffer = self
            .renderer
            .bind(&mut memory)
            .map_err(|error| error.to_string())?;
        let drawn = damage.render_output(&mut self.renderer, &mut buffer, 0, elements, BLACK);
        let drawn = drawn.map_err(|error: DamageError<_>| error.to_string())?;
        let queued = lit.surface.queue_buffer(Some(drawn.sync), None, ());
        queued.map_err(|error| error.to_string())?;
        Ok(drawn.states)
    }

    /// Takes in that the display shows what was drawn last.
    fn flipped(&mut self) {
        if let Some(lit) = &mut self.lit
            && let Err(error) = lit.surface.frame_submitted()
        {
            tracing::warn!(%error, "a frame is lost");
        }
    }

    /// Takes in whether this console is on. While it is not, nothing may be shown or heard.
    fn switch(&mut self, on: bool) {
        self.is_on = on;
        self.is_leaving = false;
        if !on {
            self.input.suspend();
            self.drm.pause();
            return;
        }
        if self.input.resume().is_err() {
            tracing::error!("there is no keyboard and no mouse any more");
        }
        if let Err(error) = self.drm.activate(true) {
            tracing::error!(%error, "the screen cannot be had again");
        }
        // What was on its way is gone.
        self.lit = None;
    }
}

impl Drop for Direct {
    fn drop(&mut self) {
        // What comes next, a console or a desktop, need not know of it.
        if self.is_on {
            self.darken();
        }
    }
}

fn shown_as(mode: Mode) -> DisplayMode {
    let (width, height) = mode.size();
    DisplayMode {
        width: width.into(),
        height: height.into(),
        refresh: OutputMode::from(mode).refresh.unsigned_abs(),
    }
}

/// Has a `device` be so, as far as it can. One that is no mouse can do nothing of it.
fn set_up(device: &mut InputDevice, style: MouseStyle) {
    let profile = match style.accelerates {
        true => AccelProfile::Adaptive,
        false => AccelProfile::Flat,
    };
    let mut done = Vec::new();
    if device.config_accel_is_available() {
        done.push(device.config_accel_set_profile(profile));
        done.push(device.config_accel_set_speed(style.speed));
    }
    if device.config_scroll_has_natural_scroll() {
        done.push(device.config_scroll_set_natural_scroll_enabled(style.natural));
    }
    if device.config_left_handed_is_available() {
        done.push(device.config_left_handed_set(style.left_handed));
    }
    if done.is_empty() {
        return;
    }
    let name = device.name();
    match done.into_iter().find_map(Result::err) {
        None => tracing::info!(%name, ?style, "a mouse"),
        Some(error) => tracing::warn!(%name, ?error, "a mouse stays as it is"),
    }
}

impl Screen {
    fn direct(&mut self) -> Option<&mut Direct> {
        match &mut self.backend {
            Backend::Direct(direct) => Some(direct),
            Backend::Window(_) => None,
        }
    }

    fn flipped(&mut self, about: Option<&DrmEventMetadata>) {
        if let Some(DrmEventTime::Monotonic(at)) = about.map(|about| about.time) {
            self.pace.seen(at);
        }
        if let Some(direct) = self.direct() {
            direct.flipped();
        }
        self.wanted();
    }

    fn switched(&mut self, on: bool) {
        tracing::info!(on, "the console");
        if let Some(direct) = self.direct() {
            direct.switch(on);
        }
        self.focus(on);
        if on {
            // Another display may be there now.
            self.look_again();
        }
        self.wanted();
    }

    /// Goes to another console, if `number` is the one of a key for that.
    pub(crate) fn go_to_console(&mut self, number: i32) {
        if let Some(direct) = self.direct() {
            direct.go_to(number);
        }
    }
}
