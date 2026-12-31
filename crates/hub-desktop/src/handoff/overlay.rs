//! The overlay over what has the screen (ADR-0084): a small window of Hub's own, with the music and
//! the browser. Nothing is put into the player. The [screen of Hub](crate::own_screen) stacks the
//! windows, or the desktop where there is none.
//!
//! The player hears the gamepad as well, so it is set aside meanwhile: a game is held where it is,
//! and the others, which are ours or have a script of ours, are told not to listen.

use std::cell::{Cell, OnceCell, RefCell};
use std::rc::Rc;
use std::sync::mpsc::Receiver;
use std::time::Duration;

use hub_core::{ContentKind, Filter, Mode};
use hub_display::window::front;
use hub_display::window::overlay::{Choice, Overlay, Shown, Track};
use hub_players::compositor::Layer;
use hub_players::music::Ask;
use hub_players::output::play_on;
use hub_players::{comic, photo};
use hub_traits::{NavInput, Report, Running};
use slint::PhysicalSize;

use super::around::Around;
use super::{Handoff, reporter};
use crate::input::SharedInput;
use crate::overlay_key::OverlayKey;
use crate::{own_screen, programs, system_sound, when};

/// How long after the overlay was closed the player goes on: the button is let go by then, and does
/// nothing there.
pub(super) const LET_GO_WITHIN: Duration = Duration::from_millis(200);

/// What is over the player.
#[derive(Default)]
pub(super) struct Over {
    /// Made when it is first asked for. Nothing if it cannot be made.
    window: OnceCell<Option<Rc<Overlay>>>,
    /// Whether that had the focus when somebody looked last.
    focused: Cell<bool>,
    /// The browser over that, while it is open.
    browser: RefCell<Option<OpenBrowser>>,
    /// What hears Shift+Tab, only while there is something to open the overlay over.
    pub(super) key: RefCell<Option<OverlayKey>>,
    /// What is around players on the screen of Hub. That has an overlay of its own, in place of the
    /// window here.
    pub(super) around: RefCell<Option<Around>>,
    /// Whether that was started before anything was played.
    pub(super) was_early: Cell<bool>,
    /// Whether the compositor heard the key.
    pub(super) asked: Cell<bool>,
}

struct OpenBrowser {
    running: Box<dyn Running>,
    reports: Receiver<Report>,
}

impl Handoff {
    /// What the overlay can be over now, by its title: anything of the library that runs, but not
    /// the tools.
    fn under_overlay(&self) -> Option<String> {
        if let Some(playing) = &*self.playing.borrow() {
            // One that is not on the screen of Hub, if there is that, covers it.
            let framed = playing.framed.as_ref();
            let is_seen = framed.is_some_and(|framed| framed.since.is_some());
            let runs = playing.item.is_some() && playing.runs;
            let runs = runs && (is_seen || self.screen.is_none());
            return runs.then(|| playing.title.clone());
        }
        let kind = (self.storage.texts().kinds)(ContentKind::Music);
        // Which track it is stands with the buttons.
        self.music.is_shown().then(|| kind.into())
    }

    /// Opens the overlay over what has the screen, or closes it and has that go on.
    pub(super) fn toggle_overlay(&self) {
        if self.has_overlay() {
            return self.close_overlay();
        }
        let Some(title) = self.under_overlay() else {
            return;
        };
        tracing::info!(title, "opening the overlay");
        if self.around().is_none() {
            if self.screen.is_some() {
                // There is none, which was said when that ended.
                return;
            }
            // Without it, nothing could be done about a player that is set aside.
            let Some(overlay) = self.overlay() else {
                return;
            };
            // Hub's own window is behind the player, on the same screen.
            let size = front::screen_size(&self.frontend.appearance().window());
            if let Some((width, height)) = size
                && let Err(error) = overlay.cover(PhysicalSize::new(width, height))
            {
                tracing::error!("{error:#}");
            }
        }
        self.over.focused.set(false);
        self.set_aside(true);
        self.input.borrow_from_player(true);
        self.show_overlay(&title);
    }

    /// Has the player do nothing that a gamepad says, or go on.
    pub(super) fn set_aside(&self, on: bool) {
        let playing = self.playing.borrow();
        let Some(playing) = &*playing else {
            return self.music.set_aside(on);
        };
        match playing.item.as_ref().map(|item| item.kind) {
            Some(ContentKind::Comic) => {
                if let Some(line) = comic::aside(on) {
                    playing.running.say(line);
                }
            }
            Some(ContentKind::Photo) => {
                if let Some(line) = photo::aside(on) {
                    playing.running.say(line);
                }
            }
            Some(ContentKind::Video) => {
                let viewing = self.viewing.borrow();
                let told = viewing.as_ref().map(|viewed| viewed.viewing.set_aside(on));
                // One that cannot be told is held, as a game is.
                if !on || told != Some(true) {
                    playing.running.hold(on);
                }
            }
            _ => playing.running.hold(on),
        }
    }

