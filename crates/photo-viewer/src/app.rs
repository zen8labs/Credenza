//! The window, and what connects it to the photos and the user.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use hub_input::{Assigned, Combo, Input, InputSource, Key, NavInput, Way};
use hub_pipe::photo::{Asked, Said};
use hub_pipe::{Heard, Pipe};
use slint::{
    ComponentHandle, Model, ModelRc, RenderingState, SharedString, Timer, TimerMode, VecModel,
};

use crate::menu::{self, Row};
use crate::options::Options;
use crate::pictures::{Picture, Pictures};
use crate::press::{self, Press};
use crate::turn::Turn;
use crate::viewer::{Placed, Viewer};
use crate::{Fact, MenuRow, Place, ViewerWindow, files, texts, trial};

/// How often to look what gamepads do, and how long a frame takes unless it is known.
const FRAME: Duration = Duration::from_millis(16);
/// The longest a frame counts for. After a delay, things go on from where they were.
const MAX_FRAME: Duration = Duration::from_millis(50);

/// The photos, of which there is at least one.
struct Open {
    paths: Vec<PathBuf>,
    viewer: Viewer,
    pictures: Pictures,
    /// Since when the one that shows is asked for, until it is there.
    asked: Option<Instant>,
}

/// What is on the screen: the numbers of the pictures, 0 for none.
#[derive(Clone, Copy, PartialEq, Default)]
struct Shown {
    photo: u64,
    detail: u64,
    /// The photo whose menu shows, and how it is turned.
    facts: Option<(usize, Option<Turn>)>,
}

pub struct App {
    pub window: ViewerWindow,
    /// Nothing if there are no photos.
    open: RefCell<Option<Open>>,
    input: RefCell<Input>,
    /// To Hub, if that started the viewer, and until the end.
    pipe: RefCell<Option<Pipe>>,
    /// The photo that Hub was told of.
    told: Cell<Option<usize>>,
    /// Whether something of Hub is over the window, for which gamepads are.
    aside: Arc<AtomicBool>,
    shown: Cell<Shown>,
    /// When the last frame was, while something moves.
    last_frame: Cell<Option<Instant>>,
    /// The key that is held, and what it does.
    held_key: RefCell<Option<(SharedString, Press)>>,
    /// What is held on a gamepad.
    held_button: Cell<Option<Press>>,
    devices: Timer,
    done: Cell<bool>,
    this: Weak<Self>,
}

/// Shows the photos that `options` name, until the user has enough.
pub fn run(options: Options) -> Result<()> {
    // Before anything else can write there.
    let pipe = options.stdio.then(Pipe::open);
    let mut pipe = pipe.transpose().context("speaking to Hub")?;
    let window = ViewerWindow::new().context("opening a window")?;
    let aside = Arc::new(AtomicBool::new(false));
    if let Some(pipe) = &mut pipe {
        let told = aside.clone();
        let hear = move |heard| match heard {
            Heard::Quit => {
                let _ = slint::quit_event_loop();
            }
            Heard::Asked(Asked::Aside { on }) => told.store(on, Ordering::Relaxed),
        };
        pipe.listen(hear).context("listening to Hub")?;
    }
    let app = Rc::new_cyclic(|this| App {
        window,
        open: RefCell::default(),
        // Gamepads can take a while to open. The photos do not wait for that.
        input: RefCell::new(Input::scripted(None)),
        pipe: RefCell::new(pipe),
        told: Cell::default(),
        aside,
        shown: Cell::default(),
        last_frame: Cell::default(),
        held_key: RefCell::default(),
        held_button: Cell::default(),
        devices: Timer::default(),
        done: Cell::new(false),
        this: this.clone(),
    });
    app.connect();
    let window = app.window.window();
    if options.windowed {
        if let Some((width, height)) = trial::size() {
            window.set_size(slint::PhysicalSize::new(width, height));
        }
    } else {
        window.set_fullscreen(true);
    }
    app.open(match &options.list {
        Some(list) => files::read(list),
        None => files::find(&options.paths),
    })?;
    app.window.show().context("showing the window")?;
    if trial::is_on() {
        trial::play(app.clone());
    } else {
        app.read_devices(options.gamepad_mappings);
    }
    if !app.done.get() {
        slint::run_event_loop().context("running the event loop")?;
    }
    app.window.hide().context("closing the window")?;
    // Waits until everything is said.
    drop(app.pipe.take());
    Ok(())
}

