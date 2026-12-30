//! The keyboard and the mouse, passed on to what is in front.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use calloop::timer::{TimeoutAction, Timer};
use hub_pipe::compositor::{Layer, Said};
use smithay::backend::input::{
    AbsolutePositionEvent, Axis, ButtonState, Event, InputBackend, InputEvent, KeyState,
    KeyboardKeyEvent, PointerAxisEvent, PointerButtonEvent, PointerMotionEvent,
};
use smithay::desktop::utils::under_from_surface_tree;
use smithay::desktop::{PopupManager, WindowSurfaceType};
use smithay::input::keyboard::{
    FilterResult, Keycode, Keysym, KeysymHandle, ModifiersState, XkbConfig,
};
use smithay::input::pointer::{
    AxisFrame, ButtonEvent, CursorImageAttributes, CursorImageStatus, MotionEvent,
    RelativeMotionEvent,
};
use smithay::reexports::wayland_server::Resource;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::{Logical, Point, SERIAL_COUNTER};
use smithay::wayland::compositor::with_states;
use smithay::wayland::shell::xdg::ToplevelSurface;

use crate::mouse::Moved;
use crate::region::Fitted;
use crate::screen::{Screen, frame_of};

/// How long the pointer shows after it was moved last.
const POINTER_FOR: Duration = Duration::from_secs(2);
/// What a wheel scrolls by with each click, in pixels.
const CLICK: f64 = 15.0;

/// How the pointer looks, and where it is.
pub struct Pointer {
    /// What the player wants it to be.
    pub image: CursorImageStatus,
    /// Until when it shows, if it does.
    pub until: Option<Instant>,
    /// Where on the screen it was last.
    pub place: Point<f64, Logical>,
    /// How the window that it is on is drawn. What the player hears of it is said in the pixels of
    /// that.
    pub at: Fitted,
}

impl Default for Pointer {
    fn default() -> Self {
        Self {
            image: CursorImageStatus::default_named(),
            until: None,
            place: Point::default(),
            at: Fitted {
                origin: Point::default(),
                scale: 1.0,
            },
        }
    }
}

impl Pointer {
    /// Where an arrow is to be drawn, if the pointer shows and has no picture of its own.
    pub fn arrow_at(&self) -> Option<Point<f64, Logical>> {
        let is_named = matches!(self.image, CursorImageStatus::Named(_));
        (self.until.is_some() && is_named).then_some(self.place)
    }

    /// What is to be drawn for it and where, if that is not up to the desktop.
    pub fn drawn(&self) -> Option<(WlSurface, Fitted)> {
        let (Some(_), CursorImageStatus::Surface(surface)) = (self.until, &self.image) else {
            return None;
        };
        if !surface.is_alive() {
            return None;
        }
        let hotspot = with_states(surface, |states| {
            let attributes = states.data_map.get::<Mutex<CursorImageAttributes>>()?;
            Some(attributes.lock().ok()?.hotspot)
        });
        let hotspot = hotspot.unwrap_or_default().to_f64();
        let scale = self.at.scale;
        let origin = self.place - hotspot.upscale(scale);
        Some((surface.clone(), Fitted { origin, scale }))
    }
}

/// The console that `key` goes to, which is Ctrl+Alt+F1 and so on.
fn console_of(key: Keysym) -> Option<i32> {
    let first = Keysym::XF86_Switch_VT_1.raw();
    let last = Keysym::XF86_Switch_VT_12.raw();
    let number = (first..=last)
        .contains(&key.raw())
        .then(|| key.raw() - first + 1)?;
    i32::try_from(number).ok()
}

impl Screen {
    /// Passes on what the desktop says of the keyboard and the mouse.
    pub fn input<I: InputBackend>(&mut self, event: InputEvent<I>) {
        match event {
            InputEvent::Keyboard { event } => {
                self.press(event.key_code(), event.state(), event.time_msec());
            }
            InputEvent::PointerMotionAbsolute { event } => {
                let size = self.backend.size();
                let place = event.position_transformed((size.w, size.h).into());
                self.move_pointer(place, event.time_msec());
            }
            // Without a desktop, nobody else knows where the pointer is.
            InputEvent::PointerMotion { event } => {
                self.moved(Moved {
                    by: event.delta(),
                    plain: event.delta_unaccel(),
                    time: Duration::from_micros(event.time()),
                });
                let size = self.backend.size().to_f64();
                let place = self.pointer.place + event.delta();
                // The last row and column still belong to a window.
                let place = (
                    place.x.clamp(0.0, (size.w - 1.0).max(0.0)),
                    place.y.clamp(0.0, (size.h - 1.0).max(0.0)),
                );
                self.move_pointer(place.into(), event.time_msec());
            }
            InputEvent::PointerButton { event } => {
                if event.state() == ButtonState::Pressed {
                    self.close_beside();
                }
                if let Some(pointer) = self.seat.get_pointer() {
                    let event = ButtonEvent {
                        button: event.button_code(),
                        state: event.state(),
                        serial: SERIAL_COUNTER.next_serial(),
                        time: event.time_msec(),
                    };
                    pointer.button(self, &event);
                    pointer.frame(self);
                }
            }
            InputEvent::PointerAxis { event } => {
                let mut frame = AxisFrame::new(event.time_msec()).source(event.source());
                for axis in [Axis::Horizontal, Axis::Vertical] {
                    let clicks = event.amount_v120(axis);
                    let by_clicks = || clicks.map(|clicks| clicks * CLICK / 120.0);
                    let amount = event.amount(axis).or_else(by_clicks).unwrap_or(0.0);
                    let amount = amount * self.scroll;
                    if amount != 0.0 {
                        frame = frame.value(axis, amount);
                        if let Some(clicks) = clicks {
                            frame = frame.v120(axis, (clicks * self.scroll) as i32);
                        }
                    }
                }
                if let Some(pointer) = self.seat.get_pointer() {
                    pointer.axis(self, frame);
                    pointer.frame(self);
                }
            }
            _ => {}
        }
    }

