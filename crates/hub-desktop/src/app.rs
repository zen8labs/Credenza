//! The running application: its parts, opened and connected with each other.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow};
use hub_audio::Audio;
use hub_core::{Hub, Layout, Library};
use hub_display::images::artwork::Artwork;
use hub_display::images::store::ImageStore;
use hub_display::theme::look::{Look, Opened};
use hub_display::theme::package::Themes;
use hub_display::theme::reload::{self, Watched};
use hub_display::window::boot::{Boot, Stage};
use hub_display::window::front;
use hub_display::window::render::{FRAME, SlintRenderer, set, shared};
use hub_display::window::screen::Screen;
use hub_display::window::zoom::{self, Zoom};
use hub_input::Combo;
use hub_traits::Clock;
use slint_interpreter::{ComponentHandle, ComponentInstance, Value};

use crate::appearance::Appearance;
use crate::clock::DesktopClock;
use crate::dirs::Dirs;
use crate::frontend::Frontend;
use crate::handoff::Handoff;
use crate::input::{SharedInput, ShownCombo};
use crate::own_screen::{self, OwnScreen};
use crate::players::Players;
use crate::session::{Scan, Session};
use crate::setup::Setup;
use crate::sounds::Sounds;
use crate::storage::Storage;
use crate::{POLL_EVERY, enrichment, programs, supervisor, trial, when};

/// How often to look whether Hub is ready.
const CHECK_READY_EVERY: Duration = Duration::from_millis(30);

/// The boot screen, for as long as it is up.
pub type Booting = Rc<RefCell<Option<Boot>>>;

/// The running application.
pub struct App {
    pub storage: Rc<Storage>,
    pub frontend: Rc<Frontend>,
    pub session: Rc<Session>,
    pub artwork: Rc<Artwork>,
    pub input: SharedInput,
    /// The clock in the status bar, and the gamepad.
    pub timers: [Rc<slint::Timer>; 2],
    /// Starts players for as long as this is here, unless what is shown is a sample.
    pub handoff: Option<Rc<Handoff>>,
}

