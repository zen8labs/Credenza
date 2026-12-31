//! `hub-input` — what the user presses, as the abstract vocabulary of `hub-traits`
//! (ADR-0033).
//!
//! An [`Input`] reads the gamepads itself, and is given the keys and what the mouse does by
//! the adapter, which knows the window. Only one [`Combo`] works at a time: a gamepad if
//! there is one, or else the keyboard and the mouse. The adapter calls [`Input::update`]
//! often, and the core then drains what came of it all.

#![forbid(unsafe_code)]

mod assign;
mod capture;
mod combo;
mod digital;
mod guess;
mod hear;
mod keyboard;
mod pads;
mod repeat;
#[cfg(target_os = "linux")]
mod shortcut;
#[cfg(not(target_os = "linux"))]
#[path = "no_shortcut.rs"]
mod shortcut;
mod stick;
mod twice;
mod wheel;

use std::collections::{BTreeMap, VecDeque};
use std::time::Instant;

use hub_traits::{Gamepad, Pressed, Target};
// For programs that need no more of hub-traits than what comes out of here.
pub use hub_traits::{Control, InputSource, Key, NavInput, Way};
use sdl3::joystick::{Joystick, JoystickId};

use assign::{Assignment, Step};
pub use capture::Capture;
pub use combo::Combo;
use hear::Hearing;

use pads::Pads;
use repeat::{Repeater, repeats};
pub use shortcut::Shortcut;
use twice::Twice;
use wheel::Wheel;

/// What came of a [`Shortcut`].
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum ShortcutHeard {
    /// The desktop hears it from now on.
    Allowed,
    /// The desktop or the user does not want that, or cannot. Nothing comes after that.
    Refused(String),
    Pressed,
}

/// What the user said the buttons of a gamepad are.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Assigned {
    /// The GUID of its model.
    pub guid: String,
    /// Where they are, as SDL writes it.
    pub mapping: String,
}

/// A gamepad whose buttons are being asked for.
struct Asking {
    joystick: Joystick,
    assignment: Assignment,
}

/// Everything the user can press.
pub struct Input {
    /// `None` when gamepads cannot be read, or are not to be.
    pads: Option<Pads>,
    /// The mappings of gamepads that the user assigned, by GUID.
    assigned: BTreeMap<String, String>,
    /// Set while buttons are being assigned, when nothing else works.
    asking: Option<Asking>,
    /// Set while the next press is asked for, when nothing else works.
    hearing: Option<Hearing>,
    /// What was heard last, until somebody takes it.
    heard: Option<Pressed>,
    /// What was assigned last, until somebody takes it.
    answer: Option<Assigned>,
    /// The combo to use whatever is connected.
    forced: Option<Combo>,
    repeater: Repeater,
    wheel: Wheel,
    queue: VecDeque<NavInput>,
    /// Whether another program has the devices, and only what is asked of the screen counts.
    away: bool,
    captures: VecDeque<Capture>,
    /// Select with Start, which is to be pressed twice.
    leaving: Twice,
    /// Whether it was, until somebody takes it.
    left: bool,
}

impl Input {
    /// Reads the devices, from the thread this is called on. There can be one of these at a
    /// time. Without gamepads, which the log then says why, the rest still works.
    ///
    /// The combo is the `forced` one, if any. `assigned` is what the user said about gamepads
    /// before.
    pub fn open(forced: Option<Combo>, assigned: impl IntoIterator<Item = Assigned>) -> Self {
        let mut input = Self::scripted(forced);
        let assigned = assigned.into_iter();
        input.assigned = assigned.map(|new| (new.guid, new.mapping)).collect();
        if forced != Some(Combo::KeyboardMouse) {
            input.open_pads();
        }
        input
    }

    /// Leaves the devices to another program. The gamepads are read as well, but nothing comes
    /// of them other than [`captures`](Self::take_capture) and that it is to be
    /// [`left`](Self::take_left), and the program notices nothing.
    pub fn away(assigned: impl IntoIterator<Item = Assigned>) -> Self {
        let mut input = Self::scripted(None);
        input.away = true;
        let assigned = assigned.into_iter();
        input.assigned = assigned.map(|new| (new.guid, new.mapping)).collect();
        input.open_pads();
        input
    }

