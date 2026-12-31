//! The one [`Input`] of the application, shared by those who fill it — the callbacks of
//! the window and a timer — and the core, which drains it on each tick.

use std::cell::{Cell, RefCell, RefMut};
use std::rc::Rc;
use std::time::{Duration, Instant};

use anyhow::{Result, anyhow};
use hub_core::{ContentKind, GamepadStyle};
use hub_display::window::render::set;
use hub_display::window::screen::Screen;
use hub_input::{Assigned, Capture, Combo, Input, Key};
use hub_traits::{Control, InputSource, NavInput, Target};
use slint_interpreter::{ComponentInstance, Value};

/// The variable that tells SDL where the buttons of gamepads are.
const MAPPINGS_VARIABLE: &str = "SDL_GAMECONTROLLERCONFIG";

/// The devices, and when somebody used one last.
///
/// All on the event-loop thread, so `Rc` and `RefCell` are enough.
#[derive(Clone)]
pub struct SharedInput(Rc<RefCell<Input>>, Rc<Cell<Instant>>);

impl SharedInput {
    /// Only the keyboard, for now.
    pub fn new() -> Self {
        let input = RefCell::new(Input::scripted(None));
        Self(Rc::new(input), Rc::new(Cell::new(Instant::now())))
    }

    /// Takes in that somebody is there.
    pub fn note_use(&self) {
        self.1.set(Instant::now());
    }

    /// For how long nobody pressed anything in Hub. While a player had the devices does not count.
    pub fn unused_for(&self) -> Duration {
        self.1.get().elapsed()
    }

    /// Reads the devices of the user from now on, or the one that `HUB_DESKTOP_INPUT` names,
    /// `keyboard` or `gamepad`. With a script to play instead (see
    /// [`trial`](crate::trial)), no gamepad is read.
    ///
    /// `mappings` has where the buttons of gamepads are that the user assigned, each after the
    /// model. This can take a few tenths of a second: some gamepads are slow to open.
    pub fn connect(&self, mappings: Vec<(String, String)>) {
        let forced = forced();
        if has_script() {
            self.0.replace(Input::scripted(forced));
        } else {
            self.read_devices(forced, mappings);
        }
    }

    /// Leaves the gamepads to a player, until [`connect`](Self::connect), with `mappings` as
    /// there. Only what is asked of the screen counts on them. The keyboard and the mouse go on,
    /// for the window they are used in.
    pub fn release(&self, mappings: Vec<(String, String)>) {
        self.let_go();
        if !has_script() && forced() != Some(Combo::KeyboardMouse) {
            let away = Input::away(assigned(mappings));
            self.0.replace(away);
        }
    }

    /// Reads the devices of the user, script or not.
    pub fn read_devices(&self, forced: Option<Combo>, mappings: Vec<(String, String)>) {
        self.let_go();
        self.note_use();
        let input = Input::open(forced, assigned(mappings));
        self.0.replace(input);
    }

    /// Closes the gamepads: they can only be opened once at a time.
    fn let_go(&self) {
        self.0.replace(Input::scripted(None));
    }

