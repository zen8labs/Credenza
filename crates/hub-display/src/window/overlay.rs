//! The small window over a game or a video that waits, which has what can be done meanwhile.
//!
//! It is no part of the main window, which stays behind the player. The desktop puts it in front
//! and gives it the keyboard, as it does with any window that opens.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow};
use hub_traits::NavInput;
use serde::{Deserialize, Serialize};
use slint::PhysicalSize;
use slint_interpreter::{ComponentHandle, ComponentInstance, Struct, Value};

use crate::window::boot;
use crate::window::render::{model, shared};
use crate::window::zoom;

/// What can be chosen.
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub enum Choice {
    /// To go on with what waits.
    Continue,
    Browser,
    /// To have what waits on the whole screen from now on.
    Fullscreen,
    /// To have it in a part of that, with something around it.
    Decorated,
    /// To have it look otherwise: as the next filter does.
    Filter,
    /// To end what waits.
    Leave,
    Previous,
    Toggle,
    Next,
}

/// The buttons of the music.
const MUSIC: [Choice; 3] = [Choice::Previous, Choice::Toggle, Choice::Next];

/// What is shown.
#[derive(Clone, PartialEq, Eq, Default, Serialize, Deserialize, Debug)]
pub struct Shown {
    /// What waits.
    pub title: String,
    pub clock: String,
    /// What there is to do, and what that is called.
    pub choices: Vec<(Choice, String)>,
    pub music: Option<Track>,
}

/// The music there is.
#[derive(Clone, PartialEq, Eq, Default, Serialize, Deserialize, Debug)]
pub struct Track {
    pub title: String,
    pub artist: String,
    pub cover: Option<PathBuf>,
    pub plays: bool,
}

/// Which has focus: one of the buttons of the music, or else of the choices.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
struct Focus {
    in_music: bool,
    index: usize,
}

impl Focus {
    /// Moves by `nav`, where there are so many `choices` and perhaps music.
    fn go(self, nav: NavInput, choices: usize, has_music: bool) -> Self {
        let last = if self.in_music { MUSIC.len() } else { choices }.saturating_sub(1);
        let at = |in_music, index| Self { in_music, index };
        match nav {
            NavInput::Left => at(self.in_music, self.index.saturating_sub(1)),
            NavInput::Right => at(self.in_music, (self.index + 1).min(last)),
            // To the button in the middle, which plays and pauses.
            NavInput::Down if has_music && !self.in_music => at(true, 1),
            NavInput::Up if self.in_music => at(false, 0),
            _ => self,
        }
    }
}

/// The window, which can be shown again and again.
pub struct Overlay {
    window: ComponentInstance,
    shown: RefCell<Option<Shown>>,
    focus: Cell<Focus>,
    /// How many pixels a unit of it takes on a screen of Hub's own.
    factor: Cell<Option<f32>>,
}

/// How many pixels a unit of the overlay takes on a screen of Hub's own of this `height`. It is
/// made for 1080 lines, and as large as that on one with less.
pub fn scale_on(height: u32) -> f32 {
    (height as f32 / 1080.0).max(1.0)
}

impl Overlay {
    /// Makes the window from the `ui` directory.
    pub fn new(ui: &Path) -> Result<Self> {
        Ok(Self {
            window: boot::compile(ui, "overlay.slint", "OverlayWindow")?,
            shown: RefCell::default(),
            focus: Cell::default(),
            factor: Cell::default(),
        })
    }

    pub fn window(&self) -> &ComponentInstance {
        &self.window
    }

    pub fn is_open(&self) -> bool {
        self.shown.borrow().is_some()
    }

    /// Has the window cover a screen of this `size` when it opens. The desktop says how large all is
    /// on that.
    pub fn cover(&self, size: PhysicalSize) -> Result<()> {
        self.cover_at(size, self.window.window().scale_factor())
    }

    /// Has the window cover a screen of Hub's own of this `size`, now or when it opens.
    pub fn cover_own(&self, size: PhysicalSize) -> Result<()> {
        let factor = scale_on(size.height);
        if self.is_open() {
            zoom::draw_at(self.window.window(), factor);
        }
        self.factor.set(Some(factor));
        self.cover_at(size, factor)
    }

    fn cover_at(&self, size: PhysicalSize, factor: f32) -> Result<()> {
        let size = size.to_logical(factor);
        self.set("screen-width", Value::Number(size.width.into()))?;
        self.set("screen-height", Value::Number(size.height.into()))
    }

