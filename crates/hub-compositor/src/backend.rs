//! What is drawn on, and where the keyboard and the mouse come from: a window of the desktop, or the
//! screen itself where there is no desktop (ADR-0092). Nothing else in here knows which it is.

use std::ffi::CStr;
use std::time::Duration;

use smithay::backend::egl::ffi::egl;
use smithay::backend::renderer::damage::{Error as DamageError, OutputDamageTracker};
use smithay::backend::renderer::element::{RenderElement, RenderElementStates};
use smithay::backend::renderer::gles::{GlesRenderer, ffi};
use smithay::backend::winit::WinitGraphicsBackend;
use smithay::input::pointer::CursorIcon;
use smithay::reexports::winit::dpi::PhysicalPosition;
use smithay::reexports::winit::window::{CursorGrabMode, Fullscreen, Window};
use smithay::utils::{Logical, Physical, Point, Size, Transform};

use hub_pipe::compositor::Display;

use crate::direct::Direct;
use crate::displays::{Looked, There, Wanted};
use crate::hdr::Brightness;

/// What Mesa calls itself where it draws by the processor.
const PROCESSORS: [&str; 2] = ["llvmpipe", "softpipe"];
const BLACK: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

pub enum Backend {
    Window(Box<InWindow>),
    Direct(Box<Direct>),
}

/// A window of the desktop.
pub struct InWindow {
    window: WinitGraphicsBackend<GlesRenderer>,
    /// Whether it fills a display.
    fills: bool,
    /// The displays of the desktop.
    displays: Vec<Display>,
    /// The id of the one that it is to fill, if that is not up to the desktop.
    wanted: Option<String>,
    /// Whether the driver leaves it to the desktop when the next frame is due.
    is_free: bool,
}

impl InWindow {
    /// Has the `window`, which `fills` a display or not.
    pub fn new(window: WinitGraphicsBackend<GlesRenderer>, fills: bool) -> Self {
        Self {
            window,
            fills,
            displays: Vec::new(),
            wanted: None,
            is_free: false,
        }
    }

    fn window(&self) -> &Window {
        self.window.window()
    }

    /// Takes in which `displays` there are.
    pub fn set_displays(&mut self, displays: Vec<Display>) {
        self.displays = displays;
    }

    /// Fills the display that is wanted, or any, or none.
    fn fill(&self) {
        let named = |wanted: &String| {
            let mut all = self.window().available_monitors();
            all.find(|monitor| monitor.name().as_ref() == Some(wanted))
        };
        let on = self.wanted.as_ref().and_then(named);
        let fills = self.fills.then_some(Fullscreen::Borderless(on));
        self.window().set_fullscreen(fills);
    }

    fn look(&mut self, wanted: &Wanted) -> Looked {
        let is_there = |id: &&String| self.displays.iter().any(|display| display.id == **id);
        let wanted = wanted.display.as_ref().filter(is_there).cloned();
        if wanted != self.wanted {
            // The desktop sees to it itself when one is gone.
            let is_gone = wanted.is_none();
            self.wanted = wanted;
            if !is_gone {
                self.fill();
            }
        }
        // That comes as a new size of the window.
        Looked::default()
    }
}

/// What became of a frame.
pub enum Shown {
    /// It is on its way, and somebody says when the next one is wanted.
    Yes(RenderElementStates),
    /// There is no screen now. The next one is wanted after this time.
    Nowhere(Duration),
}

/// How the pointer is kept.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Keep {
    /// Where it is.
    Still,
    /// Within the window.
    Inside,
}

/// How a mouse or a touchpad is, where there is no desktop to see to that.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct MouseStyle {
    /// From -1 to 1.
    pub speed: f64,
    /// Whether the pointer goes further when it is moved faster.
    pub accelerates: bool,
    /// Whether the content moves the way that the wheel is turned.
    pub natural: bool,
    pub left_handed: bool,
}

/// Has the driver not time the frames of the window that the `renderer` draws in now: the desktop
/// says when it wants one. NVIDIA's would have each wait for the one before to be seen, and GNOME
/// then sometimes shows neither, until something else has it draw (ADR-0110).
fn free(renderer: &GlesRenderer) {
    let display = renderer.egl_context().display().get_display_handle();
    // SAFETY: the display is there as long as the handle.
    #[allow(unsafe_code, reason = "EGL is only there in C")]
    let is_free = unsafe { egl::SwapInterval(display.handle, 0) } != egl::FALSE;
    if !is_free {
        tracing::warn!("the driver times the frames too");
    }
}

impl Backend {
    /// Has each mouse be so, if they are not up to the desktop.
    pub fn set_mouse(&mut self, style: MouseStyle) {
        if let Self::Direct(direct) = self {
            direct.set_mouse(style);
        }
    }

    pub fn renderer(&mut self) -> &mut GlesRenderer {
        match self {
            Self::Window(window) => window.window.renderer(),
            Self::Direct(direct) => direct.renderer(),
        }
    }

    /// Whether there is no graphics card that draws, so that the processor has to.
    pub fn draws_by_processor(&mut self) -> bool {
        // SAFETY: what OpenGL returns is a text that ends with a zero and stays, or nothing.
        #[allow(unsafe_code, reason = "OpenGL is only there in C")]
        let name = self.renderer().with_context(|gl| unsafe {
            let name = gl.GetString(ffi::RENDERER);
            (!name.is_null()).then(|| CStr::from_ptr(name.cast()).to_string_lossy().into_owned())
        });
        let name = name.ok().flatten().unwrap_or_default();
        tracing::info!(name, "what draws");
        PROCESSORS.iter().any(|processor| name.contains(processor))
    }

    pub fn size(&self) -> Size<i32, Physical> {
        match self {
            Self::Window(window) => window.window.window_size(),
            Self::Direct(direct) => direct.size(),
        }
    }