impl App {
    /// Has the window report what the user does.
    fn connect(&self) {
        let with = |then: fn(&App)| {
            let this = self.this.clone();
            move || {
                if let Some(app) = this.upgrade() {
                    then(&app);
                }
            }
        };
        self.window.on_resized(with(App::refresh));
        self.window.on_arrived(with(App::collect));
        self.follow_frames();
        self.window.on_back(with(|app| {
            app.input.borrow_mut().click_back();
            app.drain(false);
        }));
        self.window.on_let_go(with(|app| {
            app.held_key.take();
        }));
        let this = self.this.clone();
        self.window.on_key_released(move |text| {
            if let Some(app) = this.upgrade() {
                app.release(&text);
            }
        });
        let this = self.this.clone();
        self.window.on_key(move |text, repeated| {
            if let Some(app) = this.upgrade() {
                app.key(&text, repeated);
            }
        });
        let this = self.this.clone();
        self.window.on_wheel(move |x, y| {
            if let Some(app) = this.upgrade() {
                app.turn_wheel(x, y);
            }
        });
        let this = self.this.clone();
        self.window.on_drag(move |x, y| {
            if let Some(app) = this.upgrade() {
                app.with_mouse(|viewer| viewer.drag(x, y));
            }
        });
        let this = self.this.clone();
        self.window.on_go(move |share| {
            if let Some(app) = this.upgrade() {
                app.with_mouse(|viewer| viewer.go_to_share(share));
            }
        });
        let this = self.this.clone();
        self.window.on_click(move |x| {
            if let Some(app) = this.upgrade() {
                app.click(press::of_click(x));
            }
        });
        let this = self.this.clone();
        self.window.on_pick(move |row| {
            if let (Some(app), Ok(row)) = (this.upgrade(), row.try_into()) {
                app.click(Press::Pick(row));
            }
        });
        let this = self.this.clone();
        self.window.on_step(move |row, ahead| {
            if let (Some(app), Ok(row)) = (this.upgrade(), row.try_into()) {
                app.click(Press::Step { row, ahead });
            }
        });
        // Closed by the system, such as with Alt+F4.
        self.window.window().on_close_requested(|| {
            let _ = slint::quit_event_loop();
            slint::CloseRequestResponse::HideWindow
        });
    }

    /// Shows the photos that were `found`, from one of them on, or says that there are none.
    fn open(&self, found: Result<(Vec<PathBuf>, usize)>) -> Result<()> {
        let started = Instant::now();
        let (paths, at) = found.unwrap_or_else(|error| {
            tracing::error!("{error:#}");
            Default::default()
        });
        tracing::info!(photos = paths.len(), "photos found");
        if paths.is_empty() {
            self.window.set_problem(texts::NOTHING.into());
            return Ok(());
        }
        let weak = self.window.as_weak();
        let pictures = Pictures::start(paths.clone(), move || {
            // The window may be gone.
            let _ = weak.upgrade_in_event_loop(|window| window.invoke_arrived());
        })?;
        self.open.replace(Some(Open {
            viewer: Viewer::new(paths.len(), at, self.screen()),
            paths,
            pictures,
            asked: Some(started),
        }));
        self.refresh();
        Ok(())
    }

    /// Reads gamepads from now on. `mappings` has what the user said about some.
    fn read_devices(&self, mappings: Vec<String>) {
        let assigned: Vec<_> = mappings.into_iter().filter_map(assigned).collect();
        let this = self.this.clone();
        // Once the window has been drawn.
        Timer::single_shot(5 * FRAME, move || {
            let Some(app) = this.upgrade() else { return };
            app.input.replace(Input::open(None, assigned));
            app.devices.start(TimerMode::Repeated, FRAME, move || {
                if let Some(app) = this.upgrade() {
                    let any = {
                        let mut input = app.input.borrow_mut();
                        input.set_away(app.aside.load(Ordering::Relaxed));
                        input.update(Instant::now())
                    };
                    let gamepad = app.input.borrow().active() == Combo::Gamepad;
                    app.window.set_gamepad(gamepad);
                    let held = app.input.borrow().held().and_then(press::of);
                    app.held_button.set(held);
                    if any {
                        app.drain(false);
                    }
                }
            });
        });
    }