    /// To be let go of before the next tick, which drains it.
    pub fn borrow_mut(&self) -> RefMut<'_, Input> {
        self.0.borrow_mut()
    }

    /// Where the buttons of gamepads are, as SDL writes it, for a player of `kind` that only has
    /// what SDL knows by itself, which is less than Hub: what the user `assigned`, each after the
    /// model, and what counts here for what is connected.
    pub fn mappings_for_player(
        &self,
        kind: ContentKind,
        assigned: Vec<(String, String)>,
    ) -> Vec<String> {
        // This takes the place of Hub's own variable, which counts most in Hub too.
        let outside = std::env::var(MAPPINGS_VARIABLE).ok();
        let assigned = assigned.into_iter().map(|(_, mapping)| mapping);
        let input = self.0.borrow();
        let connected = match kind {
            // mpv would go on seeking when the D-pad of many clones is let go.
            ContentKind::Video => input.mappings_with_dpads(),
            _ => input.mappings(),
        };
        // The last one about a gamepad counts. Those of the connected ones go by that variable.
        assigned.chain(outside).chain(connected).collect()
    }

    /// The largest dead zone that `style` has for a gamepad that is connected.
    pub fn dead_zone(&self, style: &GamepadStyle) -> u32 {
        let gamepads = self.0.borrow().gamepads().into_iter();
        let zones = gamepads.map(|gamepad| style.dead_zone(&gamepad.model));
        zones.max().unwrap_or(0)
    }

    /// The names of the gamepads that are connected and can be used, in order.
    pub fn names(&self) -> Vec<String> {
        let gamepads = self.0.borrow().gamepads().into_iter();
        let usable = gamepads.filter(|gamepad| gamepad.usable);
        usable.map(|gamepad| gamepad.name).collect()
    }

    pub fn active(&self) -> Combo {
        self.0.borrow().active()
    }

    /// Takes what gamepads did, and returns whether that was anything.
    pub fn update(&self) -> bool {
        let mut input = self.borrow_mut();
        let any = input.update(Instant::now());
        // Being asked for a button is something too. What is only held is not: a gamepad may be stuck.
        if any || input.is_hearing() || input.assigning().is_some() {
            self.note_use();
        }
        any
    }

    /// The next picture or video of the screen that was asked for, whoever has the devices.
    pub fn take_capture(&self) -> Option<Capture> {
        self.looked().take_capture()
    }

    /// Whether the player that has the devices is to be left.
    pub fn take_left(&self) -> bool {
        self.looked().take_left()
    }

    /// Whether the overlay was asked for on a gamepad.
    pub fn take_guide(&self) -> bool {
        self.looked().take_guide()
    }

    /// What is held on the gamepads that a player has, to show it.
    pub fn held_by_player(&self) -> Vec<Control> {
        self.looked().held_by_player()
    }

    /// Takes the devices while the player that has them is held, or leaves them to it again.
    pub fn borrow_from_player(&self, on: bool) {
        self.borrow_mut().set_away(!on);
    }

    /// The devices, looked at if a player has them: nobody else does that then.
    fn looked(&self) -> RefMut<'_, Input> {
        let mut input = self.borrow_mut();
        if input.is_away() {
            input.update(Instant::now());
        }
        input
    }

    /// What is queued, for a window that the core does not drain it for.
    pub fn take(&self) -> Vec<NavInput> {
        let mut input = self.borrow_mut();
        std::iter::from_fn(|| input.poll()).collect()
    }

    /// Takes the keys pressed in `window`, and does `then` after each that means something.
    pub fn take_keys(&self, window: &ComponentInstance, then: impl Fn() + 'static) -> Result<()> {
        let input = self.clone();
        window
            .set_callback("key", move |args| {
                if let [Value::String(text), Value::Bool(repeated)] = args
                    && let Some(key) = key_of(text)
                    && input.borrow_mut().key(key, *repeated)
                {
                    then();
                }
                Value::Void
            })
            .map_err(|error| anyhow!("failed to set the 'key' callback: {error:?}"))
    }

    /// Has `press` told what the keys do that are pressed in `window`, also while there is a
    /// gamepad.
    pub fn take_keys_beside_gamepad(
        window: &ComponentInstance,
        press: impl Fn(NavInput) + 'static,
    ) -> Result<()> {
        window
            .set_callback("key", move |args| {
                if let [Value::String(text), Value::Bool(repeated)] = args
                    && let Some(nav) = key_of(text).and_then(|key| Input::nav_of(key, *repeated))
                {
                    press(nav);
                }
                Value::Void
            })
            .map_err(|error| anyhow!("failed to set the 'key' callback: {error:?}"))
    }

    /// Takes what the mouse does in `window`, the main one, and does `then` after each that
    /// means something.
    pub fn take_mouse(&self, window: &ComponentInstance, then: impl Fn() + 'static) -> Result<()> {
        type Take = fn(&mut Input, &[Value]) -> bool;
        let callbacks: [(_, Take); 3] = [
            ("pick", |input, args| {
                target_of(args).is_some_and(|target| input.click(target))
            }),
            ("back", |input, _| input.click_back()),
            ("wheel", |input, args| match args {
                [Value::Number(x), Value::Number(y)] => input.turn_wheel(*x as f32, *y as f32),
                _ => false,
            }),
        ];
        let then = Rc::new(then);
        for (name, take) in callbacks {
            let (input, then) = (self.clone(), then.clone());
            window
                .set_global_callback("Mouse", name, move |args| {
                    let any = take(&mut input.borrow_mut(), args);
                    if any {
                        then();
                    }
                    Value::Void
                })
                .map_err(|error| anyhow!("failed to set 'Mouse.{name}': {error:?}"))?;
        }
        Ok(())
    }
}

impl InputSource for SharedInput {
    fn poll(&mut self) -> Option<NavInput> {
        self.borrow_mut().poll()
    }
}