    /// Reads the gamepads anew, with what is assigned now.
    fn open_pads(&mut self) {
        // There can only be one of these, and what SDL knows about gamepads goes with it.
        self.pads = None;
        let pads = Pads::open(&self.assigned, self.away);
        self.pads = pads
            .inspect_err(|error| tracing::warn!(%error, "no gamepads"))
            .ok();
    }

    /// Reads no gamepads, so that one lying around changes nothing: for use without a person.
    pub fn scripted(combo: Option<Combo>) -> Self {
        Self {
            pads: None,
            assigned: BTreeMap::new(),
            asking: None,
            hearing: None,
            heard: None,
            answer: None,
            forced: combo,
            repeater: Repeater::default(),
            wheel: Wheel::default(),
            queue: VecDeque::new(),
            away: false,
            captures: VecDeque::new(),
            leaving: Twice::default(),
            left: false,
        }
    }

    /// Uses `combo` from now on, whatever is connected.
    pub fn force(&mut self, combo: Combo) {
        self.forced = Some(combo);
    }

    /// Where the buttons of the connected gamepads are, as SDL writes it, for a program that
    /// knows less of them: assigned, from the database, or guessed.
    pub fn mappings(&self) -> Vec<String> {
        self.pads.iter().flat_map(Pads::mappings).collect()
    }

    /// The same for a program that may not notice when a stick is let go. One that is as good
    /// as a D-pad is a D-pad in these.
    pub fn mappings_with_dpads(&self) -> Vec<String> {
        let pads = self.pads.iter();
        pads.flat_map(Pads::mappings_with_dpads).collect()
    }

    /// The combo that works now.
    pub fn active(&self) -> Combo {
        let any_gamepad = !self.away && self.pads.as_ref().is_some_and(Pads::any);
        combo::choose(self.forced, any_gamepad)
    }

    /// Queues what was pressed on gamepads since the last time, and what is held long enough
    /// to repeat. Returns whether that was anything.
    pub fn update(&mut self, now: Instant) -> bool {
        let held = self
            .pads
            .as_mut()
            .map(|pads| (pads.pressed(), pads.held().next()));
        if let Some(pads) = &mut self.pads {
            let captures = pads.take_captures();
            for _ in 0..pads.take_leaving() {
                self.left |= self.away && self.leaving.press(now);
            }
            if self.hearing.is_some() || self.asking.is_some() {
                pads.spend_select();
            } else {
                self.captures.extend(captures);
            }
        }
        if self.away {
            return false;
        }
        if let Some(hearing) = &mut self.hearing {
            let held = held.and_then(|(_, held)| held);
            if hearing.look(held, now) {
                self.heard = hearing.heard();
                self.hearing = None;
            }
            return false;
        }
        if self.asking.is_some() {
            self.ask(now);
            return false;
        }
        let (Some(pads), Some((mut pressed, _))) = (&self.pads, held) else {
            return false;
        };
        for nav in pressed.iter().filter(|nav| repeats(**nav)) {
            self.repeater.press(*nav, now);
        }
        pressed.extend(self.repeater.poll(now, |nav| pads.is_held(nav)));
        let any = !pressed.is_empty();
        self.queue.extend(pressed);
        any
    }

    /// Leaves the devices to the program that has them again, or takes them while it is held. Only
    /// for one that began with [`away`](Self::away), whose gamepads stay open.
    pub fn set_away(&mut self, away: bool) {
        if away == self.away {
            return;
        }
        self.away = away;
        // What is held by then was not meant for this.
        self.queue.clear();
        self.repeater = Repeater::default();
    }

    /// Whether the button in the middle of a gamepad was pressed.
    pub fn take_guide(&mut self) -> bool {
        self.pads.as_mut().is_some_and(Pads::take_guide)
    }

    /// Everything that is held on the gamepads, whatever that means here.
    pub fn all_held(&self) -> Vec<Control> {
        self.pads.iter().flat_map(Pads::held).collect()
    }

    /// Whether the devices are left to another program; see [`away`](Self::away).
    pub fn is_away(&self) -> bool {
        self.away
    }

    /// The next thing that was asked for of the screen.
    pub fn take_capture(&mut self) -> Option<Capture> {
        self.captures.pop_front()
    }

    /// Asks for this of the screen, as a gamepad would.
    pub fn push_capture(&mut self, capture: Capture) {
        self.captures.push_back(capture);
    }

    /// Whether the program that has the devices is to be left: Select and Start were pressed twice.
    pub fn take_left(&mut self) -> bool {
        std::mem::take(&mut self.left)
    }

