//! Drawing what shows, whenever that changed and the desktop wants a new frame.

use std::collections::HashMap;
use std::ops::Range;
use std::time::{Duration, Instant};

use anyhow::Result;
use calloop::timer::{TimeoutAction, Timer};
use smithay::backend::renderer::element::memory::MemoryRenderBufferRenderElement;
use smithay::backend::renderer::element::render_elements;
use smithay::backend::renderer::element::surface::{
    WaylandSurfaceRenderElement, render_elements_from_surface_tree,
};
use smithay::backend::renderer::element::texture::TextureRenderElement;
use smithay::backend::renderer::element::utils::{CropRenderElement, RescaleRenderElement};
use smithay::backend::renderer::element::{Kind, RenderElementStates};
use smithay::backend::renderer::gles::element::TextureShaderElement;
use smithay::backend::renderer::gles::{GlesRenderer, GlesTexture};
use smithay::desktop::PopupManager;
use smithay::desktop::utils::{
    OutputPresentationFeedback, send_frames_surface_tree,
    surface_presentation_feedback_flags_from_states, take_presentation_feedback_surface_tree,
    with_surfaces_surface_tree,
};
use smithay::reexports::wayland_protocols::wp::presentation_time::server::wp_presentation_feedback;
use smithay::reexports::wayland_server::Resource;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::{Logical, Physical, Point, Rectangle, Scale};
use smithay::wayland::compositor::CompositorHandler;
use smithay::wayland::fifo::FifoBarrierCachedState;
use smithay::wayland::presentation::Refresh;

use hub_pipe::compositor::Layer;

use crate::backend::Shown;
use crate::color::{Encoding, encoding_of};
use crate::filter::Filters;
use crate::glow::Glow;
use crate::hdr::Hdr;
use crate::region::Fitted;
use crate::screen::{Screen, frame_of};

type Window = RescaleRenderElement<WaylandSurfaceRenderElement<GlesRenderer>>;

render_elements! {
    Element<=GlesRenderer>;
    Window=Window,
    Shader=TextureShaderElement,
    Whole=TextureRenderElement<GlesTexture>,
    Arrow=MemoryRenderBufferRenderElement<GlesRenderer>,
}

/// What there is to draw of a `surface` that begins at `origin`, and is `scale` times as large as it is.
fn elements_of(
    renderer: &mut GlesRenderer,
    surface: &WlSurface,
    origin: Point<f64, Logical>,
    scale: f64,
    kind: Kind,
) -> Vec<Window> {
    // A pixel is a pixel, but for the scale.
    let place = origin.to_i32_round().to_physical(1);
    let elements = surfaces_of(renderer, surface, place, kind);
    let scaled = |element| Window::from_element(element, place, scale);
    elements.into_iter().map(scaled).collect()
}

/// What there is to draw of a `surface` that begins at `place`, as large as it is.
fn surfaces_of(
    renderer: &mut GlesRenderer,
    surface: &WlSurface,
    place: Point<i32, Physical>,
    kind: Kind,
) -> Vec<WaylandSurfaceRenderElement<GlesRenderer>> {
    render_elements_from_surface_tree(renderer, surface, place, 1.0, 1.0, kind)
}

impl Screen {
    /// Takes in that the desktop wants another frame. Only now programs go on with theirs, so that
    /// these do not come just after one was drawn, and then wait for the next.
    pub fn wanted(&mut self) {
        self.is_wanted = true;
        // Nobody says when the window gets to another display, and after its size changed it is still on the one before.
        self.tell_mode();
        if self.catch_up.is_due(self.pace.waits()) {
            tracing::debug!("the player is to catch up");
            // It is answered with the next.
            return;
        }
        if let Some(states) = self.drawn.take() {
            self.answer(&states);
        }
        // Now that the programs go on, and what was drawn is ready to be read.
        let now = Duration::from(self.clock.now());
        self.captures.showed(self.backend.renderer(), now);
    }