    /// Opens the window, or shows what is other now if it is open.
    pub fn show(&self, shown: Shown) -> Result<()> {
        let was_open = self.is_open();
        if self.shown.borrow().as_ref() == Some(&shown) {
            return Ok(());
        }
        let icon = |choice| match choice {
            Choice::Browser => "globe",
            Choice::Fullscreen => "full-screen",
            Choice::Decorated => "decorated",
            Choice::Filter => "filter",
            Choice::Leave => "stop",
            _ => "play",
        };
        let choices = shown.choices.iter().map(|(choice, label)| {
            let fields = [("icon", shared(icon(*choice))), ("label", shared(label))];
            let fields = fields.map(|(name, value)| (name.to_string(), value));
            Value::Struct(Struct::from_iter(fields))
        });
        let music = shown.music.clone();
        let cover = music.as_ref().and_then(|track| track.cover.as_deref());
        let cover = cover.and_then(|path| slint::Image::load_from_path(path).ok());
        self.set("choices", model(choices))?;
        self.set("waits", shared(&shown.title))?;
        self.set("clock", shared(&shown.clock))?;
        self.set("has-music", Value::Bool(music.is_some()))?;
        let music = music.unwrap_or_default();
        self.set("track", shared(&music.title))?;
        self.set("artist", shared(&music.artist))?;
        self.set("plays", Value::Bool(music.plays))?;
        self.set("cover", Value::Image(cover.unwrap_or_default()))?;
        self.shown.replace(Some(shown));
        if !was_open {
            self.set_focus(Focus::default())?;
            self.window.show().context("showing the overlay")?;
            // A new window has the factor that this program was started with, and the screen may
            // have been another one then.
            if let Some(factor) = self.factor.get() {
                zoom::when_open(&self.window, move |window| {
                    zoom::draw_at(window.window(), factor);
                });
            }
        }
        Ok(())
    }

    pub fn hide(&self) {
        self.shown.take();
        if let Err(error) = self.window.hide() {
            tracing::warn!(%error, "cannot close the overlay");
        }
    }

    /// Takes input, and returns what was chosen with it, if anything.
    pub fn press(&self, nav: NavInput) -> Option<Choice> {
        let shown = self.shown.borrow();
        let shown = shown.as_ref()?;
        let focus = self.focus.get();
        match nav {
            NavInput::Confirm if focus.in_music => MUSIC.get(focus.index).copied(),
            NavInput::Confirm => shown.choices.get(focus.index).map(|(choice, _)| *choice),
            NavInput::Back => Some(Choice::Continue),
            _ => {
                let focus = focus.go(nav, shown.choices.len(), shown.music.is_some());
                if let Err(error) = self.set_focus(focus) {
                    tracing::warn!("{error:#}");
                }
                None
            }
        }
    }

    /// Has `picked` told what is clicked on, as something that [`press`](Self::press) takes after
    /// the focus is there.
    pub fn on_picked(&self, picked: impl Fn() + 'static, this: std::rc::Weak<Self>) -> Result<()> {
        let set = self.window.set_callback("picked", move |args| {
            if let ([Value::Bool(in_music), Value::Number(index)], Some(this)) =
                (args, this.upgrade())
            {
                let index = *index as usize;
                let in_music = *in_music;
                let _ = this.set_focus(Focus { in_music, index });
                picked();
            }
            Value::Void
        });
        set.map_err(|error| anyhow!("overlay.slint has no 'picked': {error:?}"))
    }

    /// Has `beside` called for a click where there is nothing of the overlay.
    pub fn on_beside(&self, beside: impl Fn() + 'static) -> Result<()> {
        let set = self.window.set_callback("beside", move |_| {
            beside();
            Value::Void
        });
        set.map_err(|error| anyhow!("overlay.slint has no 'beside': {error:?}"))
    }

    fn set_focus(&self, focus: Focus) -> Result<()> {
        self.focus.set(focus);
        self.set("in-music", Value::Bool(focus.in_music))?;
        self.set("focused", Value::Number(focus.index as f64))
    }

    fn set(&self, name: &str, value: Value) -> Result<()> {
        let set = self.window.set_property(name, value);
        set.map_err(|error| anyhow!("overlay.slint has no {name:?}: {error:?}"))
    }
}

#[cfg(test)]
mod tests {
    use slint_interpreter::Compiler;

    use super::*;
    use crate::theme::ui;

    #[test]
    fn the_window_compiles() {
        let mut compiler = Compiler::default();
        compiler.set_edition((1, 19));
        let file = ui::source().join("overlay.slint");
        let compiled = spin_on::spin_on(compiler.build_from_path(file));
        let errors: Vec<_> = compiled.diagnostics().map(|e| e.to_string()).collect();
        assert_eq!(errors, [""; 0]);
        assert!(compiled.component("OverlayWindow").is_some());
    }

    #[test]
    fn focus_goes_between_the_choices_and_the_music() {
        let go = |steps: &[NavInput], has_music| {
            let steps = steps.iter();
            steps.fold(Focus::default(), |focus, nav| focus.go(*nav, 3, has_music))
        };
        let at = |in_music, index| Focus { in_music, index };
        use NavInput::{Down, Left, Right, Up};
        assert_eq!(go(&[Left], true), at(false, 0));
        assert_eq!(go(&[Right; 5], true), at(false, 2));
        assert_eq!(go(&[Right, Down], true), at(true, 1));
        assert_eq!(go(&[Down, Right, Right], true), at(true, 2));
        assert_eq!(go(&[Down, Up], true), at(false, 0));
        assert_eq!(go(&[Down], false), at(false, 0));
    }
}