    /// The window over a player, if it can be made.
    fn overlay(&self) -> Option<&Rc<Overlay>> {
        let make = || {
            let overlay = Rc::new(Overlay::new(&programs::ui_folder())?);
            let this = self.this.clone();
            let press = move |nav| {
                let this = this.clone();
                // Later, as this is running in a callback of the window that may be closed.
                slint::Timer::single_shot(Duration::ZERO, move || {
                    if let Some(handoff) = this.upgrade() {
                        handoff.press(nav);
                    }
                });
            };
            // Whoever opened it with the key has the keyboard in hand, whatever is connected.
            SharedInput::take_keys_beside_gamepad(overlay.window(), press.clone())?;
            let beside = press.clone();
            overlay.on_beside(move || beside(NavInput::Back))?;
            let picked = move || press(NavInput::Confirm);
            overlay.on_picked(picked, Rc::downgrade(&overlay))?;
            anyhow::Ok(overlay)
        };
        let overlay = self.over.window.get_or_init(|| {
            make()
                .inspect_err(|error| tracing::error!("there is no overlay: {error:#}"))
                .ok()
        });
        overlay.as_ref()
    }

    /// The overlay, if it is open.
    fn open_overlay(&self) -> Option<&Rc<Overlay>> {
        let overlay = self.over.window.get().and_then(Option::as_ref);
        overlay.filter(|overlay| overlay.is_open())
    }

    /// Whether the overlay is open.
    pub(super) fn has_overlay(&self) -> bool {
        let around = self.around();
        around.is_some_and(|around| around.has_overlay()) || self.open_overlay().is_some()
    }

    /// Opens the overlay, or has it show what is so now.
    fn show_overlay(&self, title: &str) {
        let texts = self.storage.texts();
        let time = self.storage.settings.borrow().time();
        let has_browser = self.frontend.small_browser_plan().is_some();
        let mode = self.other_mode().map(|mode| {
            let choice = match mode {
                Mode::Fullscreen => Choice::Fullscreen,
                Mode::Decorated => Choice::Decorated,
            };
            (choice, (texts.player.mode_name)(mode))
        });
        let filter = self.filter().map(|filter| {
            let name = match filter {
                Filter::Off => texts.player.filter,
                filter => (texts.player.filter_name)(filter),
            };
            (Choice::Filter, name)
        });
        let browser = has_browser.then_some((Choice::Browser, texts.overlay.browser));
        let choices = [
            Some((Choice::Continue, texts.overlay.go_on)),
            mode,
            filter,
            browser,
            Some((Choice::Leave, texts.overlay.leave)),
        ];
        let choices = choices.into_iter().flatten();
        let shown = Shown {
            title: title.into(),
            clock: time.bar_time(&when::now(time.zone), texts),
            choices: choices
                .map(|(choice, name)| (choice, name.into()))
                .collect(),
            music: self.music.track().map(|track| Track {
                title: track.title,
                artist: track.artist,
                cover: track.cover,
                plays: track.plays,
            }),
        };
        if let Some(around) = self.around() {
            around.show(shown);
        } else if let Some(overlay) = self.overlay()
            && let Err(error) = overlay.show(shown)
        {
            tracing::error!("{error:#}");
        }
    }

    /// Does what is chosen in the overlay with `nav`.
    fn press(&self, nav: NavInput) {
        // The browser has a mouse and a keyboard, and what is behind it is not to be used.
        if self.over.browser.borrow().is_some() {
            return;
        }
        if let Some(around) = self.around() {
            return around.press(nav);
        }
        let choice = self.open_overlay().and_then(|overlay| overlay.press(nav));
        if let Some(choice) = choice {
            self.choose(choice);
        }
    }