    /// Draws what is there, if that changed and is wanted.
    pub fn draw(&mut self) {
        if !(self.is_due && self.is_wanted) {
            return;
        }
        self.is_due = false;
        if let Some(timer) = self.goes_along.take() {
            self.events.remove(timer);
        }
        let surfaces = self.surfaces();
        if surfaces.is_empty() || self.is_between() {
            // What was there stays. The window opens with the first frame of Hub.
            return;
        }
        let light = self.light();
        if light.is_some() {
            self.shine();
        }
        let size = self.backend.size();
        let draws_pointer = self.backend.draws_pointer();
        let has_hdr = self.backend.has_hdr();
        // Where the film is among them, if it is written as HDR.
        let mut film = None;
        let filtered = self.filtered_window().cloned();
        let mut filtered = filtered.and_then(|window| Some((self.filter(&window)?, window)));
        let renderer = self.backend.renderer();
        let mut elements: Vec<Element> = Vec::new();
        for (surface, at, kind) in &surfaces {
            if let Some((element, _)) = filtered.take_if(|(_, window)| window == surface) {
                elements.push(Element::Shader(element));
                continue;
            }
            let drawn = elements_of(renderer, surface, at.origin, at.scale, *kind);
            if film.is_none() && encoding_of(surface) == Encoding::Hdr {
                film = Some(elements.len()..elements.len() + drawn.len());
            }
            elements.extend(drawn.into_iter().map(Element::Window));
        }
        if let (Some(Some(glow)), Some(light)) = (&self.glow, light) {
            elements.push(Element::Shader(glow.element(renderer, size, light)));
        }
        if let Some(at) = self.pointer.arrow_at().filter(|_| !draws_pointer) {
            match self.arrow.element(renderer, at, size.h) {
                Ok(arrow) => {
                    elements.insert(0, Element::Arrow(arrow));
                    film = film.map(|film| film.start + 1..film.end + 1);
                }
                Err(error) => tracing::warn!(%error, "the pointer cannot be drawn"),
            }
        }
        let is_captured = self.captures.is_wanted();
        let mut usual = None;
        if has_hdr || film.is_some() {
            match self.mix(elements, film, is_captured) {
                Ok(mixed) => (elements, usual) = mixed,
                Err(error) => return tracing::error!("a frame is lost: {error:#}"),
            }
        }
        let shown = match self.backend.show(&mut self.damage, &elements) {
            Ok(shown) => shown,
            Err(error) => return tracing::error!(error, "a frame is lost"),
        };
        self.is_wanted = false;
        let states = match shown {
            Shown::Yes(states) => states,
            Shown::Nowhere(time) => {
                self.drawn = Some(RenderElementStates::default());
                return self.want_after(time);
            }
        };
        self.pace.drew(Instant::now());
        if is_captured {
            let elements = usual.as_ref().unwrap_or(&elements);
            self.captures.take(self.backend.renderer(), size, elements);
        }
        self.drawn = Some(states);
    }

    /// Has all of these `elements` be written as the display has it, though those at `film` are HDR and the others
    /// are not. Returns them, and what they are with usual colors, if they are not written so and that `is_captured`.
    fn mix(
        &mut self,
        mut elements: Vec<Element>,
        film: Option<Range<usize>>,
        is_captured: bool,
    ) -> Result<(Vec<Element>, Option<Vec<Element>>)> {
        let has_hdr = self.backend.has_hdr();
        let size = self.backend.size();
        let size = (size.w, size.h);
        let renderer = self.backend.renderer();
        let hdr = match &mut self.hdr {
            Some(hdr) => hdr,
            none => none.insert(Hdr::new(renderer)?),
        };
        // Without a film all is over nothing.
        let film = film.unwrap_or(elements.len()..elements.len());
        let behind = elements.split_off(film.end);
        let film = elements.split_off(film.start);
        let over = elements;
        let mut shown = Vec::new();
        if !has_hdr {
            shown.extend(over);
            shown.push(Element::Shader(hdr.soften(renderer, size, &film)?));
            shown.extend(behind);
            return Ok((shown, None));
        }
        // The frames of the film go to the display as they are, so nothing is done where nothing is.
        let (has_over, has_behind) = (!over.is_empty(), !behind.is_empty());
        if has_over {
            shown.push(Element::Shader(hdr.over(renderer, size, &over)?));
        }
        let mut usual = None;
        if is_captured {
            let film = (!film.is_empty()).then(|| hdr.soften(renderer, size, &film));
            usual = Some(film.transpose()?);
        }
        shown.extend(film);
        if has_behind {
            shown.push(Element::Whole(hdr.behind(renderer, size, &behind)?));
        }
        let Some(film) = usual else {
            return Ok((shown, None));
        };
        let [over, behind] = hdr.usual(renderer, size)?;
        let over = has_over.then_some(Element::Whole(over));
        let behind = has_behind.then_some(Element::Whole(behind));
        let usual = over.into_iter().chain(film.map(Element::Shader));
        Ok((shown, Some(usual.chain(behind).collect())))
    }

    /// Has programs go on after this `time`, as nobody else says when to.
    fn want_after(&mut self, time: Duration) {
        let timer = Timer::from_duration(time);
        let wanted = |_, (): &mut (), screen: &mut Self| {
            screen.wanted();
            // Something is to be drawn as soon as that can be seen.
            screen.is_due = true;
            TimeoutAction::Drop
        };
        if let Err(error) = self.events.insert_source(timer, wanted) {
            tracing::warn!(%error, "there is no timer");
        }
    }