    fn has_mouse(&self) -> bool {
        self.input.borrow().active() == Combo::KeyboardMouse
    }

    /// Has the mouse do something, if that is in use.
    fn with_mouse(&self, action: impl FnOnce(&mut Viewer)) {
        if self.has_mouse() {
            if let Some(open) = &mut *self.open.borrow_mut() {
                action(&mut open.viewer);
            }
            self.refresh();
        }
    }

    fn is_menu_open(&self) -> bool {
        let open = self.open.borrow();
        open.as_ref()
            .is_some_and(|open| open.viewer.menu().is_some())
    }

    fn click(&self, press: Press) {
        if self.has_mouse() {
            // Beside the menu there is nothing but that to close.
            let beside = matches!(press, Press::Previous | Press::Next | Press::Menu);
            self.press(if beside && self.is_menu_open() {
                Press::Back
            } else {
                press
            });
        }
    }

    fn key(&self, text: &str, repeated: bool) {
        let mut pressed = None;
        if let Some(press) = own_key(text) {
            if self.has_mouse() {
                pressed = Some(press);
                self.do_press(press, repeated);
            }
        } else if let Some(key) = key_of(text) {
            self.input.borrow_mut().key(key, repeated);
            pressed = self.drain(repeated);
        }
        if !repeated {
            let held = pressed.filter(|press| press.goes_on());
            self.held_key
                .replace(held.map(|press| (text.into(), press)));
            // It may have to go on where one press moves nothing.
            self.refresh();
        }
    }

    fn release(&self, text: &str) {
        let is_it = |(held, press): &(SharedString, Press)| {
            // With Shift let go first, `+` has become `=`.
            held == text || own_key(text) == Some(*press)
        };
        self.held_key.borrow_mut().take_if(|held| is_it(held));
    }

    /// Makes the photo larger and smaller, or goes through the menu.
    fn turn_wheel(&self, x: f32, y: f32) {
        self.input.borrow_mut().turn_wheel(x, y);
        loop {
            let next = self.input.borrow_mut().poll();
            let Some(nav) = next else { break };
            let press = match nav {
                NavInput::Scroll(Way::Up) if !self.is_menu_open() => Some(Press::ZoomIn),
                NavInput::Scroll(Way::Down) if !self.is_menu_open() => Some(Press::ZoomOut),
                _ => press::of(nav),
            };
            if let Some(press) = press {
                self.press(press);
            }
        }
    }

    /// Does everything that is queued, and returns the last of it. `repeated` says whether that
    /// is because something is held.
    fn drain(&self, repeated: bool) -> Option<Press> {
        let mut last = None;
        loop {
            let next = self.input.borrow_mut().poll();
            let Some(nav) = next else { break last };
            if let Some(press) = press::of(nav) {
                last = Some(press);
                self.do_press(press, repeated);
            }
        }
    }

    pub fn press(&self, press: Press) {
        self.do_press(press, false);
    }

    fn do_press(&self, press: Press, repeated: bool) {
        let leaves = match &mut *self.open.borrow_mut() {
            Some(open) => {
                let before = open.viewer.at();
                let leaves = if repeated {
                    open.viewer.repeat(press)
                } else {
                    open.viewer.press(press)
                };
                if open.viewer.at() != before {
                    open.asked = Some(Instant::now());
                }
                leaves
            }
            // There is nothing but a message.
            None => matches!(press, Press::Back | Press::Confirm | Press::Menu),
        };
        if leaves {
            self.quit();
        } else {
            self.refresh();
        }
    }

    pub fn quit(&self) {
        self.done.set(true);
        let _ = slint::quit_event_loop();
    }

    /// The size of the window, in pixels.
    fn screen(&self) -> (f32, f32) {
        let size = self.window.window().size();
        // There is none before the window is open.
        (size.width.max(1) as f32, size.height.max(1) as f32)
    }

    /// Takes in photos that were made.
    fn collect(&self) {
        let any = match &mut *self.open.borrow_mut() {
            Some(open) => open.pictures.collect(&mut open.viewer),
            None => false,
        };
        if any {
            self.refresh();
        }
    }

    /// Whether nothing moves and nothing is missing.
    pub fn is_settled(&self) -> bool {
        self.open
            .borrow()
            .as_ref()
            .is_none_or(|open| open.pictures.is_ready(&open.viewer) && !open.viewer.is_moving())
    }