    /// The direction or trigger that is held on a gamepad, for what moves as long as that is so.
    pub fn held(&self) -> Option<NavInput> {
        let pads = self.pads.as_ref().filter(|_| !self.away)?;
        self.repeater.last().filter(|nav| pads.is_held(*nav))
    }

    /// What is held on the gamepads while a player has them, only to show it.
    pub fn held_by_player(&self) -> Vec<Control> {
        let pads = self.pads.iter().filter(|_| self.away);
        pads.flat_map(Pads::held).collect()
    }

    /// Queues what `key` does, if the keyboard is in use. A key the system repeats while it
    /// is held, as `repeated` says, only counts where a gamepad would repeat too. Returns
    /// whether that was anything.
    pub fn key(&mut self, key: Key, repeated: bool) -> bool {
        // The one key that works beside a gamepad: its buttons may be all wrong.
        if key == Key::Escape && (self.asking.take().is_some() || self.hearing.take().is_some()) {
            return false;
        }
        if let Some(hearing) = &mut self.hearing {
            if !repeated {
                hearing.key(key);
                self.heard = hearing.heard();
                self.hearing = None;
            }
            return false;
        }
        self.take(Self::nav_of(key, repeated))
    }

    /// What `key` does where the keyboard is in use, for a window that takes it beside a gamepad.
    pub fn nav_of(key: Key, repeated: bool) -> Option<NavInput> {
        keyboard::map(key).filter(|nav| !repeated || repeats(*nav))
    }

    /// Queues that `target` was clicked, if the mouse is in use. Returns whether it is.
    pub fn click(&mut self, target: Target) -> bool {
        self.take([NavInput::Pick(target)])
    }

    /// Queues that the mouse asked to go back, if it is in use. Returns whether it is.
    pub fn click_back(&mut self) -> bool {
        self.take([NavInput::Back])
    }

    /// Queues what turning the wheel by so many pixels does, if the mouse is in use.
    /// Returns whether that was anything.
    pub fn turn_wheel(&mut self, x: f32, y: f32) -> bool {
        let steps = self.wheel.turn(x, y);
        self.take(steps)
    }

    /// Queues what the keyboard or the mouse did, if they are in use.
    fn take(&mut self, done: impl IntoIterator<Item = NavInput>) -> bool {
        let is_asking = self.asking.is_some() || self.hearing.is_some();
        if is_asking || self.active() != Combo::KeyboardMouse {
            return false;
        }
        let before = self.queue.len();
        self.queue.extend(done);
        self.queue.len() > before
    }

    /// The gamepads that are connected, and joysticks that may be some.
    pub fn gamepads(&self) -> Vec<Gamepad> {
        let connected = self.pads.iter().flat_map(Pads::connected);
        let gamepads = connected.map(|(id, name, guid, usable)| Gamepad {
            id: id.raw(),
            name: name.into(),
            usable,
            assigned: self.assigned.contains_key(&guid),
            battery: self.pads.as_ref().and_then(|pads| pads.battery(id)),
            model: guid,
        });
        gamepads.collect()
    }

    /// Whether [`gamepads`](Self::gamepads) changed since the last time.
    pub fn take_changed(&mut self) -> bool {
        self.pads.as_mut().is_some_and(Pads::take_changed)
    }

    /// Asks for the buttons of the gamepad with this id, from the next update on. Until that
    /// is over, nothing else works but Escape, which ends it and changes nothing.
    pub fn assign(&mut self, id: u32, now: Instant) {
        let Some(pads) = &self.pads else { return };
        match pads.joystick(JoystickId::new(id)) {
            Ok(joystick) => {
                let assignment = Assignment::new(&pads::raw(&joystick), now);
                self.asking = Some(Asking {
                    joystick,
                    assignment,
                });
            }
            Err(error) => tracing::warn!(id, %error, "cannot assign the buttons of a gamepad"),
        }
    }

    /// While buttons are asked for, whether each of [`Control::ASKED`](hub_traits::Control::ASKED)
    /// so far is on the gamepad. It is the turn of the one after them.
    pub fn assigning(&self) -> Option<Vec<bool>> {
        let asking = self.asking.as_ref()?;
        Some(asking.assignment.given())
    }

    /// What was assigned since the last time, which works already but is to be kept.
    pub fn take_assigned(&mut self) -> Option<Assigned> {
        self.answer.take()
    }

