//! What the settings tab changes while Hub runs (ADR-0020).
//!
//! A change is applied and sent to the database, and the settings tab is given what is
//! in effect afterwards.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::time::{Duration, Instant};

use hub_browser::Browser;
use hub_core::language::MessageTexts;
use hub_core::{
    BiosQuestion, BiosStage, ContentKind, Core, DisplayRequest, Drive, DriverRequest, Edit,
    Emulator, Field, Files, GameSettings, Group, InputStyle, KeptItem, Lack, Layout, Match,
    NetworkRequest, Preferences, RETROARCH, Scope, Secret, Service, SettingsRequest, Target,
    Upkeep,
};
use hub_display::images::own::OwnImages;
use hub_display::theme::look::default_theme;
use hub_display::window::front;
use hub_input::Assigned;
use hub_installer::{Change, Codec, End, Installer, Outcome};
use hub_netmgr::News;
use hub_players::compositor::Said;
use hub_players::emulator::Emulators;
use hub_players::mpv;
use hub_players::photo::{self, PhotoViewer};
use hub_store::Settings;
use hub_traits::{LaunchPlan, Supervisor};
use slint_interpreter::ComponentHandle;

use crate::LOOK_EVERY;
use crate::app::show_time;
use crate::appearance::Appearance;
use crate::captures::Captures;
use crate::config::{Config, ConfigCommand, Setting};
use crate::connections::Connections;
use crate::dirs::Dirs;
use crate::displays::Displays;
use crate::drivers::Drivers;
use crate::first_installs::FirstInstalls;
use crate::folders;
use crate::handoff::now;
use crate::hardware;
use crate::http::DesktopHttp;
use crate::input::SharedInput;
use crate::key_and_mouse::KeysAndMouse;
use crate::lookups::Lookups;
use crate::overlay_key::OverlayKey;
use crate::own_screen::{self, OwnScreen};
use crate::power;
use crate::programs::own_program;
use crate::scans::Scans;
use crate::session::{Scan, Session};
use crate::setup::Setup;
use crate::storage::Storage;
use crate::system_sound::{self, SystemSound};
use crate::system_update;
use crate::thumbnails::Thumbnails;

thread_local! {
    /// The one there is, for what another thread has to say to it.
    static FRONTEND: RefCell<Weak<Frontend>> = const { RefCell::new(Weak::new()) };
}

/// Does what the settings tab asks for, mostly by handing it on to the part it is about.
pub struct Frontend {
    dirs: Dirs,
    session: Rc<Session>,
    storage: Rc<Storage>,
    input: SharedInput,
    /// How far asking for the buttons of a gamepad is, as it is shown.
    assigning: RefCell<Option<Vec<bool>>>,
    /// Whether the interface shows that something is to be pressed.
    hearing: Cell<bool>,
    /// Whether the settings say that the window fills the screen.
    fullscreen: Cell<bool>,
    own_images: OwnImages,
    /// The cores RetroArch has, as of when the settings were last opened.
    cores: RefCell<Vec<Core>>,
    appearance: Rc<Appearance>,
    /// `None` if the desktop shows every window by itself.
    screen: Option<Rc<OwnScreen>>,
    scans: Rc<Scans>,
    thumbnails: Rc<Thumbnails>,
    lookups: Rc<Lookups>,
    sound: SystemSound,
    connections: Connections,
    keys_and_mouse: Rc<KeysAndMouse>,
    displays: Displays,
    installer: Installer,
    /// Looks what the installer did, while it does something.
    installs_timer: slint::Timer,
    first_installs: FirstInstalls,
    /// Whether anything is installed without being asked for.
    installs_itself: Cell<bool>,
    /// Whether the network is there, and whether what broke off without it is still to be tried again.
    is_connected: Cell<bool>,
    tries_again: Cell<bool>,
    /// The one that comes with Hub, if there is one for this machine.
    browser: Option<Browser>,
    /// What mpv lacks where Hub is all there is. A desktop has its own ways to get it.
    codec: Option<Codec>,
    captures: Rc<Captures>,
    /// While the desktop asks the user whether Shift+Tab may be heard.
    overlay_key: RefCell<Option<OverlayKey>>,
    overlay_key_timer: slint::Timer,
    /// What the BIOS files are for that emulators are getting, by their ids, and what is to be
    /// said if they are not found.
    getting: RefCell<BTreeMap<String, BiosQuestion>>,
    /// Whether Hub is to start anew once it has ended.
    restarts: Cell<bool>,
    /// Whether the computer can be started again and turned off from here.
    ends_computer: Cell<bool>,
    /// What was last heard of the update of the machine, which is asked for from time to time.
    drivers: Drivers,
    system_update: RefCell<Option<system_update::News>>,
    system_update_timer: slint::Timer,
    this: Weak<Self>,
}