    /// Shows everything as it is now.
    fn refresh(&self) {
        let mut open = self.open.borrow_mut();
        let Some(open) = &mut *open else { return };
        open.viewer.set_screen(self.screen());
        open.pictures.want(&open.viewer);
        self.tell(open);
        self.show_photo(open);
        self.show_menu(open);
        let goes_on = open.viewer.is_moving() || self.held().is_some();
        if !goes_on {
            self.last_frame.take();
        }
        self.window.set_moving(goes_on);
    }

    /// Tells Hub which photo shows, if that is another one.
    fn tell(&self, open: &Open) {
        let at = open.viewer.at();
        if self.told.replace(Some(at)) != Some(at)
            && let (Some(pipe), Some(path)) = (&*self.pipe.borrow(), open.paths.get(at))
        {
            pipe.say(&Said::Showing { path: path.clone() });
        }
    }

    /// What is held that goes on for as long as it is.
    fn held(&self) -> Option<Press> {
        let key = self.held_key.borrow().as_ref().map(|(_, press)| *press);
        key.or(self.held_button.get())
            .filter(|press| press.goes_on())
    }

    /// Has everything move on right before each frame is drawn, and only then: at any other
    /// time it would tremble.
    fn follow_frames(&self) {
        let this = self.this.clone();
        let window = self.window.window();
        let mut moved = false;
        let attached = window.set_rendering_notifier(move |state, _| {
            let Some(app) = this.upgrade() else { return };
            match state {
                RenderingState::BeforeRendering => {
                    moved = app.window.get_moving();
                    app.go_on();
                }
                // As fast as the screen is, and once more for what came at the end.
                RenderingState::AfterRendering if moved => app.window.window().request_redraw(),
                _ => {}
            }
        });
        if attached.is_err() {
            // The software renderer says nothing of its frames.
            let this = self.this.clone();
            self.window.on_frame(move || {
                if let Some(app) = this.upgrade() {
                    app.go_on();
                }
            });
            self.window.set_ticks(true);
        }
    }

    /// Moves everything on by a frame.
    fn go_on(&self) {
        if !self.window.get_moving() {
            return;
        }
        let now = Instant::now();
        let last = self.last_frame.replace(Some(now));
        let time = last.map_or(FRAME, |last| now - last).min(MAX_FRAME);
        if let Some(open) = &mut *self.open.borrow_mut() {
            open.viewer.tick(time.as_secs_f32(), self.held());
        }
        self.refresh();
    }

    fn show_photo(&self, open: &mut Open) {
        let Open {
            paths,
            viewer,
            pictures,
            asked,
        } = open;
        let at = viewer.at();
        let picture = pictures.picture(viewer);
        let is_broken = pictures.is_broken(at);
        if picture.is_none() && !is_broken {
            // The one before stays until this one is there, so that nothing flickers.
            return;
        }
        if let Some(asked) = asked.take() {
            tracing::debug!(photo = at + 1, after = ?asked.elapsed(), "shown");
        }
        let problem = if is_broken {
            texts::broken(&name(paths, at))
        } else {
            String::new()
        };
        self.window.set_problem(problem.into());
        let placed = viewer.placed().filter(|_| !is_broken);
        self.window
            .set_photo_place(placed.map(place).unwrap_or_default());
        let mut shown = self.shown.get();
        let bands = |picture: Option<&Picture>| {
            let bands = picture.map(|picture| picture.bands.clone());
            ModelRc::new(VecModel::from(bands.unwrap_or_default()))
        };
        let number = |picture: Option<&Picture>| picture.map_or(0, |picture| picture.number);
        if shown.photo != number(picture) {
            shown.photo = number(picture);
            self.window.set_photo(bands(picture));
        }
        let detail = pictures.detail(viewer);
        if shown.detail != number(detail) {
            shown.detail = number(detail);
            self.window.set_detail(bands(detail));
        }
        // Where the part it shows is on the screen.
        let detail = detail.zip(placed).zip(viewer.size(at));
        let detail = detail.map(|((detail, placed), (width, _))| {
            let by = placed.width / width as f32;
            let region = detail.region;
            Place {
                x: placed.x + region.x as f32 * by,
                y: placed.y + region.y as f32 * by,
                width: region.width as f32 * by,
                height: region.height as f32 * by,
            }
        });
        self.window.set_detail_place(detail.unwrap_or_default());
        self.shown.set(shown);
    }