    /// What there is to draw of this `window` as it is to look, or nothing if it is to be drawn as it is.
    fn filter(&mut self, window: &WlSurface) -> Option<TextureShaderElement> {
        let look = self.look?;
        let (_, at) = self.shown().find(|(shown, _)| *shown == window)?;
        let frame = look.picture(frame_of(window)?);
        let area = at.area(frame).to_physical(1);
        let renderer = self.backend.renderer();
        // It has another shape in the pixels of the console, which were not all square.
        let elements = |renderer: &mut GlesRenderer, (width, height): (i32, i32)| {
            let along = |to: i32, own: i32| f64::from(to) / f64::from(own.max(1));
            let scale = Scale::from((along(width, frame.size.w), along(height, frame.size.h)));
            // First without what is beside it. That would seldom end between two pixels of the console.
            let place = Point::default() - frame.loc.to_physical(1);
            let whole = Rectangle::from_size(frame.size.to_physical(1));
            surfaces_of(renderer, window, place, Kind::Unspecified)
                .into_iter()
                .filter_map(|element| CropRenderElement::from_element(element, 1.0, whole))
                .map(|element| RescaleRenderElement::from_element(element, (0, 0).into(), scale))
                .collect::<Vec<_>>()
        };
        let filters = match &mut self.filters {
            Some(filters) => Ok(filters),
            none => Filters::new(renderer).map(|filters| none.insert(filters)),
        };
        let shown = filters.and_then(|filters| filters.show(renderer, look, area, elements));
        shown.unwrap_or_else(|error| {
            tracing::warn!("there is no filter: {error:#}");
            // It would not be there for the next frame either.
            self.look = None;
            None
        })
    }

    /// Has the glow take in what the player shows now.
    fn shine(&mut self) {
        let Some(window) = self.played_window().cloned() else {
            return;
        };
        let Some(frame) = frame_of(&window) else {
            return;
        };
        let renderer = self.backend.renderer();
        let glow = self.glow.get_or_insert_with(|| {
            let glow = Glow::new(renderer);
            glow.inspect_err(|error| tracing::warn!("nothing glows: {error:#}"))
                .ok()
        });
        let Some(glow) = glow else { return };
        let size = Glow::size();
        let whole = Rectangle::from_size((size.w, size.h).into());
        let at = Fitted::covering(frame, whole);
        let elements = elements_of(renderer, &window, at.origin, at.scale, Kind::Unspecified);
        let taken = if encoding_of(&window) == Encoding::Hdr {
            let hdr = match &mut self.hdr {
                Some(hdr) => Ok(hdr),
                none => Hdr::new(renderer).map(|hdr| none.insert(hdr)),
            };
            let usual = hdr.and_then(|hdr| hdr.soften_small(renderer, (size.w, size.h), &elements));
            usual.and_then(|usual| glow.take(renderer, &[usual]))
        } else {
            glow.take(renderer, &elements)
        };
        if let Err(error) = taken {
            tracing::warn!("nothing glows: {error:#}");
        }
    }

    /// All that shows, from the front to the back, and where.
    fn surfaces(&self) -> Vec<(WlSurface, Fitted, Kind)> {
        let mut surfaces = Vec::new();
        if let Some((surface, at)) = self.pointer.drawn() {
            surfaces.push((surface, at, Kind::Cursor));
        }
        for (window, at) in self.shown() {
            for (popup, offset) in PopupManager::popups_for_surface(window) {
                let place = (offset - popup.geometry().loc).to_f64();
                let origin = at.on_screen(place);
                let at = Fitted { origin, ..at };
                surfaces.push((popup.wl_surface().clone(), at, Kind::Unspecified));
            }
            surfaces.push((window.clone(), at, Kind::Unspecified));
        }
        surfaces
    }

    /// Lets programs go on with their next frames, after one was drawn with these `states`.
    fn answer(&mut self, states: &RenderElementStates) {
        let now = self.clock.now();
        let output = self.output.clone();
        let mut feedback = OutputPresentationFeedback::new(&output);
        let mut waiting = HashMap::new();
        let mut surfaces: Vec<_> = self.surfaces().into_iter().map(|(it, ..)| it).collect();
        // It is told what to show before that is seen.
        for window in self.of(Layer::Around) {
            if !surfaces.contains(window.wl_surface()) {
                surfaces.push(window.wl_surface().clone());
            }
        }
        for surface in surfaces {
            let on_it = |_: &WlSurface, _: &_| Some(output.clone());
            // All of them, whether they were seen or not: some do nothing until they are answered.
            send_frames_surface_tree(&surface, &output, now, Some(Duration::ZERO), on_it);
            with_surfaces_surface_tree(&surface, |surface, data| {
                let mut state = data.cached_state.get::<FifoBarrierCachedState>();
                if let Some(barrier) = state.current().barrier.take() {
                    barrier.signal();
                    waiting.extend(surface.client().map(|client| (client.id(), client)));
                }
            });
            take_presentation_feedback_surface_tree(
                &surface,
                &mut feedback,
                on_it,
                |surface, _| surface_presentation_feedback_flags_from_states(surface, states),
            );
        }
        let refresh = match self.backend.varies() {
            true => Refresh::variable(self.frame_time()),
            false => Refresh::fixed(self.frame_time()),
        };
        feedback.presented(now, refresh, 0, wp_presentation_feedback::Kind::empty());
        let display = self.display();
        for client in waiting.into_values() {
            self.client_compositor_state(&client)
                .blocker_cleared(self, &display);
        }
    }
}