impl Frontend {
    /// The settings of Hub as it shows itself in `appearance`. `supervisor` starts what works
    /// in the background.
    pub fn new(
        dirs: Dirs,
        session: Rc<Session>,
        storage: Rc<Storage>,
        input: SharedInput,
        (appearance, screen): (Rc<Appearance>, Option<Rc<OwnScreen>>),
        supervisor: Rc<dyn Supervisor>,
    ) -> Rc<Self> {
        let lookups = Lookups::new(session.clone(), storage.clone(), dirs.artwork.clone());
        let covers = dirs.comic_covers.clone();
        let viewer = PhotoViewer::new(own_program(photo::PROGRAM));
        let thumbnails = Thumbnails::new(
            appearance.artwork().clone(),
            supervisor.clone(),
            // It has mpv take those of videos.
            mpv::with_codec(viewer.thumbnails_plan(), &dirs.codecs),
            dirs.thumbnails.clone(),
        );
        let made = (supervisor, thumbnails.clone());
        let scans = Scans::new(session.clone(), lookups.clone(), made, covers);
        let sound = SystemSound::open(own_screen::is_all_there_is(), || {
            let _ = slint::invoke_from_event_loop(|| {
                if let Some(frontend) = FRONTEND.with_borrow(Weak::upgrade) {
                    frontend.follow_sound();
                }
            });
        });
        sound.keep(storage.settings.borrow().output());
        let connections = Connections::open(|news| {
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(frontend) = FRONTEND.with_borrow(Weak::upgrade) {
                    frontend.hear_of_connections(news);
                }
            });
        });
        let emulators = session.players().emulators.clone();
        let http = Arc::new(DesktopHttp::new());
        let browser = Browser::new(dirs.browser.clone(), http.clone());
        let codec = own_screen::is_all_there_is()
            .then(|| Codec::new(dirs.codecs.clone(), http.clone()))
            .flatten();
        let installer = Installer::new(dirs.emulators.clone(), emulators, http);
        let first_installs = FirstInstalls::new(storage.clone());
        let captures = Captures::new(
            session.clone(),
            storage.clone(),
            input.clone(),
            dirs.captures.clone(),
        );
        let frontend = Rc::new_cyclic(|this| Self {
            own_images: OwnImages::new(dirs.own_images.clone()),
            dirs,
            session,
            storage,
            input,
            assigning: RefCell::default(),
            hearing: Cell::default(),
            fullscreen: Cell::new(false),
            cores: RefCell::default(),
            appearance,
            keys_and_mouse: KeysAndMouse::new(screen.clone()),
            displays: Displays::new(screen.clone()),
            screen,
            scans,
            thumbnails,
            lookups,
            sound,
            connections,
            installer,
            installs_timer: slint::Timer::default(),
            first_installs,
            installs_itself: Cell::default(),
            is_connected: Cell::default(),
            tries_again: Cell::default(),
            browser,
            codec,
            captures,
            overlay_key: RefCell::default(),
            overlay_key_timer: slint::Timer::default(),
            getting: RefCell::default(),
            restarts: Cell::default(),
            ends_computer: Cell::default(),
            drivers: Drivers::look(),
            system_update: RefCell::default(),
            system_update_timer: slint::Timer::default(),
            this: this.clone(),
        });
        let this = frontend.this.clone();
        frontend.session.on_settings(move |request| {
            let this = this.clone();
            // Later, as this can be running in a callback of the very window that
            // the request replaces.
            slint::Timer::single_shot(Duration::ZERO, move || {
                if let Some(frontend) = this.upgrade() {
                    frontend.handle(request);
                }
            });
        });
        let this = frontend.this.clone();
        frontend.session.on_looking(move |looking| {
            if let Some(frontend) = this.upgrade() {
                frontend.connections.services().look(looking);
            }
        });
        let this = frontend.this.clone();
        frontend.session.on_lacking(move |question| {
            if let Some(frontend) = this.upgrade() {
                let folders = frontend.setup().roots.games;
                frontend.get_bios(question, BiosStage::Missing, folders);
            }
        });
        frontend.appearance.on_reloaded(frontend.refresher());
        frontend.refresh();
        frontend.keys_and_mouse.look(frontend.refresher());
        power::look(|| {
            let _ = slint::invoke_from_event_loop(|| {
                if let Some(frontend) = FRONTEND.with_borrow(Weak::upgrade) {
                    frontend.ends_computer.set(true);
                    frontend.refresh();
                }
            });
        });
        if own_screen::is_all_there_is() {
            frontend.follow_system_update();
        }
        FRONTEND.set(frontend.this.clone());
        frontend
    }

    /// Whether the user wants Hub to start anew once it has ended.
    pub fn restarts(&self) -> bool {
        self.restarts.get()
    }

    /// Has Hub start anew.
    fn restart(&self) {
        self.restarts.set(true);
        let _ = slint::quit_event_loop();
    }

    /// The window and its themes.
    pub fn appearance(&self) -> &Appearance {
        &self.appearance
    }

    /// What makes pictures and videos of the screen.
    pub fn captures(&self) -> &Captures {
        &self.captures
    }

    /// The scan that runs, and what comes after it.
    pub fn scans(&self) -> &Scans {
        &self.scans
    }

    /// The small pictures of photos.
    pub fn thumbnails(&self) -> &Thumbnails {
        &self.thumbnails
    }

    /// What the settings come down to now.
    fn setup(&self) -> Setup {
        Setup::new(&self.storage.settings.borrow(), &self.dirs.default_roots)
    }

    fn texts(&self) -> &'static MessageTexts {
        &self.storage.texts().messages
    }

    /// Supplies the settings tab with what is in effect, for a part that changed that later.
    pub fn refresher(&self) -> impl Fn() + 'static {
        let this = self.this.clone();
        move || {
            if let Some(frontend) = this.upgrade() {
                frontend.refresh();
            }
        }
    }

    /// Has the desktop ask the user whether Shift+Tab may open the overlay, and keeps the answer.
    fn ask_for_overlay_key(&self) {
        let key = OverlayKey::ask(self.storage.texts());
        self.overlay_key.replace(Some(key));
        let this = self.this.clone();
        let look = move || {
            if let Some(frontend) = this.upgrade() {
                frontend.follow_overlay_key();
            }
        };
        let repeated = slint::TimerMode::Repeated;
        self.overlay_key_timer.start(repeated, LOOK_EVERY, look);
    }

    fn follow_overlay_key(&self) {
        let answer = self.overlay_key.borrow().as_ref().map(OverlayKey::answer);
        let Some(Some(allowed)) = answer else {
            return;
        };
        // It is heard only while something plays.
        self.overlay_key.take();
        self.overlay_key_timer.stop();
        self.storage.settings.borrow_mut().set_overlay_key(allowed);
        if !allowed {
            let notice = self.storage.texts().messages.no_overlay_key;
            self.session.set_notice(notice);
        }
        self.refresh();
    }

    fn handle(&self, request: SettingsRequest) {
        let settings = || self.storage.settings.borrow_mut();
        let message = match request {
            SettingsRequest::Refresh => {
                self.cores.replace(self.session.players().retroarch.cores());
                String::new()
            }
            SettingsRequest::Theme(kind, name) => self.appearance.change_theme(kind, &name),
            SettingsRequest::ThemeField(kind, name, value) => {
                self.appearance.change_field(kind, &name, &value)
            }
            SettingsRequest::ResetTheme(kind) => {
                let layout = settings().layout();
                if let Some(mut layout) = layout {
                    layout.tabs.retain(|(tab, _)| *tab != kind);
                    settings().set_layout(&layout);
                }
                self.appearance.reset_theme(kind)
            }
            SettingsRequest::Browse(files, folder) => self.browse(files, folder),
            SettingsRequest::Folders(of, folders) => {
                let changed = settings().set_folders(of, folders.as_deref());
                match changed {
                    Ok(()) => self.rescan(),
                    Err(error) => (self.texts().nothing_changed)(&error),
                }
            }
            SettingsRequest::PcGames(games) => {
                let changed = settings().set_pc_games(&games);
                match changed {
                    Ok(()) => self.rescan(),
                    Err(error) => (self.texts().nothing_changed)(&error),
                }
            }
            SettingsRequest::Rescan => self.rescan(),
            SettingsRequest::OpenFiles => {
                let roots = self.setup().roots;
                self.session.open_files(roots.content().cloned().collect());
                String::new()
            }
            SettingsRequest::Codec(on) => {
                settings().set_codec(on);
                self.follow_codec()
            }
            SettingsRequest::TakeOut(drive) => {
                self.connections.services().take_out(drive);
                String::new()
            }
            SettingsRequest::UpdateSystem(request) => match system_update::ask(request) {
                Ok(()) => String::new(),
                Err(error) => {
                    tracing::warn!(%error, ?request, "the system was not updated");
                    (self.texts().no_update)(&error)
                }
            },
            SettingsRequest::Drivers(request) => self.see_to_drivers(request),
            SettingsRequest::OpenBrowser => {
                let plan = self.browser.as_ref().and_then(Browser::launch_plan);
                if let Some(plan) = plan {
                    self.session.open_program(hub_browser::NAME, plan);
                }
                String::new()
            }
            SettingsRequest::InstallBrowser => {
                if let Some(browser) = &self.browser {
                    browser.install(now());
                    self.watch_installs();
                }
                String::new()
            }
            SettingsRequest::RemoveBrowser { with_data } => {
                let browser = self.browser.as_ref();
                match browser.map_or(Ok(()), |browser| browser.remove(with_data)) {
                    Ok(()) => String::new(),
                    Err(error) => (self.texts().nothing_changed)(&error),
                }
            }
            SettingsRequest::Online(online) => {
                settings().set_online(online);
                self.apply_online();
                String::new()
            }
            SettingsRequest::Key(service, key) => {
                let key = key.as_ref().map(|Secret(key)| key.as_str());
                settings().set_key(service, key);
                self.apply_online();
                String::new()
            }
            // Refreshing applies these.
            SettingsRequest::Language(language) => {
                settings().set_language(language);
                String::new()
            }
            SettingsRequest::EndFirstStart => {
                settings().end_first_start();
                String::new()
            }
            SettingsRequest::Size(size) => {
                settings().set_size(size);
                String::new()
            }
            SettingsRequest::Accent(accent) => {
                settings().set_accent(accent);
                String::new()
            }
            SettingsRequest::Time(time) => {
                settings().set_time(time);
                String::new()
            }
            SettingsRequest::Volumes(volumes) => {
                settings().set_volumes(volumes);
                String::new()
            }
            SettingsRequest::Music(place, music) => {
                let changed = settings().set_music(place, &music);
                changed.map_or_else(
                    |error| (self.texts().nothing_changed)(&error),
                    |()| String::new(),
                )
            }
            SettingsRequest::AssignButtons(id) => {
                self.input.borrow_mut().assign(id, Instant::now());
                String::new()
            }
            SettingsRequest::ResetButtons(id) => {
                let model = self.input.borrow_mut().reset(id);
                if let Some(model) = model {
                    self.storage.store.set_gamepad_mapping(&model, None);
                }
                String::new()
            }
            SettingsRequest::Hear => {
                self.input.borrow_mut().hear(Instant::now());
                String::new()
            }
            SettingsRequest::Fullscreen(fullscreen) => {
                settings().set_fullscreen(fullscreen);
                self.fill(fullscreen);
                String::new()
            }
            SettingsRequest::Restart => {
                self.restart();
                String::new()
            }
            SettingsRequest::EndComputer(ending) => {
                match power::end(ending) {
                    Ok(()) => {
                        let _ = slint::quit_event_loop();
                    }
                    // It was not asked for in the settings.
                    Err(error) => {
                        let message = (self.texts().computer_stays)(&error);
                        self.session.set_notice(&message);
                    }
                }
                String::new()
            }
            SettingsRequest::OverlayKey(on) => {
                // On its own screen Hub hears it, and nobody has to allow that.
                if on && self.screen.is_none() {
                    self.ask_for_overlay_key();
                } else {
                    settings().set_overlay_key(on);
                }
                String::new()
            }
            SettingsRequest::DeleteCapture(path) => match self.captures.delete(&path) {
                Ok(()) => String::new(),
                Err(error) => (self.texts().nothing_changed)(&error),
            },
            SettingsRequest::Layout(layout) => {
                settings().set_layout(&layout);
                String::new()
            }
            SettingsRequest::Game(scope, settings) => self.set_up_games(scope, settings),
            SettingsRequest::Emulator(emulator) => self.keep_emulator(emulator),
            SettingsRequest::RemoveEmulator { id, with_saves } => {
                self.remove_emulator(&id, with_saves)
            }
            SettingsRequest::UpdateEmulator(id) => {
                let folders = self.setup().roots.games;
                let there = self.emulator(&id);
                self.installer.update(&id, there.as_ref(), folders);
                self.watch_installs();
                // From here on it is the user's.
                self.first_installs.leave(&id, false);
                self.install_next();
                String::new()
            }
            SettingsRequest::BiosFolder(question, folder) => {
                self.get_bios(question, BiosStage::NotThere, vec![folder]);
                String::new()
            }
            SettingsRequest::OpenEmulator(id) => {
                self.session.open_emulator(&id);
                String::new()
            }
            SettingsRequest::Comic(scopes, settings) => {
                let item = scopes.first().and_then(|scope| self.item_of(scope));
                self.storage.store.set_comics(&scopes, item, &settings);
                let mut players = self.storage.players.borrow_mut();
                for scope in scopes {
                    players.set_comics(scope, settings);
                }
                String::new()
            }
            SettingsRequest::PhotoMode(mode) => {
                self.storage.store.set_photo_mode(mode);
                self.storage.players.borrow_mut().photo_mode = mode;
                String::new()
            }
            SettingsRequest::Idle(idle) => {
                settings().set_idle(&idle);
                String::new()
            }
            SettingsRequest::Listening(scopes, settings) => {
                let item = scopes.first().and_then(|scope| self.item_of(scope));
                self.storage.store.set_music(&scopes, item, &settings);
                let mut players = self.storage.players.borrow_mut();
                for scope in scopes {
                    players.set_music(scope, settings.clone());
                }
                String::new()
            }
            SettingsRequest::Watching(scopes, settings) => {
                let item = scopes.first().and_then(|scope| self.item_of(scope));
                self.storage.store.set_videos(&scopes, item, &settings);
                let mut players = self.storage.players.borrow_mut();
                for scope in scopes {
                    players.set_videos(scope, settings.clone());
                }
                String::new()
            }
            SettingsRequest::Output(output) => {
                settings().set_output(output);
                self.play_at_chosen();
                String::new()
            }
            SettingsRequest::SystemVolume(percent) => {
                let output = settings().output();
                self.sound.set_volume(output.as_ref(), percent);
                String::new()
            }
            SettingsRequest::SystemMuted(on) => {
                let output = settings().output();
                self.sound.set_muted(output.as_ref(), on);
                String::new()
            }
            SettingsRequest::Microphone(node) => {
                self.sound.record_from(&node);
                String::new()
            }
            SettingsRequest::MicrophoneVolume(percent) => {
                self.sound.set_record_volume(percent);
                String::new()
            }
            SettingsRequest::Network(NetworkRequest::SignIn) => self.sign_in(),
            SettingsRequest::Network(request) => {
                self.connections.services().network(request);
                String::new()
            }
            SettingsRequest::Bluetooth(request) => {
                self.connections.services().bluetooth(request);
                String::new()
            }
            SettingsRequest::Keyboard(style) => {
                settings().set_keyboard(style);
                String::new()
            }
            SettingsRequest::Mouse(style) => {
                settings().set_mouse(style);
                String::new()
            }
            SettingsRequest::Display(request) => {
                match request {
                    DisplayRequest::Set(choice) => settings().set_displays(choice),
                    DisplayRequest::Try(choice) => self.displays.try_out(choice),
                    DisplayRequest::Keep => settings().set_displays(self.displays.tried()),
                    DisplayRequest::Back => self.displays.go_back(),
                }
                String::new()
            }
            SettingsRequest::Gamepads(style) => {
                settings().set_gamepads(style);
                String::new()
            }
            SettingsRequest::Edit(target, field, edit) => self.edit(&target, field, edit),
            SettingsRequest::Candidates(question) => {
                self.lookups.ask(question);
                String::new()
            }
            SettingsRequest::Match(target, service, to) => {
                self.set_match(&target, service, to);
                String::new()
            }
            SettingsRequest::MarkFinished(id, finished) => {
                self.session.mark_finished(id, finished);
                String::new()
            }
            SettingsRequest::Hide(id) => {
                if let Some(item) = self.session.kept(id) {
                    self.storage.store.hide(item.clone());
                    self.storage.hidden.borrow_mut().hide(item);
                    self.show_hidden();
                }
                String::new()
            }
            SettingsRequest::Collection(change) => {
                for gone in self.session.change_own(&change) {
                    self.forget(&gone);
                }
                String::new()
            }
            SettingsRequest::Show(id) => {
                self.storage.store.show(id);
                self.storage.hidden.borrow_mut().show(id);
                self.show_hidden();
                // It was left out of this too.
                self.lookups.start();
                String::new()
            }
        };
        self.refresh();
        if !message.is_empty() {
            self.session.set_settings_message(message);
        }
    }

    /// Does what `command` says about the settings, and has it count at once. Returns what to
    /// print.
    pub fn configure(&self, command: &ConfigCommand) -> anyhow::Result<String> {
        let themes = |settings: &Settings| {
            ContentKind::ALL.map(|kind| settings.theme(kind).map(String::from))
        };
        let before = themes(&self.storage.settings.borrow());
        let config = Config {
            storage: &self.storage,
            dirs: &self.dirs,
            sound: &self.sound,
        };
        let done = config.run(command)?;
        let mut failures = Vec::new();
        let (mut scans, mut looks_up) = (false, false);
        for setting in &done.set {
            match setting {
                Setting::Folders(_) => scans = true,
                Setting::Online | Setting::Key(_) => looks_up = true,
                Setting::Output => self.play_at_chosen(),
                Setting::Fullscreen => {
                    let fullscreen = self.setup().display.fullscreen;
                    self.fill(fullscreen);
                }
                Setting::Theme(kind) => {
                    let theme = self
                        .storage
                        .settings
                        .borrow()
                        .theme(*kind)
                        .map(String::from);
                    let theme = theme.unwrap_or_else(|| default_theme(*kind).into());
                    let failure = self.appearance.change_theme(*kind, &theme);
                    if !failure.is_empty() {
                        let old = before[*kind as usize].as_deref();
                        let mut settings = self.storage.settings.borrow_mut();
                        settings.set_theme(*kind, old.unwrap_or_else(|| default_theme(*kind)));
                        failures.push(failure);
                    }
                }
                // Refreshing applies these.
                _ => {}
            }
        }
        if looks_up {
            self.apply_online();
        }
        if scans {
            failures.push(self.rescan());
        }
        self.refresh();
        self.storage.store.settle();
        failures.extend(self.storage.failure());
        failures.retain(|failure| !failure.is_empty());
        anyhow::ensure!(failures.is_empty(), failures.join(" "));
        Ok(done.text)
    }

    /// Scans the folders, as what is in them may have changed. One that is being done may have
    /// seen what was there before, and is dropped.
    pub fn scan_anew(&self) {
        let failure = self.rescan();
        self.refresh();
        if !failure.is_empty() {
            self.session.set_notice(&failure);
        }
    }

    /// Scans the folders, unless that is being done.
    pub fn scan(&self) -> Result<(), String> {
        if self.scans.is_running() {
            return Ok(());
        }
        let failure = self.rescan();
        self.refresh();
        if failure.is_empty() {
            Ok(())
        } else {
            Err(failure)
        }
    }

    fn is_fullscreen(&self) -> bool {
        match &self.screen {
            Some(screen) => screen.fills(),
            None => self.appearance.window().window().is_fullscreen(),
        }
    }

    /// Has Hub fill the screen, or not.
    fn fill(&self, on: bool) {
        match &self.screen {
            Some(screen) => screen.fill(on),
            None => self.appearance.window().window().set_fullscreen(on),
        }
    }

    /// Has the settings say whether the window fills the screen. The system decides on that some
    /// time after it was asked, and can change it by itself.
    pub fn follow_window(&self) {
        if self.is_fullscreen() != self.fullscreen.get() {
            self.refresh();
        }
    }

    /// Shows photos once nobody has used Hub for as long as the user wants. To be called often while no
    /// player has the screen.
    pub fn follow_idle(&self) {
        let Some(after) = self.session.idle_after() else {
            return;
        };
        let has_focus = match &self.screen {
            Some(screen) => screen.has_focus(),
            None => front::has_focus(&self.appearance.window()),
        };
        if !has_focus {
            // They do something else on this computer.
            self.input.note_use();
        } else if self.input.unused_for() >= after {
            self.input.note_use();
            self.session.show_idle();
        }
    }

    /// Shows what became of the gamepads: which there are, and how far asking for the buttons
    /// of one is. What was assigned is stored, and so is what was pressed for the button of a
    /// console.
    pub fn follow_gamepads(&self) {
        let (given, assigned, changed, hearing, heard) = {
            let mut input = self.input.borrow_mut();
            (
                input.assigning(),
                input.take_assigned(),
                input.take_changed(),
                input.is_hearing(),
                input.take_heard(),
            )
        };
        if let Some(Assigned { guid, mapping }) = assigned {
            let store = &self.storage.store;
            store.set_gamepad_mapping(&guid, Some(&mapping));
        }
        if *self.assigning.borrow() != given {
            self.session.set_assigning(given.clone());
            self.assigning.replace(given);
        }
        if self.hearing.replace(hearing) != hearing {
            self.session.set_hearing(hearing);
        }
        if let Some(request) = heard.and_then(|pressed| self.session.heard(pressed)) {
            self.handle(request);
        } else if changed {
            self.refresh();
        }
    }

    /// What there is to keep about the item `scope` is, if it is one.
    fn item_of(&self, scope: &Scope) -> Option<KeptItem> {
        match scope {
            Scope::Item(id) => self.session.kept(*id),
            Scope::Kind(_) | Scope::Group(_) => None,
        }
    }

    /// Has everything come out where the user wants it now.
    fn play_at_chosen(&self) {
        let chosen = self.storage.settings.borrow().output();
        // A command only says what it is called.
        let known = chosen.as_ref().and_then(|one| self.sound.renewed(one));
        if known.is_some() {
            self.storage.settings.borrow_mut().set_output(known.clone());
        }
        self.sound.play_at(known.or(chosen));
        self.session.follow_output();
    }

    /// Goes by what is new about the sound of the system.
    fn follow_sound(&self) {
        let chosen = self.storage.settings.borrow().output();
        let known = chosen.and_then(|chosen| self.sound.renewed(&chosen));
        if known.is_some() {
            self.storage.settings.borrow_mut().set_output(known.clone());
            self.sound.keep(known);
            self.session.follow_output();
        }
        self.refresh();
    }

    /// Shows what is new about networks and Bluetooth.
    fn hear_of_connections(&self, news: News) {
        let before = self.connections.drives();
        let message = self.connections.hear(news, self.storage.texts());
        let (network, bluetooth) = (self.connections.network(), self.connections.bluetooth());
        let is_connected = network
            .as_ref()
            .is_some_and(|network| network.is_connected());
        let drives = self.connections.drives();
        self.follow_drives(&before, &drives);
        self.session.set_connections(network, bluetooth, drives);
        if !self.is_connected.replace(is_connected) && is_connected {
            self.tries_again.set(true);
            self.try_again();
        }
        if let Some(message) = message {
            self.session.say_about_connections(&message);
        }
    }

    /// Shows how far the update of the machine is, now and later.
    fn follow_system_update(&self) {
        let this = self.this.clone();
        let look = move || {
            if let Some(frontend) = this.upgrade() {
                frontend.hear_of_system_update(system_update::look());
                if frontend.drivers.follow() {
                    frontend.refresh();
                }
            }
        };
        look();
        let repeated = slint::TimerMode::Repeated;
        self.system_update_timer.start(repeated, LOOK_EVERY, look);
    }

    fn hear_of_system_update(&self, news: Option<system_update::News>) {
        let before = self.system_update.replace(news.clone());
        if before == news {
            return;
        }
        let update = news.as_ref().map(|news| news.update.clone());
        self.session.set_system_update(update);
        if before.is_none() && news.is_some_and(|news| news.went_back) {
            self.session
                .set_notice(self.storage.texts().settings.went_back);
        }
    }

    /// Does what the user wants about drivers. Returns what to tell them.
    fn see_to_drivers(&self, request: DriverRequest) -> String {
        let done = match request {
            DriverRequest::Ask => {
                self.session.ask_for_drivers();
                Ok(())
            }
            // Either way the user has answered, and is not asked again if the machine goes back to what it was.
            DriverRequest::Install | DriverRequest::Refuse => {
                let missing = self.drivers.shown(&self.storage.settings.borrow()).missing;
                self.storage.settings.borrow_mut().refuse(&missing);
                match request {
                    DriverRequest::Install => self.drivers.install(&missing),
                    _ => Ok(()),
                }
            }
        };
        match done {
            Ok(()) => String::new(),
            Err(error) => {
                tracing::warn!(%error, "no drivers were installed");
                (self.texts().no_update)(&error)
            }
        }
    }

    /// Looks for content again if folders of the library are on a drive that came or went.
    fn follow_drives(&self, before: &[Drive], now: &[Drive]) {
        let folders = |drives: &[Drive]| -> HashSet<PathBuf> {
            let folders = drives.iter().flat_map(|drive| drive.folders.clone());
            folders.collect()
        };
        let (before, now) = (folders(before), folders(now));
        if before == now {
            return;
        }
        let roots = self.setup().roots;
        let is_on = |root: &PathBuf| {
            before
                .symmetric_difference(&now)
                .any(|at| root.starts_with(at))
        };
        if roots.content().any(is_on) {
            self.rescan();
        }
    }

    /// Takes in what the compositor `said` about displays.
    pub fn hear_of_displays(&self, said: Said) {
        if self.displays.hear(said) {
            self.captures.end_video();
        }
        let choice = self.storage.settings.borrow().displays();
        self.session.set_displays(self.displays.there(choice));
    }

    /// Goes to the graphics card that has the display to show on, if that is another one and nothing is
    /// played.
    pub fn follow_display(&self) {
        let goes = self.displays.is_elsewhere() && !self.session.is_playing();
        if goes && !self.restarts() {
            tracing::info!("the display is at another graphics card");
            self.restart();
        }
    }

    /// Opens the page that the network wants to be seen before anything else, in the browser that
    /// comes with Hub. Returns what to tell the user.
    fn sign_in(&self) -> String {
        let page = self
            .connections
            .network()
            .and_then(|network| network.sign_in);
        // Nothing else that begins the way of an option.
        let page = page.filter(|page| page.starts_with("http"));
        let plan = self.browser.as_ref().and_then(Browser::launch_plan);
        match (page, plan) {
            (Some(page), Some(plan)) => {
                self.session.open_program(hub_browser::NAME, plan.arg(page));
                String::new()
            }
            (Some(_), None) => self.storage.texts().network.no_browser.into(),
            (None, _) => String::new(),
        }
    }

    /// The emulator with this id, if there is one.
    fn emulator(&self, id: &str) -> Option<Emulator> {
        let emulators = self.storage.emulators.borrow();
        emulators.iter().find(|emulator| emulator.id == id).cloned()
    }

    /// Stores an emulator, in place of the one with the same id.
    fn keep_emulator(&self, emulator: Emulator) -> String {
        if let Err(error) = self.storage.store.set_emulator(&emulator) {
            return (self.texts().nothing_changed)(&error);
        }
        let mut emulators = self.storage.emulators.borrow_mut();
        emulators.retain(|other| other.id != emulator.id);
        emulators.push(emulator);
        // As they are read from the store.
        emulators.sort_by_cached_key(|emulator| {
            (emulator.name.to_ascii_lowercase(), emulator.id.clone())
        });
        String::new()
    }

    /// Forgets an emulator, and deletes it if Hub installed it.
    fn remove_emulator(&self, id: &str, with_saves: bool) -> String {
        let is_own = |emulator: Emulator| emulator.version.is_some();
        if self.emulator(id).is_some_and(is_own)
            && let Err(error) = self.installer.remove(id, with_saves)
        {
            return (self.texts().nothing_changed)(&error);
        }
        self.storage.store.remove_emulator(id);
        let mut emulators = self.storage.emulators.borrow_mut();
        emulators.retain(|emulator| emulator.id != id);
        self.storage.players.borrow_mut().forget_emulator(id);
        self.first_installs.leave(id, false);
        self.install_next();
        String::new()
    }

    /// Deletes what a Hub before had installed to play games for the PC, which play themselves now
    /// (ADR-0089). The user may have added the same program, and that is theirs.
    pub fn drop_gamescope(&self) {
        const GAMESCOPE: &str = "gamescope";
        let is_own = |emulator: Emulator| emulator.version.is_some();
        if self.emulator(GAMESCOPE).is_some_and(is_own) {
            // It never saved anything there.
            let failed = self.remove_emulator(GAMESCOPE, true);
            if !failed.is_empty() {
                tracing::warn!(failed, "gamescope stays");
            }
            self.refresh();
        }
    }

    /// Installs what is to be there without being asked for, one after the other.
    pub fn begin_installs(&self) {
        self.installs_itself.set(true);
        self.install_all();
    }

    /// Gets the codec if it is wanted, and else deletes it.
    fn follow_codec(&self) -> String {
        let Some(codec) = &self.codec else {
            return String::new();
        };
        if self.storage.settings.borrow().has_codec() {
            codec.get();
            return String::new();
        }
        let removed = codec.remove();
        removed.map_or_else(
            |error| (self.texts().nothing_changed)(&error),
            |()| String::new(),
        )
    }

    /// Once the network is there, tries again what broke off without it, after what goes on now.
    fn try_again(&self) {
        let is_busy = self.installer.is_busy()
            || self.browser.as_ref().is_some_and(Browser::is_busy)
            || self.first_installs.current().is_some();
        if self.installs_itself.get() && !is_busy && self.tries_again.take() {
            self.install_all();
        }
    }

    fn install_all(&self) {
        self.follow_codec();
        if let Some(browser) = &self.browser {
            let awaited = self.storage.settings.borrow().awaited_emulators();
            browser.begin(awaited.is_none(), now());
            self.watch_installs();
        }
        let emulators = &self.session.players().emulators;
        let offers = emulators.offers(|_| Upkeep::default()).into_iter();
        self.first_installs.begin(offers.map(|offer| offer.id));
        self.install_next();
    }

    fn install_next(&self) {
        if let Some(id) = self.first_installs.current() {
            let folders = self.setup().roots.games;
            let there = self.emulator(&id);
            self.installer.complete(&id, there.as_ref(), folders);
            self.watch_installs();
            self.refresh();
        }
    }

    /// How to open the browser over something that waits, if it is there.
    pub fn small_browser_plan(&self) -> Option<LaunchPlan> {
        self.browser.as_ref().and_then(Browser::small_launch_plan)
    }

    /// Leaves the programs that Hub installed as they are until [`resume`](Self::resume_installs),
    /// as one of them may be running.
    pub fn pause_installs(&self) {
        self.installer.pause();
        self.browser.iter().for_each(Browser::pause);
    }

    /// Goes on replacing programs.
    pub fn resume_installs(&self) {
        self.installer.resume();
        self.browser.iter().for_each(Browser::resume);
    }

    /// Stops installing, as Hub ends.
    pub fn close_installs(&self) {
        self.installer.close();
        self.browser.iter().for_each(Browser::close);
    }

    /// Looks what the installer does, for as long as that is something.
    fn watch_installs(&self) {
        let this = self.this.clone();
        let look = move || {
            if let Some(frontend) = this.upgrade() {
                frontend.follow_installs();
            }
        };
        let repeated = slint::TimerMode::Repeated;
        self.installs_timer.start(repeated, LOOK_EVERY, look);
    }

    fn follow_installs(&self) {
        // What comes of it can be a message, or the start of a game that waited.
        if self.session.is_playing() {
            return;
        }
        let change = self.browser.as_ref().and_then(Browser::changes);
        if let Some(change) = change {
            self.refresh();
            if let hub_browser::Change::Failed(error) = change {
                let message = (self.texts().not_installed)(hub_browser::NAME, &error);
                self.session.set_settings_message(message);
            }
        }
        let changes = self.installer.changes();
        if !self.installer.is_busy() && !self.browser.as_ref().is_some_and(Browser::is_busy) {
            self.installs_timer.stop();
        }
        for Change { id, end } in changes {
            self.follow_install(&id, end);
        }
        self.try_again();
    }

    /// Shows how far installing the emulator with this id is, or how it ended.
    fn follow_install(&self, id: &str, end: Option<End>) {
        let players = self.session.players();
        let name = || {
            let mut offers = players.emulators.offers(|_| Upkeep::default()).into_iter();
            let offer = offers.find(|offer| offer.id == id);
            offer.map_or_else(|| "RetroArch".into(), |offer| offer.name)
        };
        let is_over = end.is_some();
        // Nobody asked for it, so nobody is told.
        let is_quiet = self.first_installs.current().as_deref() == Some(id);
        if let Some(end) = &end
            && is_quiet
        {
            self.first_installs.leave(id, end.broke_off);
        }
        let message = match end.map(|end| end.outcome) {
            None => String::new(),
            // What is asked next says more.
            Some(Outcome::UpToDate) if !self.lacking(id).is_empty() => String::new(),
            Some(Outcome::UpToDate) => (self.texts().is_newest)(&name()),
            Some(Outcome::Failed(error)) => (self.texts().not_installed)(&name(), &error),
            Some(Outcome::Installed(version)) => {
                let there = self.emulator(id);
                let new = players.emulators.installed(id, version, there.as_ref());
                let message = new.map_or_else(String::new, |new| self.keep_emulator(new));
                if there.is_none() && message.is_empty() {
                    self.turn_on(id);
                }
                message
            }
        };
        self.refresh();
        if !message.is_empty() && !is_quiet {
            self.session.set_settings_message(message);
        }
        // A game can wait for what it got.
        if is_over && (!is_quiet || self.getting.borrow().contains_key(id)) {
            self.follow_bios(id);
        }
        if is_over && is_quiet {
            self.install_next();
        }
    }

    /// Looks for the BIOS files that `question` is about in `folders`, or downloads them. If that
    /// is of no use, `then` is said.
    fn get_bios(&self, question: BiosQuestion, then: BiosStage, folders: Vec<PathBuf>) {
        let id = question.emulator.clone();
        if question.game.is_some() {
            self.session.ask_for_bios(BiosQuestion {
                stage: BiosStage::Looking,
                ..question.clone()
            });
        }
        let question = BiosQuestion {
            stage: then,
            ..question
        };
        let systems: Vec<_> = question.lacks.iter().map(|lack| lack.system).collect();
        self.installer.supply(&id, &systems, folders);
        self.watch_installs();
        self.getting.borrow_mut().insert(id, question);
    }

    /// Starts the game that waits for the BIOS files of the emulator with this id, or asks for
    /// those that are still missing.
    fn follow_bios(&self, id: &str) {
        let getting = self.getting.borrow_mut().remove(id);
        let session = &self.session;
        let waiting = getting.map(|question| (question.stage, question.game, question.anew));
        let (stage, game, anew) = waiting.unwrap_or((BiosStage::Missing, None, false));
        let lacks = match game {
            None if !session.shows_emulator(id) => return,
            None => self.lacking(id),
            // The user did not want to wait any longer.
            Some(game) if !session.waits_for_bios(game) => return,
            Some(game) => {
                let lacking = session.lacking(id, game);
                if lacking.is_empty() {
                    session.stop_asking();
                    return session.play(game, anew);
                }
                lacking
            }
        };
        if !lacks.is_empty() {
            session.ask_for_bios(BiosQuestion {
                emulator: id.into(),
                lacks,
                game,
                anew,
                stage,
            });
        }
    }

    /// What the emulator with this id cannot play of the games there are, as it lacks a BIOS file.
    fn lacking(&self, id: &str) -> Vec<Lack> {
        let mut consoles = self.session.consoles();
        if id == RETROARCH {
            // Others have something else to play them.
            let players = self.storage.players.borrow();
            consoles.retain(|(system, _)| {
                let emulator = players.games(&Scope::all_of(*system)).emulator;
                emulator.is_none_or(|emulator| emulator == RETROARCH)
            });
        }
        let consoles = consoles.iter();
        let consoles = consoles.map(|(system, region)| (*system, region.as_deref()));
        self.session.players().emulators.needs(id).lacking(consoles)
    }

    /// How it is with the emulator with this id.
    fn upkeep(&self, id: &str) -> Upkeep {
        Upkeep {
            lacks_bios: !self.lacking(id).is_empty(),
            progress: self.installer.progress(id),
        }
    }

    /// Has the emulator with this id play the consoles that it is there for.
    fn turn_on(&self, id: &str) {
        for system in Emulators::turned_on_for(id) {
            let scope = Scope::all_of(system);
            let settings = self.storage.players.borrow().games(&scope);
            if settings.emulator.is_none() {
                let emulator = Some(id.into());
                let settings = GameSettings {
                    emulator,
                    ..settings
                };
                self.set_up_games(scope, settings);
            }
        }
    }

    /// Stores how games are started.
    fn set_up_games(&self, scope: Scope, settings: GameSettings) -> String {
        let settings = self.session.players().retroarch.portable(settings);
        let item = self.item_of(&scope);
        match self.storage.store.set_games(&scope, item, &settings) {
            Ok(()) => {
                let mut players = self.storage.players.borrow_mut();
                players.set_games(scope, settings);
                String::new()
            }
            Err(error) => (self.texts().nothing_changed)(&error),
        }
    }

    /// Stores and shows what the user entered, with a copy of an image.
    fn edit(&self, target: &Target, field: Field, edit: Option<Edit>) -> String {
        let edit = match edit {
            Some(Edit::Image(file)) => match self.own_images.take(&file) {
                Ok(copy) => Some(Edit::Image(copy)),
                Err(error) => return (self.texts().no_image)(&file.display(), &error),
            },
            edit => edit,
        };
        let store = &self.storage.store;
        match target {
            Target::Item(id) => {
                if let Some(item) = self.session.kept(*id) {
                    store.set_item_edit(&item, field, edit.as_ref());
                }
            }
            Target::Groups(groups) => store.set_group_edit(groups, field, edit.as_ref()),
        }
        let mut edits = self.storage.edits.borrow_mut();
        for before in edits.set(target, field, edit) {
            self.own_images.release(&before, &edits);
        }
        self.session.set_edits(edits.clone());
        if matches!(target, Target::Item(_)) && field.is_looked_up_by() {
            self.lookups.start();
        }
        String::new()
    }

    /// Forgets what the user said about the collection `group`, which is gone. Another could be
    /// made with its name.
    fn forget(&self, group: &Group) {
        self.session.forget_favorite(group);
        let mut settings = self.storage.settings.borrow_mut();
        if let Some(mut layout) = settings.layout() {
            layout.forget(group);
            settings.set_layout(&layout);
        }
        drop(settings);
        let target = Target::Groups(vec![group.clone()]);
        for field in Field::ALL {
            self.edit(&target, field, None);
        }
    }

    /// Shows the library without the items that are hidden now.
    fn show_hidden(&self) {
        let hidden = self.storage.hidden.borrow().clone();
        self.session.set_hidden(hidden);
    }

    /// Stores which entry of a service something is, and looks it up.
    fn set_match(&self, target: &Target, service: Service, to: Option<Match>) {
        let item = match target {
            Target::Item(id) => self.session.kept(*id),
            Target::Groups(_) => None,
        };
        let store = &self.storage.store;
        store.set_match(target, item, service, to.as_ref());
        let mut matches = self.storage.matches.borrow_mut();
        matches.set(target, service, to);
        self.session.set_matches(matches.clone());
        // This reads them too.
        drop(matches);
        self.lookups.start();
    }

    /// Scans the chosen folders again, keeping the library until done.
    fn rescan(&self) -> String {
        let setup = self.setup();
        match Scan::start(&self.dirs, setup.roots, self.storage.store.clone()) {
            Ok(scan) => {
                self.scans.follow(scan, setup.lookups, self.refresher());
                String::new()
            }
            Err(error) => {
                tracing::error!("cannot scan: {error:#}");
                (self.texts().cannot_scan)(&error)
            }
        }
    }

    /// Looks metadata up as is set now.
    fn apply_online(&self) {
        self.lookups.set(self.setup().lookups);
        // A running scan goes on to this when it is done.
        if !self.scans.is_running() {
            self.lookups.start();
        }
    }

    /// Shows a folder in the file browser, with `files`. That starts where these are, if
    /// there is such a place, and else at the user's home.
    fn browse(&self, files: Files, folder: Option<PathBuf>) -> String {
        let folder = folder.unwrap_or_else(|| match files {
            Files::Shaders if self.session.players().retroarch.shaders().is_dir() => {
                self.session.players().retroarch.shaders()
            }
            Files::Images => {
                let pictures = self.dirs.pictures.as_ref();
                pictures.unwrap_or(&self.dirs.home).clone()
            }
            Files::Music => {
                let music = self.setup().roots.music.into_iter();
                { music }
                    .find(|folder| folder.is_dir())
                    .unwrap_or_else(|| self.dirs.home.clone())
            }
            Files::Shaders | Files::None | Files::Programs => self.dirs.home.clone(),
        });
        match folders::list(&folder, files) {
            Ok(mut listing) => {
                // Nobody finds them by the folders of the system.
                if folder == self.dirs.home {
                    let drives = self.connections.drives().into_iter();
                    let folders = drives.flat_map(|drive| drive.folders);
                    listing.folders.splice(0..0, folders);
                }
                self.session.set_listing(listing);
                String::new()
            }
            Err(error) => (self.texts().cannot_open)(&folder.display(), &error),
        }
    }

    /// Puts into effect what needs no more than that, and supplies the settings tab with
    /// what is.
    pub fn refresh(&self) {
        let setup = self.setup();
        self.fullscreen.set(self.is_fullscreen());
        self.appearance.set_size(setup.display.size);
        self.appearance.set_accent(setup.accent);
        self.captures.follow_style();
        show_time(&self.appearance.window(), &self.storage);
        self.keys_and_mouse
            .follow(setup.keyboard.clone(), &setup.mouse);
        self.displays.follow(&setup.displays);
        let sounds = self.session.sounds();
        sounds.set_volumes(setup.volumes);
        let told = system_sound::told(&self.storage);
        sounds.set_speaker(self.sound.speaker(told));
        sounds.set_music(setup.music.clone());
        let keys = [
            (Service::Tmdb, &setup.lookups.tmdb_key),
            (Service::ComicVine, &setup.lookups.comicvine_key),
            (Service::Rawg, &setup.lookups.rawg_key),
        ];
        let keys = keys.into_iter().filter(|(_, key)| key.is_some());
        let keys = keys.map(|(service, _)| service).collect();
        let layout = self.storage.settings.borrow().layout();
        let layout = Layout {
            themes: Box::new(self.appearance.views()),
            ..layout.unwrap_or_else(Layout::standard)
        };
        self.session.rearrange(layout.clone());
        self.session.set_preferences(Preferences {
            themes: self.appearance.choices(),
            folders: setup.folders,
            layout,
            online: setup.lookups.online,
            keys,
            language: setup.language,
            // Not what is set: the command line and the system have a say too.
            fullscreen: self.fullscreen.get(),
            overlay_key: self.storage.settings.borrow().overlay_key(),
            size: self.appearance.size(),
            accent: setup.accent,
            time: setup.time,
            volumes: setup.volumes,
            music: setup.music,
            input: InputStyle {
                keyboard: self.screen.is_some().then_some(setup.keyboard),
                layouts: self.keys_and_mouse.layouts(),
                mouse: own_screen::is_all_there_is().then_some(setup.mouse),
                gamepads: setup.gamepads,
            },
            gamepads: self.input.borrow_mut().gamepads(),
            gone: {
                let mut chosen = self.storage.players.borrow().chosen();
                chosen.retain(|chosen| !self.session.players().retroarch.has(chosen));
                chosen
            },
            players: self.storage.players.borrow().clone(),
            cores: self.cores.borrow().clone(),
            emulators: self.storage.emulators.borrow().clone(),
            idle: self.storage.settings.borrow().idle(),
            photos_not_shown: self.session.photos_not_shown(),
            codec: self
                .codec
                .as_ref()
                .map(|_| self.storage.settings.borrow().has_codec()),
            browser: self.browser.as_ref().map(|browser| match browser.state() {
                hub_browser::State::NotInstalled => hub_core::Browser::NotInstalled,
                hub_browser::State::Installing(percent) => hub_core::Browser::Installing(percent),
                hub_browser::State::Ready => hub_core::Browser::Ready,
            }),
            decorates: self.screen.is_some(),
            pc_games: setup.pc_games,
            offers: {
                let emulators = &self.session.players().emulators;
                emulators.offers(|id| self.upkeep(id))
            },
            consoles: self.session.systems().into_iter().collect(),
            retroarch: self.upkeep(RETROARCH),
            outputs: self.sound.outputs(),
            sound: self.sound.shown(setup.output.as_ref()),
            displays: self.displays.there(setup.displays),
            network: self.connections.network(),
            bluetooth: self.connections.bluetooth(),
            drives: self.connections.drives(),
            system_update: self
                .system_update
                .borrow()
                .as_ref()
                .map(|news| news.update.clone()),
            hardware: hardware::look(),
            graphics_cards: {
                let cards = self.session.players().graphics_cards.iter();
                cards.map(|card| card.shown.clone()).collect()
            },
            drivers: self.drivers.shown(&self.storage.settings.borrow()),
            output: setup.output,
            ends_computer: self.ends_computer.get(),
            hidden: self.storage.hidden.borrow().clone(),
        });
    }
}