/// The devices that `HUB_DESKTOP_INPUT` names.
fn forced() -> Option<Combo> {
    let named = std::env::var("HUB_DESKTOP_INPUT").ok()?;
    let forced = Combo::named(&named);
    if forced.is_none() {
        tracing::warn!(named, "HUB_DESKTOP_INPUT is neither keyboard nor gamepad");
    }
    forced
}

/// Whether there is a script to play in place of what a person does.
fn has_script() -> bool {
    let mut names = ["HUB_DESKTOP_NAV", "HUB_DESKTOP_NAV_BOOT"].iter();
    names.any(|name| std::env::var_os(name).is_some())
}

/// What the user said about gamepads, each after the model.
fn assigned(mappings: Vec<(String, String)>) -> impl Iterator<Item = Assigned> {
    let mappings = mappings.into_iter();
    mappings.map(|(guid, mapping)| Assigned { guid, mapping })
}

/// What `mouse.slint` reports as clicked: what it is, on which shelf or in which column, and its
/// place.
fn target_of(args: &[Value]) -> Option<Target> {
    let [
        Value::String(what),
        Value::Number(shelf),
        Value::Number(index),
    ] = args
    else {
        return None;
    };
    let (shelf, index) = (*shelf as usize, *index as usize);
    Some(match what.as_str() {
        "tab" => Target::Tab(index),
        "card" => Target::Card { shelf, index },
        "section" => Target::Section(index),
        "row" => Target::Row(index),
        "cell" => Target::Cell {
            row: index,
            column: shelf,
        },
        "choice" => Target::Choice(index),
        "panel-row" => Target::PanelRow(index),
        "answer" => Target::Answer(index),
        "music" => Target::Music(index),
        "search" => Target::Search,
        _ => return None,
    })
}

/// The key that Slint reports as `text`.
fn key_of(text: &str) -> Option<Key> {
    use slint::platform::Key as Named;
    let mut chars = text.chars();
    let (Some(char), None) = (chars.next(), chars.next()) else {
        return None;
    };
    let named = [
        (Named::UpArrow, Key::Up),
        (Named::DownArrow, Key::Down),
        (Named::LeftArrow, Key::Left),
        (Named::RightArrow, Key::Right),
        (Named::Return, Key::Enter),
        (Named::Escape, Key::Escape),
        (Named::PageUp, Key::PageUp),
        (Named::PageDown, Key::PageDown),
        (Named::Home, Key::Home),
        (Named::End, Key::End),
        (Named::Insert, Key::Insert),
        (Named::Delete, Key::Delete),
        (Named::Backspace, Key::Backspace),
        (Named::Tab, Key::Tab),
        (Named::Space, Key::Space),
        (Named::Shift, Key::Shift),
        (Named::ShiftR, Key::RightShift),
        (Named::Control, Key::Ctrl),
        (Named::ControlR, Key::RightCtrl),
    ];
    let named = named
        .into_iter()
        .find(|(named, _)| char::from(*named) == char);
    Some(named.map_or(Key::Char(char), |(_, key)| key))
}

/// The combo in use, as the shell shows it: with a gamepad it offers keys on the screen, and
/// neither listens to the keyboard nor shows the pointer.
pub struct ShownCombo {
    combo: Cell<Combo>,
    screen: Rc<Screen>,
}

impl ShownCombo {
    pub fn new(combo: Combo, screen: Rc<Screen>) -> Self {
        Self {
            combo: Cell::new(combo),
            screen,
        }
    }

    /// Shows it on `window`, which is new.
    pub fn show(&self, window: &ComponentInstance) {
        let gamepad = self.combo.get() == Combo::Gamepad;
        set(window, "gamepad", Value::Bool(gamepad));
    }

    /// Shows that `combo` is in use, if it was not.
    pub fn set(&self, combo: Combo) {
        if self.combo.replace(combo) != combo {
            tracing::info!(?combo, "input changed");
            if let Some(window) = self.screen.window() {
                self.show(&window);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_told_apart_from_text() {
        let text = |key: slint::platform::Key| slint::SharedString::from(key);
        assert_eq!(
            key_of(&text(slint::platform::Key::Return)),
            Some(Key::Enter)
        );
        assert_eq!(key_of(&text(slint::platform::Key::UpArrow)), Some(Key::Up));
        let shift = text(slint::platform::Key::ShiftR);
        assert_eq!(key_of(&shift), Some(Key::RightShift));
        assert_eq!(key_of(" "), Some(Key::Space));
        assert_eq!(key_of("["), Some(Key::Char('[')));
        assert_eq!(key_of(""), None);
        assert_eq!(key_of("ab"), None);
    }
}