impl App {
    /// Opens the main window: at once, or when Hub is ready if it is `booting`. The
    /// themes named in `forced` outrank the configured ones; see [`Look::new`].
    pub fn start(
        dirs: Dirs,
        (storage, setup, scan): (Storage, Setup, Scan),
        (input, own_screen): (SharedInput, Option<Rc<OwnScreen>>),
        audio: fn() -> Audio,
        booting: Booting,
        started: Instant,
        forced: &str,
    ) -> Result<Self> {
        let clock = DesktopClock::new();
        let storage = Rc::new(storage);
        tracing::debug!(
            uptime_ns = clock.now().since_epoch().as_nanos(),
            "desktop ports ready"
        );

        enrichment::purge(&storage.store, &dirs.artwork);

        // So that there is a place to put themes.
        if let Err(error) = std::fs::create_dir_all(&dirs.themes) {
            tracing::warn!(%error, dir = %dirs.themes.display(), "cannot create the themes directory");
        }
        let texts = &setup.language.texts().messages;
        let look = {
            let (ui, settings) = (programs::ui_folder(), storage.settings.borrow());
            let themes = Themes::installed(dirs.themes.clone(), &ui, dirs.unpacked.clone());
            let mut look = Look::new(ui, themes, |kind| settings.theme(kind), forced);
            for kept in &storage.theme_fields {
                look.keep(kept.kind, &kept.theme, &kept.name, Some(&kept.value));
            }
            look
        };
        let editable = Watched::new(look.editable());
        let Opened {
            window,
            look: shown,
            notice,
        } = look.open_or_default(texts)?;
        let layout = Layout {
            themes: Box::new(shown.views()),
            ..storage
                .settings
                .borrow()
                .layout()
                .unwrap_or_else(Layout::standard)
        };

        // Wire hub-core over the ports. The shared queue carries navigation from
        // the UI callback into the core.
        let screen = Rc::new(Screen::default());
        let combo = Rc::new(ShownCombo::new(input.active(), screen.clone()));
        let artwork = Artwork::new(screen.clone(), ImageStore::start()?);
        let zoom = Rc::new(Zoom::new(setup.display.size, artwork.clone()));
        let renderer = SlintRenderer::new(screen.clone(), artwork.clone());
        let mut hub = Hub::new(Library::new(), renderer, input.clone());
        hub.set_layout(layout);
        let players = Players::new(&dirs, input.clone());
        let session = Rc::new(Session::new(
            hub,
            storage.clone(),
            players,
            screen.clone(),
            Sounds::new(audio),
        ));

        // What a window needs to work, whether it is the first or one that shows an
        // edited theme.
        //
        // Keys and the mouse arrive through its callbacks, one tick per event; gamepad events
        // join the same queue below, so the core never learns the device.
        let connect = {
            let artwork = artwork.clone();
            let session = session.clone();
            let input = input.clone();
            let screen = screen.clone();
            let combo = combo.clone();
            let zoom = zoom.clone();
            let storage = storage.clone();
            move |window: &ComponentInstance| -> Result<()> {
                let typed = session.clone();
                let session = session.clone();
                let then = move || session.tick();
                input.take_keys(window, then.clone())?;
                input.take_mouse(window, then)?;
                let used = input.clone();
                front::on_use(window, move || used.note_use());
                // Text typed on a real keyboard, which does not come as navigation.
                type Take = fn(&Session, &str);
                let callbacks: [(_, Take); 2] = [
                    ("typing-edited", Session::edit_text),
                    ("typing-submit", Session::submit_text),
                ];
                for (name, then) in callbacks {
                    let (session, input) = (typed.clone(), input.clone());
                    window
                        .set_global_callback(FRAME, name, move |args| {
                            if let Some(Value::String(text)) = args.first()
                                && input.active() == Combo::KeyboardMouse
                            {
                                then(&session, text);
                            }
                            Value::Void
                        })
                        .map_err(|error| anyhow!("failed to set '{name}': {error:?}"))?;
                }
                show_time(window, &storage);
                combo.show(window);
                artwork.attach(window);
                screen.set(window.as_weak());
                let zoom = zoom.clone();
                zoom::on_resized(window, move |window| zoom.fit(window))?;
                Ok(())
            }
        };
        connect(&window)?;
        set(&window, "notice", shared(&notice));

        // Status bar: a live clock.
        let status_timer = Rc::new(slint::Timer::default());
        {
            let (screen, zoom, storage) = (screen.clone(), zoom.clone(), storage.clone());
            let interval = Duration::from_secs(1);
            status_timer.start(slint::TimerMode::Repeated, interval, move || {
                if let Some(window) = screen.window() {
                    show_time(&window, &storage);
                    // When the system changes its scale factor, Slint does not say so.
                    zoom.fit(&window);
                    if let Some(error) = storage.failure() {
                        set(&window, "notice", shared(&(texts.not_kept)(&error)));
                    }
                }
            });
        }

        let is_booting = booting.borrow().is_some();
        if !is_booting {
            // The initial frame is drawn before the window is shown.
            session.begin_scan();
            window.window().set_fullscreen(setup.display.fullscreen);
            window.show().context("showing the window")?;
            let zoom = zoom.clone();
            zoom::when_open(&window, move |window| zoom.fit(window));
        }
        // The games of a sample are not there to be played.
        let is_sample = dirs.sample.is_some();
        let hooks = {
            let (session, screen, input) = (session.clone(), screen.clone(), input.clone());
            let (combo, mappings) = (combo.clone(), storage.gamepads.clone());
            move || trial::run(session, input, screen, combo, mappings)
        };
        let appearance = Appearance::new(
            (session.clone(), storage.clone(), screen),
            Box::new(connect),
            (window, zoom, artwork.clone()),
            (look, shown, editable),
        );
        let frontend = Frontend::new(
            dirs,
            session.clone(),
            storage.clone(),
            input.clone(),
            (appearance, own_screen.clone()),
            Rc::new(supervisor()),
        );
        // Gamepads: poll them ~60x/s and feed the same queue
        // the keyboard uses, ticking only when a button produced a nav event.
        let gamepad_timer = Rc::new(slint::Timer::default());
        {
            let gamepad_session = session.clone();
            let (input, booting) = (input.clone(), booting.clone());
            let (frontend, combo) = (frontend.clone(), combo.clone());
            gamepad_timer.start(slint::TimerMode::Repeated, POLL_EVERY, move || {
                let any = input.update();
                combo.set(input.active());
                frontend.follow_gamepads();
                frontend.follow_window();
                gamepad_session.sounds().update();
                if booting.borrow().is_none() {
                    gamepad_session.play_music();
                    frontend.follow_idle();
                }
                if !any {
                    return;
                }
                if let Some(boot) = &*booting.borrow() {
                    input.take().into_iter().for_each(|nav| boot.press(nav));
                } else {
                    gamepad_session.tick();
                }
            });
        }

        let handoff = (!is_sample).then(|| {
            Handoff::new(
                (Rc::new(supervisor()), own_screen),
                (session.clone(), frontend.clone(), storage.clone()),
                (input.clone(), combo, gamepad_timer.clone()),
            )
        });
        if !is_sample {
            frontend.drop_gamescope();
        }
        if !is_sample && std::env::var_os("HUB_DESKTOP_NO_INSTALLS").is_none() {
            frontend.begin_installs();
            let is_new = !storage.settings.borrow().had_first_start();
            if is_new && own_screen::is_all_there_is() {
                session.open_first_start();
            }
        }

        // The settings show some of what a scan finds.
        let refresh = frontend.refresher();
        if is_booting {
            frontend.scans().follow(scan, setup.lookups, refresh);
            finish_boot(booting, frontend.clone(), artwork.clone(), started, hooks);
        } else {
            let after = move || {
                refresh();
                hooks();
            };
            frontend.scans().follow(scan, setup.lookups, after);
        }
        Ok(Self {
            storage,
            frontend,
            session,
            artwork,
            input,
            timers: [status_timer, gamepad_timer],
            handoff,
        })
    }
}