    fn show_menu(&self, open: &Open) {
        let viewer = &open.viewer;
        let at = viewer.at();
        self.window.set_name(name(&open.paths, at).into());
        self.window.set_menu_open(viewer.menu().is_some());
        let Some(focused) = viewer.menu() else { return };
        self.window.set_focused(focused as i32);
        self.window
            .set_place(texts::place(at, viewer.count()).into());
        self.window
            .set_share((at + 1) as f32 / viewer.count() as f32);
        let rows = Row::ALL.into_iter().map(|row| MenuRow {
            label: row.label().into(),
            value: match row {
                Row::Photo => SharedString::default(),
                Row::Rotate => texts::quarters(viewer.quarters()).into(),
            },
        });
        // The same rows stay, with other values: a click is on one of these.
        let old = self.window.get_menu_rows();
        if old.row_count() == Row::ALL.len() {
            for (index, row) in rows.enumerate() {
                if old.row_data(index).as_ref() != Some(&row) {
                    old.set_row_data(index, row);
                }
            }
        } else {
            let rows: Vec<_> = rows.collect();
            self.window
                .set_menu_rows(ModelRc::new(VecModel::from(rows)));
        }
        let mut shown = self.shown.get();
        let facts = Some((at, viewer.turn(at)));
        if shown.facts != facts {
            shown.facts = facts;
            self.shown.set(shown);
            let facts = viewer.facts(at).map(menu::about).unwrap_or_default();
            let facts = facts.into_iter().map(|(label, value)| Fact {
                label: label.into(),
                value: value.into(),
            });
            let facts: Vec<_> = facts.collect();
            self.window.set_facts(ModelRc::new(VecModel::from(facts)));
        }
    }
}

fn place(placed: Placed) -> Place {
    Place {
        x: placed.x,
        y: placed.y,
        width: placed.width,
        height: placed.height,
    }
}

/// What the file of a photo is called.
fn name(paths: &[PathBuf], photo: usize) -> String {
    let name = paths[photo].file_name().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

/// What the user said about a gamepad, from a `mapping`, which begins with its GUID.
fn assigned(mapping: String) -> Option<Assigned> {
    let guid = mapping.split_once(',').map(|(guid, _)| guid.to_string());
    if guid.is_none() {
        tracing::warn!(mapping, "not where the buttons of a gamepad are");
    }
    guid.map(|guid| Assigned { guid, mapping })
}

/// What a key does here that means nothing to Hub.
fn own_key(text: &str) -> Option<Press> {
    use slint::platform::Key as Named;
    let char = single(text)?;
    if char == char::from(Named::Home) {
        return Some(Press::First);
    }
    if char == char::from(Named::End) {
        return Some(Press::Last);
    }
    press::of_char(char)
}

/// The key that Slint reports as `text`.
fn key_of(text: &str) -> Option<Key> {
    use slint::platform::Key as Named;
    let char = single(text)?;
    let named = [
        (Named::UpArrow, Key::Up),
        (Named::DownArrow, Key::Down),
        (Named::LeftArrow, Key::Left),
        (Named::RightArrow, Key::Right),
        (Named::Return, Key::Enter),
        (Named::Escape, Key::Escape),
        (Named::PageUp, Key::PageUp),
        (Named::PageDown, Key::PageDown),
    ];
    let mut named = named.into_iter();
    let named = named.find(|(named, _)| char::from(*named) == char);
    Some(named.map_or(Key::Char(char), |(_, key)| key))
}

/// The only character in `text`.
fn single(text: &str) -> Option<char> {
    let mut chars = text.chars();
    chars.next().filter(|_| chars.next().is_none())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_mean_something_here_or_to_hub_input() {
        use slint::platform::Key as Named;
        let text = |key: Named| SharedString::from(key);
        assert_eq!(own_key(&text(Named::Home)), Some(Press::First));
        assert_eq!(own_key("+"), Some(Press::ZoomIn));
        assert_eq!(own_key(&text(Named::LeftArrow)), None);
        assert_eq!(key_of(&text(Named::LeftArrow)), Some(Key::Left));
        assert_eq!((own_key("ab"), key_of("")), (None, None));
    }
}