    /// How often it shows something new, in thousandths of a hertz.
    pub fn refresh(&self) -> Option<i32> {
        match self {
            Self::Window(window) => {
                let window = window.window();
                // It is on none before it shows.
                let monitor = window.current_monitor();
                let monitor = monitor.or_else(|| window.available_monitors().next());
                let refresh = monitor.and_then(|monitor| monitor.refresh_rate_millihertz());
                let refresh = refresh.and_then(|refresh| i32::try_from(refresh).ok());
                // Some have none to tell.
                refresh.filter(|refresh| *refresh > 0)
            }
            Self::Direct(direct) => direct.refresh(),
        }
    }

    /// What finds out which parts have to be drawn, for the size it has now.
    pub fn damage(&self) -> OutputDamageTracker {
        let turned = match self {
            // OpenGL counts from the bottom.
            Self::Window(_) => Transform::Flipped180,
            Self::Direct(_) => Transform::Normal,
        };
        OutputDamageTracker::new(self.size(), 1.0, turned)
    }

    /// Draws the `elements`, all of them each time: a game changes with every frame, and the
    /// desktop, which says when to go on, does so only after something new.
    pub fn show<E: RenderElement<GlesRenderer>>(
        &mut self,
        damage: &mut OutputDamageTracker,
        elements: &[E],
    ) -> Result<Shown, String> {
        let InWindow {
            window, is_free, ..
        } = match self {
            Self::Window(window) => &mut **window,
            Self::Direct(direct) => return Ok(direct.show(damage, elements)),
        };
        let states = {
            let (renderer, mut buffer) = window.bind().map_err(|error| error.to_string())?;
            let drawn = damage.render_output(renderer, &mut buffer, 0, elements, BLACK);
            drawn
                .map_err(|error: DamageError<_>| error.to_string())?
                .states
        };
        if !std::mem::replace(is_free, true) {
            free(window.renderer());
        }
        window.submit(None).map_err(|error| error.to_string())?;
        window.window().request_redraw();
        Ok(Shown::Yes(states))
    }

    /// Fills a display of the desktop, or not. Without one it always does.
    pub fn set_fullscreen(&mut self, on: bool) {
        if let Self::Window(window) = self {
            window.fills = on;
            window.fill();
        }
    }

    /// Shows on the display that this `wanted` means now.
    pub fn look(&mut self, wanted: &Wanted) -> Looked {
        match self {
            Self::Window(window) => window.look(wanted),
            Self::Direct(direct) => direct.look(wanted),
        }
    }

    /// The displays there are, and which one shows, and how, if that is known.
    pub fn displays(&self) -> There {
        match self {
            Self::Window(window) => There {
                all: window.displays.clone(),
                ..There::default()
            },
            Self::Direct(direct) => direct.displays(),
        }
    }

    /// Has the display wait for frames, or show them at its own rate. A desktop sees to that itself.
    pub fn vary(&mut self, on: bool) {
        if let Self::Direct(direct) = self {
            direct.vary(on);
        }
    }

    /// Whether the display waits for frames.
    pub fn varies(&self) -> bool {
        match self {
            Self::Window(_) => false,
            Self::Direct(direct) => direct.varies(),
        }
    }

    /// How bright the display that shows gets with HDR, if it has that. A desktop is not asked for it.
    pub fn brightness(&self) -> Option<Brightness> {
        match self {
            Self::Window(_) => None,
            Self::Direct(direct) => direct.brightness(),
        }
    }

    /// Whether the display has HDR now, so that all that is drawn has to be written so.
    pub fn has_hdr(&self) -> bool {
        match self {
            Self::Window(_) => false,
            Self::Direct(direct) => direct.has_hdr(),
        }
    }

    /// Has the display have HDR, or not. Returns whether it is so now.
    pub fn set_hdr(&mut self, on: bool) -> bool {
        match self {
            Self::Window(_) => !on,
            Self::Direct(direct) => direct.set_hdr(on),
        }
    }

    /// How much larger the desktop counts pixels.
    pub fn scale(&self) -> f64 {
        match self {
            Self::Window(window) => window.window.scale_factor(),
            Self::Direct(_) => 1.0,
        }
    }

    pub fn is_window(&self) -> bool {
        matches!(self, Self::Window(_))
    }

    /// Whether somebody else draws the pointers that have only a name.
    pub fn draws_pointer(&self) -> bool {
        self.is_window()
    }

    /// Has the pointer of the desktop look like this, or not show.
    pub fn set_pointer(&self, icon: Option<CursorIcon>) {
        let Self::Window(window) = self else { return };
        let window = window.window();
        if let Some(icon) = icon {
            window.set_cursor(icon);
        }
        window.set_cursor_visible(icon.is_some());
    }

    /// Has the desktop keep its pointer, or let it go. Without one there is nobody to ask.
    pub fn keep_pointer(&self, how: Option<Keep>) {
        let Self::Window(window) = self else { return };
        let grab = match how {
            Some(Keep::Still) => CursorGrabMode::Locked,
            Some(Keep::Inside) => CursorGrabMode::Confined,
            None => CursorGrabMode::None,
        };
        if let Err(error) = window.window().set_cursor_grab(grab) {
            tracing::debug!(%error, ?how, "the desktop does not do that with the pointer");
        }
    }

    /// Has the pointer of the desktop come out at this `place`.
    pub fn put_pointer(&self, place: Point<f64, Logical>) {
        let Self::Window(window) = self else { return };
        let place = PhysicalPosition::new(place.x, place.y);
        if let Err(error) = window.window().set_cursor_position(place) {
            tracing::debug!(%error, "the desktop does not move the pointer");
        }
    }
}