/// Replaces the boot screen by the main window once Hub is ready, or once waiting is no
/// longer worth it, and then does `after`.
fn finish_boot(
    booting: Booting,
    frontend: Rc<Frontend>,
    artwork: Rc<Artwork>,
    started: Instant,
    after: impl FnOnce() + 'static,
) {
    let mut after = Some(after);
    let mut preloaded = false;
    let mut snapshot = std::env::var("HUB_DESKTOP_SNAPSHOT_BOOT").ok();
    let timer = Rc::new(slint::Timer::default());
    let this = timer.clone();
    timer.start(slint::TimerMode::Repeated, CHECK_READY_EVERY, move || {
        if let Some(boot) = &*booting.borrow() {
            if let Some(path) = snapshot.take() {
                trial::write_snapshot(boot.window(), &path);
            }
            let stage = frontend.scans().waiting_for().or_else(|| {
                if !preloaded {
                    // The main window will be as large as this one.
                    artwork.set_scale(boot.window().window().scale_factor());
                    artwork.preload();
                    preloaded = true;
                }
                artwork.is_loading().then_some(Stage::Artwork)
            });
            if stage.is_some_and(|stage| boot.wait_for(stage)) {
                return;
            }
            tracing::info!(elapsed = ?started.elapsed(), waiting_for = ?stage, "opening the main window");
            let shown = Rc::new(RefCell::new(boot.window().clone_strong()));
            if let Err(error) = reload::take_over(&shown, frontend.appearance().window()) {
                tracing::error!("cannot open the main window: {error:#}");
                let _ = slint::quit_event_loop();
            }
            frontend.appearance().fit();
        }
        this.stop();
        booting.replace(None);
        if let Some(after) = after.take() {
            after();
        }
    });
}

/// Shows what time it is, in the way that is set.
pub fn show_time(window: &ComponentInstance, storage: &Storage) {
    let style = storage.settings.borrow().time();
    let (now, texts) = (when::now(style.zone), storage.texts());
    set(window, "status-time", shared(&style.bar_time(&now, texts)));
    set(window, "status-date", shared(&style.bar_date(&now, texts)));
}