    /// Does what was chosen in the overlay.
    fn choose(&self, choice: Choice) {
        match choice {
            Choice::Continue => self.close_overlay(),
            Choice::Browser if self.over.browser.borrow().is_some() => {}
            Choice::Browser => {
                if let Some(plan) = self.frontend.small_browser_plan() {
                    let output = system_sound::told(&self.storage);
                    let (report, reports) = reporter();
                    let plan = play_on(plan, output.as_ref());
                    let plan = own_screen::in_layer(plan, Layer::Over);
                    let running = self.supervisor.start(&plan, report);
                    let browser = OpenBrowser { running, reports };
                    self.over.browser.replace(Some(browser));
                }
            }
            Choice::Fullscreen | Choice::Decorated => {
                self.change_mode(match choice {
                    Choice::Decorated => Mode::Decorated,
                    _ => Mode::Fullscreen,
                });
                // It draws nothing of another size while it is held.
                self.close_overlay();
            }
            // The overlay stays, so that it can be compared with others. It says which one it is by itself.
            Choice::Filter => self.change_filter(),
            Choice::Leave => {
                if let Some(playing) = &*self.playing.borrow() {
                    self.end(playing);
                } else {
                    self.music.stop();
                }
                self.close_overlay();
            }
            Choice::Previous => self.music.ask(&Ask::Previous),
            Choice::Toggle => self.music.ask(&Ask::Toggle),
            Choice::Next => self.music.ask(&Ask::Next),
        }
    }

    /// Takes in what is done with the overlay, and what it shows.
    pub(super) fn follow_overlay(&self) {
        let under = self.under_overlay();
        for choice in self.follow_around() {
            self.choose(choice);
        }
        if self.asked_for_overlay(under.is_some()) {
            self.toggle_overlay();
        }
        if !self.has_overlay() {
            return;
        }
        let is_over = self.over.browser.borrow().as_ref().is_some_and(|browser| {
            let mut reports = browser.reports.try_iter();
            reports.any(|report| !matches!(report, Report::Running { .. }))
        });
        if is_over {
            self.over.browser.take();
        }
        self.follow_overlay_focus();
        if self.input.update() {
            for nav in self.input.take() {
                self.press(nav);
            }
        }
        // It may just have been closed.
        if let Some(title) = under
            && self.has_overlay()
        {
            self.show_overlay(&title);
        }
    }

    /// Whether the user asked for the overlay, with a gamepad or with the key, which is heard only
    /// while there is something `under` it.
    fn asked_for_overlay(&self, under: bool) -> bool {
        let mut key = self.over.key.borrow_mut();
        // Where there is a screen of Hub, that hears the key.
        if !under || self.screen.is_some() {
            *key = None;
        } else if key.is_none() && self.storage.settings.borrow().overlay_key() {
            *key = Some(OverlayKey::while_playing(self.storage.texts()));
        }
        let by_key = key.as_ref().is_some_and(OverlayKey::was_pressed);
        let by_compositor = self.over.asked.take() && under;
        // Both are asked, so that none is left for later.
        let by_gamepad = self.input.take_guide() && under;
        by_gamepad || by_key || by_compositor
    }

    /// Has a click outside of what is in front close that: what is behind it has the focus then.
    fn follow_overlay_focus(&self) {
        let around = self.around();
        let overlay = self.open_overlay();
        let has_focus = match &around {
            Some(around) => around.has_focus.get(),
            None => overlay.is_some_and(|overlay| front::has_focus(overlay.window())),
        };
        let had_focus = self.over.focused.replace(has_focus);
        if has_focus != had_focus {
            tracing::debug!(has_focus, "the focus of the overlay changed");
        }
        if let Some(browser) = &*self.over.browser.borrow() {
            if has_focus && !had_focus {
                browser.running.stop();
            }
            return;
        }
        // The player got it. A game must not be held then: it could not answer the desktop. That is
        // up to the compositor where there is one, so the user can do something else meanwhile.
        if had_focus && !has_focus && around.is_none() {
            self.close_overlay();
        }
    }

    /// Closes the overlay, and has what waits go on.
    fn close_overlay(&self) {
        self.drop_overlay();
        // A video is to be heard. Music that was paused before still goes on after it.
        let plays = self.music.track().is_some_and(|track| track.plays);
        if self.viewing.borrow().is_some() && plays {
            self.music.interrupt();
        }
        let this = self.this.clone();
        slint::Timer::single_shot(LET_GO_WITHIN, move || {
            // It may be open again.
            if let Some(handoff) = this.upgrade().filter(|handoff| !handoff.has_overlay()) {
                handoff.set_aside(false);
            }
        });
    }

    /// Closes the overlay with the browser over it.
    pub(super) fn drop_overlay(&self) {
        if !self.has_overlay() {
            return;
        }
        tracing::info!("closing the overlay");
        if let Some(browser) = self.over.browser.take() {
            browser.running.stop();
        }
        if let Some(around) = &*self.over.around.borrow() {
            around.hide();
        }
        if let Some(overlay) = self.open_overlay() {
            overlay.hide();
        }
        self.input.borrow_from_player(false);
    }
}
