//! How Hub looks while it runs: the chosen themes, the window that shows them, and how large
//! everything in it is.

use std::cell::{Cell, OnceCell, RefCell};
use std::rc::{Rc, Weak};

use anyhow::Result;
use hub_core::{ContentKind, ThemeViews, Themes};
use hub_display::images::artwork::Artwork;
use hub_display::theme::look::{Look, Opened};
use hub_display::theme::reload::{self, Current, Watched};
use hub_display::window::front;
use hub_display::window::render::{color_accent, set, shared};
use hub_display::window::screen::Screen;
use hub_display::window::zoom::{self, Zoom};
use slint_interpreter::{ComponentHandle, ComponentInstance};

use crate::own_screen;
use crate::session::Session;
use crate::storage::Storage;

/// Gives a window everything it needs to work.
pub type Connect = Box<dyn Fn(&ComponentInstance) -> Result<()>>;

/// The window and its themes.
pub struct Appearance {
    session: Rc<Session>,
    storage: Rc<Storage>,
    screen: Rc<Screen>,
    connect: Connect,
    zoom: Rc<Zoom>,
    artwork: Rc<Artwork>,
    /// The color of what is on or chosen, once it is known.
    accent: Cell<Option<[u8; 3]>>,
    window: Current,
    /// The chosen themes.
    look: RefCell<Look>,
    /// Those showing: the default where the chosen one does not work.
    shown: RefCell<Look>,
    /// Watches the themes for edits.
    timer: RefCell<Option<slint::Timer>>,
    /// What is to be done once edits are shown.
    on_reloaded: OnceCell<Box<dyn Fn()>>,
    this: Weak<Self>,
}

impl Appearance {
    /// Takes over `window`, for which `look` was chosen and which shows `shown`.
    /// `themes` are the themes' directories as they were before opening.
    pub fn new(
        (session, storage, screen): (Rc<Session>, Rc<Storage>, Rc<Screen>),
        connect: Connect,
        (window, zoom, artwork): (ComponentInstance, Rc<Zoom>, Rc<Artwork>),
        (look, shown, themes): (Look, Look, Watched),
    ) -> Rc<Self> {
        let appearance = Rc::new_cyclic(|this: &Weak<Self>| Self {
            session,
            storage,
            screen,
            connect,
            zoom,
            artwork,
            accent: Cell::default(),
            window: Rc::new(RefCell::new(window)),
            look: RefCell::new(look),
            shown: RefCell::new(shown),
            timer: RefCell::default(),
            on_reloaded: OnceCell::new(),
            this: this.clone(),
        });
        appearance.watch(themes);
        appearance
    }

    /// Sets what is done once edits to the themes are shown, once.
    pub fn on_reloaded(&self, handler: impl Fn() + 'static) {
        let _ = self.on_reloaded.set(Box::new(handler));
    }

    /// The pictures in it.
    pub fn artwork(&self) -> &Rc<Artwork> {
        &self.artwork
    }

    /// The window showing now.
    pub fn window(&self) -> ComponentInstance {
        self.window.borrow().clone_strong()
    }

    /// Makes the interface fit the window, as soon as that is open.
    pub fn fit(&self) {
        let zoom = self.zoom.clone();
        zoom::when_open(&self.window(), move |window| zoom.fit(window));
    }

    /// How large the interface is, in percent.
    pub fn size(&self) -> u32 {
        self.zoom.percent()
    }

    pub fn set_size(&self, percent: u32) {
        self.zoom.set_percent(percent);
        self.zoom.fit(&self.window());
    }

    /// Uses `accent` for what is on or chosen.
    pub fn set_accent(&self, accent: [u8; 3]) {
        self.accent.set(Some(accent));
        color_accent(&self.window(), accent);
    }

    /// The view types of the themes.
    pub fn views(&self) -> [ThemeViews; ContentKind::ALL.len()] {
        self.shown.borrow().views()
    }

    /// The themes there are to choose from for each type.
    pub fn choices(&self) -> Vec<Themes> {
        let shown = self.shown.borrow();
        let texts = self.storage.texts();
        let choices = ContentKind::ALL.map(|kind| shown.choices(kind, texts));
        choices.into()
    }

    /// Shows another theme for `kind` and stores the choice. If it cannot be shown,
    /// nothing changes. Returns what to tell the user.
    pub fn change_theme(&self, kind: ContentKind, name: &str) -> String {
        let look = self.look.borrow().with(kind, name);
        // The others stay as they are, whether or not they are what was chosen.
        let shown = self.shown.borrow().with(kind, name);
        if shown.theme(kind) != self.shown.borrow().theme(kind) {
            // Before opening it, so that an edit made meanwhile is not missed.
            let themes = Watched::new(look.editable());
            if let Err(error) = shown.open().and_then(|window| self.show(window)) {
                return shown.report(kind, &error, &self.storage.texts().messages);
            }
            self.shown.replace(shown);
            self.watch(themes);
            tracing::info!(theme = name, ?kind, "theme changed");
        }
        self.look.replace(look);
        self.storage.settings.borrow_mut().set_theme(kind, name);
        String::new()
    }