    /// Forgets what the user assigned for the gamepad with this id, and returns the GUID of
    /// its model.
    pub fn reset(&mut self, id: u32) -> Option<String> {
        let mut connected = self.pads.iter().flat_map(Pads::connected);
        let guid = connected.find_map(|(of, _, guid, _)| (of.raw() == id).then_some(guid));
        drop(connected);
        let guid = guid?;
        self.assigned.remove(&guid)?;
        self.open_pads();
        Some(guid)
    }

    /// Takes the next press on any device for a button of a console, from the next update on. It
    /// does nothing in Hub, and neither does anything else until then. Escape ends it, and so does
    /// waiting.
    pub fn hear(&mut self, now: Instant) {
        self.hearing = Some(Hearing::new(now));
    }

    /// Whether that goes on.
    pub fn is_hearing(&self) -> bool {
        self.hearing.is_some()
    }

    /// What was heard since the last time.
    pub fn take_heard(&mut self) -> Option<Pressed> {
        self.heard.take()
    }

    /// Goes on asking for buttons.
    fn ask(&mut self, now: Instant) {
        let Some(Asking {
            joystick,
            assignment,
        }) = &mut self.asking
        else {
            return;
        };
        let step = if joystick.connected() {
            assignment.look(&pads::raw(joystick), now)
        } else {
            Step::GivenUp
        };
        let layout = match step {
            Step::Waiting => return,
            Step::GivenUp => None,
            Step::Done(layout) => Some(layout),
        };
        let guid = joystick.guid().string();
        let new = layout.map(|layout| Assigned {
            mapping: pads::mapping(&guid, &joystick.name(), &layout),
            guid,
        });
        self.asking = None;
        if let Some(new) = new {
            tracing::info!(mapping = new.mapping, "buttons assigned");
            let Assigned { guid, mapping } = new.clone();
            self.assigned.insert(guid, mapping);
            self.answer = Some(new);
            self.open_pads();
        }
    }

    /// Queues `nav`, wherever it comes from.
    pub fn push(&mut self, nav: NavInput) {
        self.queue.push_back(nav);
    }
}

impl InputSource for Input {
    fn poll(&mut self) -> Option<NavInput> {
        self.queue.pop_front()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_and_the_mouse_work_only_without_a_gamepad() {
        let mut input = Input::scripted(None);
        assert!(input.key(Key::Enter, false));
        assert!(!input.key(Key::Char('q'), false));
        input.force(Combo::Gamepad);
        assert!(!input.key(Key::Enter, false));
        assert!(!input.click(Target::Tab(1)) && !input.click_back());
        assert!(!input.turn_wheel(0.0, 60.0));
        assert_eq!(input.poll(), Some(NavInput::Confirm));
        assert_eq!(input.poll(), None);
    }

    #[test]
    fn what_was_pressed_before_is_forgotten_when_the_devices_change_hands() {
        let mut input = Input::scripted(Some(Combo::KeyboardMouse));
        input.key(Key::Enter, false);
        input.set_away(false);
        assert_eq!(input.poll(), Some(NavInput::Confirm));
        input.key(Key::Enter, false);
        input.set_away(true);
        input.set_away(false);
        assert_eq!(input.poll(), None);
        // A window can take keys all the same.
        assert_eq!(Input::nav_of(Key::Escape, false), Some(NavInput::Back));
    }

    #[test]
    fn a_held_key_repeats_only_directions() {
        let mut input = Input::scripted(None);
        assert!(input.key(Key::Down, true));
        assert!(!input.key(Key::Enter, true));
        assert!(!input.key(Key::Escape, true));
    }

    #[test]
    fn a_key_that_is_heard_does_nothing_else() {
        let now = Instant::now();
        let mut input = Input::scripted(None);
        input.hear(now);
        // The one that led here is still down.
        assert!(!input.key(Key::Enter, true) && input.is_hearing());
        assert!(!input.click(Target::Tab(1)));
        assert!(!input.key(Key::Down, false) && !input.is_hearing());
        assert_eq!(input.take_heard(), Some(Pressed::Key(Key::Down)));
        assert_eq!((input.take_heard(), input.poll()), (None, None));

        input.hear(now);
        input.key(Key::Escape, false);
        assert_eq!((input.is_hearing(), input.take_heard()), (false, None));

        // Nobody has to press anything.
        input.hear(now);
        input.update(now + hear::GIVE_UP_AFTER);
        assert_eq!((input.is_hearing(), input.take_heard()), (false, None));
    }
}