    /// Closes what is over everything after a click beside it.
    fn close_beside(&self) {
        let over = self.of(Layer::Over);
        let is_beside = !over.is_empty()
            && self
                .under(self.pointer.place)
                .is_none_or(|(surface, ..)| self.layer_of(&surface) != Layer::Over);
        if is_beside {
            over.iter().for_each(ToplevelSurface::send_close);
        }
    }

    /// Has keys read by this layout and variant of it, and repeat after `delay` milliseconds, `rate`
    /// times a second.
    pub(crate) fn set_keyboard(&mut self, (layout, variant): (&str, &str), delay: u32, rate: u32) {
        let Some(keyboard) = self.seat.get_keyboard() else {
            return;
        };
        let config = XkbConfig {
            layout,
            variant,
            ..XkbConfig::default()
        };
        match keyboard.set_xkb_config(self, config) {
            Ok(()) => tracing::info!(layout, variant, delay, rate, "the keyboard"),
            // It stays as it is.
            Err(error) => tracing::warn!(%error, layout, variant, "there is no such layout"),
        }
        let of = |number| i32::try_from(number).unwrap_or(i32::MAX);
        keyboard.change_repeat_info(of(rate), of(delay));
    }

    /// Passes on a key, but for Shift+Tab, which is for Hub.
    fn press(&mut self, code: Keycode, state: KeyState, time: u32) {
        let Some(keyboard) = self.seat.get_keyboard() else {
            return;
        };
        let has_hub = self.has_overlay_key && self.pipe.is_some();
        let serial = SERIAL_COUNTER.next_serial();
        let filter = |screen: &mut Self, held: &ModifiersState, key: KeysymHandle<'_>| {
            let only_shift = held.shift && !(held.ctrl || held.alt || held.logo);
            let is_it = matches!(key.modified_sym(), Keysym::Tab | Keysym::ISO_Left_Tab);
            let console = console_of(key.modified_sym());
            match state {
                KeyState::Pressed if has_hub && only_shift && is_it => {
                    screen.taken_key = Some(code);
                    FilterResult::Intercept(true)
                }
                KeyState::Pressed if console.is_some() && !screen.backend.is_window() => {
                    screen.taken_key = Some(code);
                    screen.go_to_console(console.unwrap_or(1));
                    FilterResult::Intercept(false)
                }
                // The player has not heard that it was pressed either.
                KeyState::Released if screen.taken_key == Some(code) => {
                    screen.taken_key = None;
                    FilterResult::Intercept(false)
                }
                _ => FilterResult::Forward,
            }
        };
        if keyboard.input(self, code, state, serial, time, filter) == Some(true) {
            self.say(&Said::Overlay);
        }
    }

    fn move_pointer(&mut self, place: Point<f64, Logical>, time: u32) {
        let place = match &self.lock {
            // It is not where the desktop has it.
            Some(lock) if lock.is_total() => return,
            // The desktop only keeps it in the whole window.
            Some(_) => self.nearest_played(place),
            None => place,
        };
        self.put_pointer(place, time);
        let was_shown = self.pointer.until.is_some();
        self.pointer.until = Some(Instant::now() + POINTER_FOR);
        if !was_shown {
            self.show_pointer();
            self.hide_pointer_later();
        }
        let is_drawn = matches!(self.pointer.image, CursorImageStatus::Surface(_));
        if is_drawn || !self.backend.draws_pointer() {
            self.go_along();
        }
    }

    /// What is closest to `place` of the window that is played in.
    fn nearest_played(&self, place: Point<f64, Logical>) -> Point<f64, Logical> {
        let played = self.played();
        let mut shown = self.shown();
        let window = shown.find(|(window, _)| Some(*window) == played);
        let nearest = window.and_then(|(window, at)| Some(at.nearest(frame_of(window)?, place)));
        nearest.unwrap_or(place)
    }

    /// Says to the player that the pointer is at this `place` of the screen.
    pub(crate) fn put_pointer(&mut self, place: Point<f64, Logical>, time: u32) {
        let Some(pointer) = self.seat.get_pointer() else {
            return;
        };
        self.pointer.place = place;
        let place = self.through_glass(place);
        let under = self.under(place);
        // While a button is held, all belongs to the window where it was pressed.
        if let Some((.., at)) = &under
            && !pointer.is_grabbed()
        {
            self.pointer.at = *at;
        }
        let event = MotionEvent {
            location: self.pointer.at.within(place),
            serial: SERIAL_COUNTER.next_serial(),
            time,
        };
        let focus = under.map(|(surface, origin, _)| (surface, origin));
        pointer.motion(self, focus, &event);
        pointer.frame(self);
    }

    /// Says where the pointer is once more, if there is something else under it now.
    pub(crate) fn look_under_pointer(&mut self) {
        let Some(pointer) = self.seat.get_pointer() else {
            return;
        };
        if self.lock.is_some() || pointer.is_grabbed() {
            return;
        }
        let place = self.pointer.place;
        let under = self.under(self.through_glass(place));
        let is_same = match &under {
            Some((surface, _, at)) => {
                pointer.current_focus().as_ref() == Some(surface) && self.pointer.at == *at
            }
            None => pointer.current_focus().is_none(),
        };
        if !is_same {
            self.put_pointer(place, self.clock.now().as_millis());
        }
    }

    /// Passes on by how much the mouse moved.
    pub fn moved(&mut self, moved: Moved) {
        let Some(pointer) = self.seat.get_pointer() else {
            return;
        };
        // The desktop counts in larger pixels, and the player in its own.
        let scale = self.backend.scale() / self.pointer.at.scale;
        let event = RelativeMotionEvent {
            delta: moved.by.upscale(scale),
            delta_unaccel: moved.plain,
            utime: moved.time.as_micros() as u64,
        };
        pointer.relative_motion(self, None, &event);
        pointer.frame(self);
    }

    /// Where what is seen at `place` of the screen would be, if the player was not behind glass that bends.
    fn through_glass(&self, place: Point<f64, Logical>) -> Point<f64, Logical> {
        let front = self.shown().next();
        let window = front.filter(|(window, _)| self.filtered_window() == Some(*window));
        let seen = window.and_then(|(window, at)| {
            let look = self.look?;
            let area = at.area(look.picture(frame_of(window)?)).to_f64();
            Some(look.under(area, place))
        });
        seen.unwrap_or(place)
    }

    /// What is at `place`, where that begins in the pixels of its window, and how that is drawn.
    fn under(
        &self,
        place: Point<f64, Logical>,
    ) -> Option<(WlSurface, Point<f64, Logical>, Fitted)> {
        self.shown().find_map(|(window, at)| {
            let place = at.within(place);
            let find = |surface: &WlSurface, origin: Point<i32, Logical>| {
                under_from_surface_tree(surface, place, origin, WindowSurfaceType::ALL)
            };
            let mut popups = PopupManager::popups_for_surface(window);
            let popup = popups.find_map(|(popup, offset)| {
                find(popup.wl_surface(), offset - popup.geometry().loc)
            });
            let (surface, origin) = popup.or_else(|| find(window, Point::default()))?;
            Some((surface, origin.to_f64(), at))
        })
    }

    /// Hides the pointer once it was not moved for a while.
    fn hide_pointer_later(&mut self) {
        let timer = Timer::from_duration(POINTER_FOR);
        let inserted =
            self.events
                .insert_source(timer, |_, (), screen| match screen.pointer.until {
                    Some(until) if until > Instant::now() => TimeoutAction::ToInstant(until),
                    _ => {
                        screen.pointer.until = None;
                        screen.show_pointer();
                        screen.go_along();
                        TimeoutAction::Drop
                    }
                });
        if let Err(error) = inserted {
            tracing::warn!(%error, "there is no timer");
        }
    }

    /// Has the pointer of the desktop look as the player wants, if it shows.
    pub(crate) fn show_pointer(&mut self) {
        let icon = match (&self.pointer.image, self.pointer.until) {
            (CursorImageStatus::Named(icon), Some(_)) => Some(*icon),
            _ => None,
        };
        self.backend.set_pointer(icon);
    }

    /// Lets go of all keys: nobody says what happens to them while another window has the keyboard.
    pub(crate) fn let_go_of_keys(&mut self) {
        let Some(keyboard) = self.seat.get_keyboard() else {
            return;
        };
        let time = self.clock.now().as_millis();
        for code in keyboard.pressed_keys() {
            self.press(code, KeyState::Released, time);
        }
    }
}