    /// Uses `value` for the field called `name` of the theme that `kind` has, and stores that.
    /// Returns what to tell the user.
    pub fn change_field(&self, kind: ContentKind, name: &str, value: &str) -> String {
        let theme = self.shown.borrow().theme(kind).to_string();
        // Then a new version of the theme can bring another.
        let is_own = self.shown.borrow().has(kind, name, value);
        let value = (!is_own).then_some(value);
        for look in [&self.look, &self.shown] {
            look.borrow_mut().keep(kind, &theme, name, value);
        }
        let store = &self.storage.store;
        store.set_theme_field(kind, &theme, name, value);
        self.show_fields(kind)
    }

    /// Goes back to what the theme that `kind` has says by itself.
    pub fn reset_theme(&self, kind: ContentKind) -> String {
        let theme = self.shown.borrow().theme(kind).to_string();
        for look in [&self.look, &self.shown] {
            look.borrow_mut().reset(kind, &theme);
        }
        self.storage.store.reset_theme(kind, &theme);
        self.show_fields(kind)
    }

    /// Shows the fields of the theme for `kind` as they are now, in the open window.
    fn show_fields(&self, kind: ContentKind) -> String {
        let shown = self.shown.borrow();
        let window = self.window();
        match shown.show_fields(kind, &window) {
            Ok(()) => {
                self.artwork.follow_theme(&window);
                String::new()
            }
            Err(error) => shown.report(kind, &error, &self.storage.texts().messages),
        }
    }

    /// Has the user see the window: it is replaced by a new one, as the system lets only that have
    /// the focus, by its `token`.
    pub fn bring_up(&self, token: Option<String>) {
        // On its own screen a new window would change nothing for the desktop.
        if own_screen::is_on() || front::has_focus(&self.window()) {
            return;
        }
        if let Some(token) = token {
            front::let_next_have_focus(token);
        }
        let opened = self.shown.borrow().open();
        if let Err(error) = opened.and_then(|window| self.show(window)) {
            tracing::error!("cannot bring the window to the front: {error:#}");
        }
    }

    /// Shows `window` in place of the current one.
    fn show(&self, window: ComponentInstance) -> Result<()> {
        let old = self.window();
        if let Some(accent) = self.accent.get() {
            color_accent(&window, accent);
        }
        let shown = (self.connect)(&window).and_then(|()| {
            self.session.tick(); // draws the current state on it
            reload::take_over(&self.window, window)?;
            self.fit();
            Ok(())
        });
        if shown.is_err() {
            // The old window stays, so it must keep getting what is drawn.
            (self.connect)(&old)?;
            self.session.tick();
        }
        shown
    }

    /// Shows edits to `themes` from now on, instead of to those before them.
    fn watch(&self, themes: Watched) {
        let this = self.this.clone();
        let timer = reload::watch(themes, move || {
            if let Some(appearance) = this.upgrade() {
                appearance.reload();
            }
        });
        self.timer.replace(Some(timer));
    }

    /// Looks for edits to the themes, or does not for now. What was edited meanwhile is
    /// shown afterwards.
    pub fn watch_edits(&self, watch: bool) {
        if let Some(timer) = &*self.timer.borrow() {
            if watch {
                timer.restart();
            } else {
                timer.stop();
            }
        }
    }

    /// Shows the themes as they are on disk now. While one that is showing has a
    /// mistake in it, everything stays as it was.
    fn reload(&self) {
        let texts = &self.storage.texts().messages;
        let look = self.look.borrow().clone();
        let reloaded = look.open_or_default(texts).and_then(|opened| {
            let Opened {
                window,
                look,
                notice,
            } = opened;
            let shown = self.shown.borrow().clone();
            let is_broken = |&kind| look.theme(kind) != shown.theme(kind) && look.is_default(kind);
            if !ContentKind::ALL.iter().any(is_broken) {
                self.show(window)?;
                self.shown.replace(look);
                tracing::info!("themes reloaded");
            }
            Ok(notice)
        });
        let notice = reloaded.unwrap_or_else(|error| {
            tracing::error!("cannot reload the themes: {error:#}");
            texts.themes_not_reloaded.into()
        });
        if let Some(handler) = self.on_reloaded.get() {
            handler();
        }
        if let Some(window) = self.screen.window() {
            set(&window, "notice", shared(&notice));
        }
    }
}
