//! The running frontend: the core plus what the desktop does with its output.

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::Duration;
use std::time::Instant;

use anyhow::{Context, Result};
use hub_core::{
    Adding, AppState, Aspect, BiosQuestion, BiosStage, Bluetooth, Candidate, Capture,
    CollectionChange, ComicSettings, ContentKind, Dated, Displays, Drive, Edits, Filter, Flow,
    GameSettings, Group, Hidden, Hub, Installed, ItemDetails, ItemId, KeptItem, Lack, Layout,
    Library, LibraryItem, Listing, Looking, Matches, Member, Metadata, Mode, MusicSettings,
    Network, NowPlaying, Own, Preferences, Question, RETROARCH, Reached, Scope, SettingsRequest,
    Shader, Slides, Source, System, SystemUpdate, Tab, Target, VideoSettings, decor,
};
use hub_display::window::decor::Video as VideoDecor;
use hub_display::window::front::screen_size;
use hub_display::window::render::{SlintRenderer, set, shared};
use hub_display::window::screen::Screen;
use hub_library::Roots;
use hub_library::photos::{Kept, Photo};
use hub_players::comic;
use hub_players::emulator::{Game, Gamepads};
use hub_players::mpv::{Begin, Watched};
use hub_players::music::Listening;
use hub_players::output::play_on;
use hub_players::pc;
use hub_players::photo;
use hub_players::retroarch::{self, Unplayable};
use hub_store::Store;
use hub_traits::{LaunchPlan, Pressed};

use crate::covers::{self, Wanted};
use crate::dates;
use crate::dirs::Dirs;
use crate::fs::DesktopFs;
use crate::handoff::{Frame, Played, PlayedGame, PlayedVideo, PlayerRequest, now};
use crate::input::SharedInput;
use crate::own_screen;
use crate::players::Players;
use crate::programs::own_program;
use crate::sounds::Sounds;
use crate::storage::Storage;
use crate::system_sound;
use crate::thumbnails::{self, Possible};
use crate::when;

/// How large a screen is taken to be if the system does not say.
const USUAL_SCREEN: (u32, u32) = (1920, 1080);

/// The core bound to its desktop ports, and the services its outcomes need.
///
/// Shared by the UI callback and the timers, all on the event-loop thread.
pub struct Session {
    hub: RefCell<Hub<SlintRenderer, SharedInput>>,
    storage: Rc<Storage>,
    players: Players,
    screen: Rc<Screen>,
    sounds: Sounds,
    /// Does what the settings tab asks for.
    on_settings: OnceCell<Box<dyn Fn(SettingsRequest)>>,
    /// Hears what is to be looked for, whenever that is something else.
    on_looking: OnceCell<Box<dyn Fn(Option<Looking>)>>,
    looking: Cell<Option<Looking>>,
    /// Gets BIOS files that are missing.
    on_lacking: OnceCell<Box<dyn Fn(BiosQuestion)>>,
    /// Starts and stops players. Without it, what would be started is only logged.
    on_player: OnceCell<Box<dyn Fn(PlayerRequest)>>,
    /// How many photos the last scan left out, as they cannot be shown on this machine.
    photos_not_shown: Cell<usize>,
    /// How many times the screen was handed over.
    handoffs: Cell<u32>,
    /// Whether what has the screen is only there as nobody uses Hub.
    is_idle: Cell<bool>,
    /// What went wrong with what was played last, if anything did.
    failure: RefCell<Option<String>>,
    /// The photos that were shown last.
    looked_at: RefCell<Vec<ItemId>>,
    /// The videos among them that could not be played.
    broken_clips: RefCell<HashSet<ItemId>>,
}

impl Session {
    /// Wraps `hub`, giving it the collections and favorites in `storage`.
    pub fn new(
        mut hub: Hub<SlintRenderer, SharedInput>,
        storage: Rc<Storage>,
        players: Players,
        screen: Rc<Screen>,
        sounds: Sounds,
    ) -> Self {
        hub.set_favorites(storage.favorites.clone());
        hub.set_own(storage.collections.clone());
        hub.set_progress(storage.progress.clone());
        hub.set_edits(storage.edits.borrow().clone());
        hub.set_hidden(storage.hidden.borrow().clone());
        hub.set_matches(storage.matches.borrow().clone());
        Self {
            hub: RefCell::new(hub),
            storage,
            players,
            screen,
            sounds,
            on_settings: OnceCell::new(),
            on_looking: OnceCell::new(),
            looking: Cell::default(),
            on_lacking: OnceCell::new(),
            on_player: OnceCell::new(),
            photos_not_shown: Cell::default(),
            handoffs: Cell::default(),
            is_idle: Cell::default(),
            failure: RefCell::default(),
            looked_at: RefCell::default(),
            broken_clips: RefCell::default(),
        }
    }

    /// Sets what does the settings tab's requests, once.
    pub fn on_settings(&self, handler: impl Fn(SettingsRequest) + 'static) {
        let _ = self.on_settings.set(Box::new(handler));
    }

    /// Sets what looks for networks and devices, once.
    pub fn on_looking(&self, handler: impl Fn(Option<Looking>) + 'static) {
        let _ = self.on_looking.set(Box::new(handler));
    }

    /// Has it look for what the user sees now.
    fn look(&self) {
        let looking = self.hub.borrow().state().looking();
        if let Some(handler) = self.on_looking.get()
            && self.looking.replace(looking) != looking
        {
            handler(looking);
        }
    }

    /// Sets what gets the BIOS files that a game needs, once.
    pub fn on_lacking(&self, handler: impl Fn(BiosQuestion) + 'static) {
        let _ = self.on_lacking.set(Box::new(handler));
    }

    /// Sets what starts and stops players, once.
    pub fn on_player(&self, handler: impl Fn(PlayerRequest) + 'static) {
        let _ = self.on_player.set(Box::new(handler));
    }

    /// Says or asks something about BIOS files.
    pub fn ask_for_bios(&self, question: BiosQuestion) {
        self.hub.borrow_mut().ask_for_bios(question);
    }

    /// Asks nothing any more.
    pub fn stop_asking(&self) {
        self.hub.borrow_mut().stop_asking();
    }

    /// Whether the user waits for the BIOS files that this game needs.
    pub fn waits_for_bios(&self, game: ItemId) -> bool {
        let hub = self.hub.borrow();
        let question = hub.state().bios_question();
        question.is_some_and(|question| {
            question.game == Some(game) && question.stage == BiosStage::Looking
        })
    }

    /// Whether the settings show the emulator with this id.
    pub fn shows_emulator(&self, id: &str) -> bool {
        self.hub.borrow().state().shows_emulator(id)
    }

    /// What this game lacks of BIOS files to be played by the emulator with this id.
    pub fn lacking(&self, id: &str, game: ItemId) -> Vec<Lack> {
        let hub = self.hub.borrow();
        let game = hub.state().library().get(game).and_then(console_of);
        self.players.emulators.needs(id).lacking(game)
    }

    /// Whether an external player has the screen.
    pub fn is_playing(&self) -> bool {
        self.hub.borrow().state().is_playing()
    }

    /// Whether photos show as nobody uses Hub.
    pub fn is_idle(&self) -> bool {
        self.is_idle.get()
    }

    pub fn set_idle(&self) {
        self.is_idle.set(true);
    }

    /// Ends such photos, which are gone a moment later.
    pub fn wake(&self) {
        if self.is_idle()
            && let Some(handler) = self.on_player.get()
        {
            handler(PlayerRequest::Stop);
        }
    }

    /// What an external player has on the screen: its type, if that is known, and its name. Not
    /// photos that show as nobody uses Hub.
    pub fn on_screen(&self) -> Option<(Option<ContentKind>, String)> {
        if self.is_idle() {
            return None;
        }
        let hub = self.hub.borrow();
        let (kind, title) = hub.state().on_screen()?;
        Some((kind, title.into()))
    }

    /// How many times an external player got the screen.
    pub fn handoffs(&self) -> u32 {
        self.handoffs.get()
    }

    /// What went wrong with what was to be played last, if anything did.
    pub fn failure(&self) -> Option<String> {
        self.failure.borrow().clone()
    }

    /// Tells the user what went wrong with what was to be played.
    pub fn fail(&self, message: &str) {
        self.failure.replace(Some(message.into()));
        self.set_notice(message);
    }

    /// Opens a tab, and returns whether there is such a one now.
    pub fn open_tab(&self, tab: Tab) -> bool {
        self.hub.borrow_mut().open_tab(tab)
    }

    /// The tab that is open.
    pub fn tab(&self) -> Tab {
        self.hub.borrow().state().tab()
    }

    /// What the music-player plays, if anything.
    pub fn now_playing(&self) -> Option<NowPlaying> {
        self.hub.borrow().state().now_playing().cloned()
    }

    /// The item in the library whose file is at `path`.
    pub fn item_at(&self, path: &Path) -> Option<ItemId> {
        let hub = self.hub.borrow();
        let library = hub.state().library();
        let ids = ContentKind::ALL.map(|kind| ItemId::for_content(kind, path));
        ids.into_iter().find(|id| library.get(*id).is_some())
    }

    /// Shows the pictures and videos of the screen there are, the newest first.
    pub fn set_captures(&self, captures: Vec<Capture>) {
        self.hub.borrow_mut().set_captures(captures);
    }

    /// Says whether a video of the screen is being made.
    pub fn set_recording(&self, recording: bool) {
        self.hub.borrow_mut().set_recording(recording);
    }

    /// Says what an external player has on the screen now, and which item that is.
    pub fn set_playing(&self, title: &str, item: Option<ItemId>) {
        self.handoffs.set(self.handoffs.get().wrapping_add(1));
        self.hub.borrow_mut().set_playing(title.into(), item);
        self.look();
    }

    /// Says that no external player has the screen any more.
    pub fn end_playing(&self) {
        self.is_idle.set(false);
        self.hub.borrow_mut().end_playing();
        self.look();
    }

    /// Says what the music-player plays, or that it plays nothing.
    pub fn set_now_playing(&self, music: Option<NowPlaying>) {
        self.hub.borrow_mut().set_now_playing(music);
    }

    /// Tells the user something on every tab, in place of what was there.
    pub fn set_notice(&self, notice: &str) {
        if let Some(window) = self.screen.window() {
            set(&window, "notice", shared(notice));
        }
    }

    /// Supplies what the settings tab shows.
    pub fn set_preferences(&self, preferences: Preferences) {
        self.hub.borrow_mut().set_preferences(preferences);
    }

    /// Supplies what it shows about networks and Bluetooth, which changes all the time.
    pub fn set_connections(
        &self,
        network: Option<Network>,
        bluetooth: Option<Bluetooth>,
        drives: Vec<Drive>,
    ) {
        let mut preferences = self.hub.borrow().state().preferences().clone();
        preferences.network = network;
        preferences.bluetooth = bluetooth;
        preferences.drives = drives;
        self.set_preferences(preferences);
    }

    /// Supplies what it shows about the update of the machine, which goes on beside Hub.
    pub fn set_system_update(&self, update: Option<SystemUpdate>) {
        let mut preferences = self.hub.borrow().state().preferences().clone();
        preferences.system_update = update;
        self.set_preferences(preferences);
    }

    /// Supplies what it shows about displays, which come and go.
    pub fn set_displays(&self, displays: Option<Displays>) {
        let mut preferences = self.hub.borrow().state().preferences().clone();
        preferences.displays = displays;
        self.set_preferences(preferences);
    }

    /// Tells the user what did not come of a request about networks and Bluetooth: where it was made, or on every tab if
    /// that is not on the screen any more.
    pub fn say_about_connections(&self, message: &str) {
        let is_there = self.hub.borrow().state().is_in_settings();
        match is_there {
            true => self.set_settings_message(message.into()),
            false => self.set_notice(message),
        }
    }

    /// What content is handed to.
    pub fn players(&self) -> &Players {
        &self.players
    }

    /// What Hub plays.
    pub fn sounds(&self) -> &Sounds {
        &self.sounds
    }

    /// Plays the music of the tab that is showing.
    pub fn play_music(&self) {
        let hub = self.hub.borrow();
        let kind = hub.state().tab_kind();
        drop(hub);
        self.play_music_for(kind);
    }

    /// Plays that of the tab of a content type, or of another one.
    pub fn play_music_for(&self, kind: Option<ContentKind>) {
        let is_other = self.hub.borrow().state().now_playing().is_some();
        self.sounds.play_music(kind, is_other);
    }

    /// Asks whether to install the drivers that are missing.
    pub fn ask_for_drivers(&self) {
        self.hub.borrow_mut().ask_for_drivers();
    }

    /// Shows what can be set up at the first start.
    pub fn open_first_start(&self) {
        self.hub.borrow_mut().open_first_start();
    }

    /// Arranges the screens by `layout`, leaving the user where they are.
    pub fn rearrange(&self, layout: Layout) {
        self.hub.borrow_mut().rearrange(layout);
    }

    /// Shows a folder in the settings tab's folder browser.
    pub fn set_listing(&self, listing: Listing) {
        self.hub.borrow_mut().set_listing(listing);
    }

    /// Tells the user, on the settings tab, what came of a request.
    pub fn set_settings_message(&self, message: String) {
        self.hub.borrow_mut().set_settings_message(message);
    }

    /// Applies queued input and acts on the result. Every input device goes
    /// through here, so they all behave identically.
    pub fn tick(&self) {
        let outcome = self.hub.borrow_mut().tick();
        if let Some(cue) = outcome.cue {
            self.sounds.play(cue);
        }
        if outcome.favorites_changed {
            self.save_favorites();
        }
        for id in outcome.activated {
            self.play(id, false);
        }
        for id in outcome.started_over {
            self.play(id, true);
        }
        for capture in outcome.watched {
            self.watch(&capture);
        }
        if let Some(handler) = self.on_player.get() {
            if outcome.stop {
                handler(PlayerRequest::Stop);
            }
            let music = outcome.music.into_iter();
            music.map(PlayerRequest::Music).for_each(handler);
            for target in outcome.listened {
                self.listen(&target, handler);
            }
            for slides in outcome.slideshows {
                self.show_slides(&slides, handler);
            }
            for (target, place) in outcome.added {
                self.add_music(&target, place, handler);
            }
        }
        if let Some(handler) = self.on_settings.get() {
            outcome.settings.into_iter().for_each(handler);
        }
        self.look();
        if outcome.flow == Flow::Quit {
            let _ = slint::quit_event_loop();
        }
    }

    /// Takes what is typed so far where a text is being entered.
    pub fn edit_text(&self, text: &str) {
        self.hub.borrow_mut().edit_text(text);
    }

    /// Takes the text that was entered.
    pub fn submit_text(&self, text: &str) {
        let request = self.hub.borrow_mut().submit_text(text);
        if let (Some(request), Some(handler)) = (request, self.on_settings.get()) {
            handler(request);
        }
        self.look();
    }

    /// The library to look up what is missing in.
    pub fn library_for_lookups(&self) -> Library {
        self.hub.borrow().state().library_for_lookups()
    }

    /// Shows what the user entered about items.
    pub fn set_edits(&self, edits: Edits) {
        self.hub.borrow_mut().set_edits(edits);
    }

    /// Shows which entries of services the user chose.
    pub fn set_matches(&self, matches: Matches) {
        self.hub.borrow_mut().set_matches(matches);
    }

    /// Leaves out the items the user does not want to see.
    pub fn set_hidden(&self, hidden: Hidden) {
        self.hub.borrow_mut().set_hidden(hidden);
    }

    /// Shows what a service answered.
    pub fn set_candidates(&self, question: &Question, answer: Result<Vec<Candidate>, String>) {
        self.hub.borrow_mut().set_candidates(question, answer);
    }

    /// Shows how far asking for the buttons of a gamepad is.
    pub fn set_assigning(&self, given: Option<Vec<bool>>) {
        self.hub.borrow_mut().set_assigning(given);
    }

    /// Shows whether something is to be pressed for the button of a console.
    pub fn set_hearing(&self, hearing: bool) {
        self.hub.borrow_mut().set_hearing(hearing);
    }

    /// What there is to do as this was `pressed` for it.
    pub fn heard(&self, pressed: Pressed) -> Option<SettingsRequest> {
        self.hub.borrow().heard(pressed)
    }

    /// The console `target` is for, if it is a game.
    pub fn system_of(&self, target: &Target) -> Option<String> {
        let Target::Item(id) = target else {
            return None;
        };
        let hub = self.hub.borrow();
        match &hub.state().library().get(*id)?.details {
            ItemDetails::Game { system, .. } => Some(system.clone()),
            _ => None,
        }
    }

    /// What there is to keep about which item `id` is.
    pub fn kept(&self, id: ItemId) -> Option<KeptItem> {
        let hub = self.hub.borrow();
        hub.state().library().get(id).map(|item| item.kept())
    }

    /// Whether the library has any comic.
    pub fn has_comics(&self) -> bool {
        let hub = self.hub.borrow();
        let mut items = hub.state().library().items().iter();
        items.any(|item| item.kind() == ContentKind::Comic)
    }

    /// The consoles there are games for.
    pub fn systems(&self) -> HashSet<System> {
        let consoles = self.consoles().into_iter();
        consoles.map(|(system, _)| system).collect()
    }

    /// The same, each with the regions its games are from.
    pub fn consoles(&self) -> HashSet<(System, Option<String>)> {
        let hub = self.hub.borrow();
        let items = hub.state().library().items().iter();
        let labels: HashSet<_> = items
            .filter_map(|item| match &item.details {
                ItemDetails::Game { system, region } => Some((system.as_str(), region.as_deref())),
                _ => None,
            })
            .collect();
        let consoles = labels.into_iter().filter_map(|(label, region)| {
            Some((System::from_label(label)?, region.map(String::from)))
        });
        consoles.collect()
    }

    /// Marks the library as being scanned and draws the first frame.
    pub fn begin_scan(&self) {
        self.hub.borrow_mut().begin_scan();
        self.tick();
    }

    /// Shows the result of a finished scan, which left out so many photos.
    pub fn finish_scan(&self, library: Library, photos_not_shown: usize) {
        self.photos_not_shown.set(photos_not_shown);
        self.hub.borrow_mut().finish_scan(library);
    }

    /// How many photos there are that cannot be shown on this machine.
    pub fn photos_not_shown(&self) -> usize {
        self.photos_not_shown.get()
    }

    /// Shows covers that were made for comics.
    pub fn add_covers(&self, covers: HashMap<ItemId, PathBuf>) {
        self.hub.borrow_mut().add_covers(covers);
    }

    /// Has photos where they belong by when they were taken, and keeps what was read in them.
    pub fn add_dates(&self, read: Vec<(Photo, Dated)>) {
        let taken = read.iter();
        let taken = taken.filter_map(|(photo, dated)| Some((photo.id, dated.taken?)));
        self.hub.borrow_mut().set_taken(&taken.collect());
        let read = read.into_iter().map(|(photo, dated)| (photo.path, dated));
        self.storage.store.keep_dates(read.collect());
    }

    /// Forgets what was read in photos that are `gone`.
    pub fn forget_dates(&self, gone: Vec<PathBuf>) {
        if !gone.is_empty() {
            self.storage.store.forget_dates(gone);
        }
    }

    /// Shows what services have answered: all of it if `anew`, else more.
    pub fn found(&self, found: HashMap<ItemId, Metadata>, anew: bool) {
        self.hub.borrow_mut().found(found, anew);
    }

    fn save_favorites(&self) {
        let hub = self.hub.borrow();
        self.storage.store.set_favorites(hub.state().favorites());
        drop(hub);
        if let Some(handler) = self.on_player.get() {
            handler(PlayerRequest::Favorites(self.favorite_tracks()));
        }
    }

    /// Has the music go on where everything is to be played now.
    pub fn follow_output(&self) {
        if let Some(handler) = self.on_player.get() {
            handler(PlayerRequest::Output(system_sound::told(&self.storage)));
        }
    }

    /// Stores and shows a change of the user's collections. Returns which of them are gone.
    pub fn change_own(&self, change: &CollectionChange) -> Vec<Group> {
        let before = self.hub.borrow().state().own().clone();
        if !self.hub.borrow_mut().change_own(change) {
            return Vec::new();
        }
        let hub = self.hub.borrow();
        let own = hub.state().own();
        self.storage.store.set_collections(own);
        let is_left = |group: &Group| own.as_slice().iter().any(|own| own.group() == *group);
        let before = before.as_slice().iter().map(Own::group);
        before.filter(|group| !is_left(group)).collect()
    }

    /// Has the collection `group` be no favorite any more, if it was one.
    pub fn forget_favorite(&self, group: &Group) {
        let forgotten = self.hub.borrow_mut().forget_favorite(group);
        if forgotten {
            self.save_favorites();
        }
    }

    /// The files of the tracks among the favorites.
    pub fn favorite_tracks(&self) -> Vec<PathBuf> {
        let hub = self.hub.borrow();
        let marks = hub.state().favorites().as_slice().iter();
        let tracks = marks.filter_map(|mark| match mark {
            Member::Item(item) if item.kind == ContentKind::Music => Some(item.path.clone()),
            _ => None,
        });
        tracks.collect()
    }

    /// Stores and shows that what is in the file at `path` is a favorite, or none any more.
    pub fn mark(&self, kind: ContentKind, path: &Path, on: bool) {
        let item = self.kept_at(kind, path);
        tracing::info!(title = item.title, on, "marked in its player");
        if self.hub.borrow_mut().mark(item, on) {
            self.save_favorites();
        }
    }

    /// Stores and shows that the track in the file at `path` was heard at a `time`, in seconds
    /// since the Unix epoch.
    pub fn add_heard(&self, path: &Path, time: i64) {
        let item = self.kept_at(ContentKind::Music, path);
        tracing::info!(title = item.title, "track heard");
        self.count(item, time);
    }

    /// Stores and shows that `item` was played or heard once more at a `time`, in seconds since
    /// the Unix epoch.
    pub fn count(&self, item: KeptItem, time: i64) {
        let reached = self.hub.borrow_mut().count(item.id, time);
        self.storage.store.set_progress(item, reached, time);
    }

    /// Stores and shows how far `item` was gone through at a `time`, in seconds since the Unix
    /// epoch, if that is worth it.
    fn note(&self, item: KeptItem, reached: Reached, time: i64) {
        let mut hub = self.hub.borrow_mut();
        if hub.note(item.id, item.kind, reached, time) {
            tracing::debug!(title = item.title, ?reached, "progress");
            self.storage.store.set_progress(item, reached, time);
        }
    }

    /// Stores and shows that the user is through with the item `id`, or has not begun it, as they
    /// say.
    pub fn mark_finished(&self, id: ItemId, finished: bool) {
        let Some(item) = self.kept(id) else {
            return;
        };
        let time = now();
        let reached = self.hub.borrow_mut().mark_finished(id, finished, time);
        self.storage.store.set_progress(item, reached, time);
    }

    /// Has all the music that `target` stands for played.
    fn listen(&self, target: &Target, handler: &dyn Fn(PlayerRequest)) {
        self.failure.replace(None);
        self.set_notice("");
        if let Some((item, listening)) = self.plan_music(target) {
            handler(PlayerRequest::Listen { item, listening });
        }
    }

    /// How to show these `photos` in this way, which are shown again after a video among them.
    fn look_at(&self, photos: (Vec<&LibraryItem>, usize), way: photo::Way) -> LaunchPlan {
        let ids = photos.0.iter().map(|photo| photo.id).collect();
        self.looked_at.replace(ids);
        let players = &self.players;
        let mappings = players.gamepad_mappings(ContentKind::Photo, self.gamepads());
        players.look_at(photos, &self.broken_clips.borrow(), way, &mappings)
    }

    /// How to show the photos again that were shown last, from the video at `path` on, which may be
    /// broken. A slideshow goes on after that if `order` says how.
    pub fn look_again(
        &self,
        (path, is_broken): (&Path, bool),
        order: Option<Vec<usize>>,
    ) -> Option<(KeptItem, LaunchPlan)> {
        let hub = self.hub.borrow();
        let library = hub.state().library();
        let ids = self.looked_at.borrow().clone();
        let photos: Vec<_> = ids.iter().filter_map(|id| library.get(*id)).collect();
        let start = photos.iter().position(|photo| photo.source == path)?;
        let item = photos[start].kept();
        if is_broken {
            self.broken_clips.borrow_mut().insert(item.id);
        }
        let way = photo::Way {
            after: order,
            mode: self.mode_of_photos(),
            ..photo::Way::default()
        };
        Some((item, self.look_at((photos, start), way)))
    }

    /// How to play the video at `path` from among photos.
    pub fn play_clip(&self, path: &Path) -> (KeptItem, LaunchPlan) {
        let item = self.kept_at(ContentKind::Photo, path);
        let plan = self.watch_short(&item.title, path);
        (item, plan)
    }

    fn watch_short(&self, title: &str, path: &Path) -> LaunchPlan {
        let gamepads = self.gamepads();
        let mappings = self.players.gamepad_mappings(ContentKind::Video, gamepads);
        let chosen = self.storage.players.borrow();
        let texts = self.storage.texts();
        let short = (title, path);
        let plan = self.players.watch_short(short, &chosen, texts, mappings);
        play_on(plan, system_sound::told(&self.storage).as_ref())
    }

    /// Has photos shown one after the other.
    fn show_slides(&self, slides: &Slides, handler: &dyn Fn(PlayerRequest)) {
        self.failure.replace(None);
        self.set_notice("");
        let hub = self.hub.borrow();
        let (photos, start) = hub.state().slides(slides);
        let Some(item) = photos.get(start).map(|photo| photo.kept()) else {
            return;
        };
        tracing::info!(photos = photos.len(), "slideshow");
        self.broken_clips.take();
        let way = photo::Way {
            slideshow: true,
            mode: self.mode_of_photos(),
            ..photo::Way::default()
        };
        let plan = self.look_at((photos, start), way);
        handler(PlayerRequest::Start {
            item,
            player: ContentKind::Photo,
            plan,
            frame: None,
        });
    }

    /// How long nobody has to use Hub before photos show, if they are to.
    pub fn idle_after(&self) -> Option<Duration> {
        self.hub.borrow().state().preferences().idle.wait()
    }

    /// Shows the photos that are for when nobody uses Hub, if there are any.
    pub fn show_idle(&self) {
        let Some(handler) = self.on_player.get() else {
            return;
        };
        let hub = self.hub.borrow();
        let photos = hub.state().idle_photos();
        if photos.is_empty() {
            return;
        }
        tracing::info!(photos = photos.len(), "nobody is there");
        let way = photo::Way {
            idle: true,
            mode: self.mode_of_photos(),
            ..photo::Way::default()
        };
        handler(PlayerRequest::Idle(self.look_at((photos, 0), way)));
    }

    /// Has the music that `target` stands for added to what plays.
    fn add_music(&self, target: &Target, place: Adding, handler: &dyn Fn(PlayerRequest)) {
        if let Some((item, listening)) = self.plan_music(target) {
            tracing::info!(
                title = item.title,
                count = listening.opening.tracks.len(),
                ?place,
                "adding music"
            );
            handler(PlayerRequest::Add {
                item,
                next: place == Adding::Next,
                listening,
            });
        }
    }

    /// The music that `target` stands for, the first of it, and how to play it.
    fn plan_music(&self, target: &Target) -> Option<(KeptItem, Listening)> {
        let hub = self.hub.borrow();
        let items = hub.state().tracks_of(target);
        let item = items.first()?.kept();
        let chosen = &self.storage.players.borrow();
        let tracks = Players::tracks(items, (hub.state(), chosen));
        let mappings = self
            .players
            .gamepad_mappings(ContentKind::Music, self.gamepads());
        let output = system_sound::told(&self.storage);
        let by = (&**chosen, output.as_ref());
        Some((item, self.players.play(tracks, 0, by, &mappings)))
    }

    /// Says what was chosen for a game but is not there to be used.
    fn report_gone(&self, gone: &[Installed]) {
        let texts = &self.storage.texts().messages;
        let messages = gone.iter().map(|gone| match gone {
            Installed::Core(id) => (texts.not_used)(id),
            Installed::Shader(path) => (texts.not_used)(&path.display().to_string()),
        });
        let message = messages.collect::<Vec<_>>().join(" ");
        if !message.is_empty() {
            tracing::warn!("{message}");
        }
        // Also when it is empty, in place of what was said about the game before.
        self.set_notice(&message);
    }

    /// Stores and shows how far a comic was `read`. Returns which one it is.
    pub fn set_read(&self, read: &comic::Progress) -> KeptItem {
        let item = self.kept_at(ContentKind::Comic, &read.path);
        self.note(item.clone(), comic::reached(read), read.time);
        item
    }

    /// Has focus go to the photo at `path`, which shows now. Returns which one it is.
    pub fn follow_photo(&self, path: &Path) -> KeptItem {
        let item = self.kept_at(ContentKind::Photo, path);
        self.hub.borrow_mut().go_to(item.id);
        item
    }

    /// Does the same for comics of the library that were `read` while nobody told Hub.
    pub fn catch_up(&self, read: &[comic::Progress]) {
        for read in read {
            let id = ItemId::for_content(ContentKind::Comic, &read.path);
            // The user may have said something else about it since.
            let is_news = self.hub.borrow().state().progress().is_older(id, read.time);
            if is_news && self.kept(id).is_some() {
                let item = self.set_read(read);
                tracing::info!(
                    title = item.title,
                    page = read.page,
                    "read without Credenza"
                );
            }
        }
    }

    /// Stores and shows how far a video was watched at a `time`, in seconds since the Unix
    /// epoch. Returns which one it is.
    pub fn set_watched(&self, watched: &Watched, time: i64) -> KeptItem {
        let item = self.kept_at(ContentKind::Video, &watched.path);
        self.note(item.clone(), watched.reached(), time);
        item
    }

    /// What there is to keep about which item of a `kind` the file at `path` is.
    fn kept_at(&self, kind: ContentKind, path: &Path) -> KeptItem {
        let id = ItemId::for_content(kind, path);
        // The library may not be scanned yet. It knows the better title.
        self.kept(id).unwrap_or_else(|| KeptItem {
            id,
            kind,
            path: path.into(),
            title: path
                .file_stem()
                .unwrap_or(path.as_os_str())
                .to_string_lossy()
                .into_owned(),
        })
    }

    /// Where the buttons of gamepads are that the user assigned, each after the model. Not as
    /// it was at the start: some may have been assigned since.
    pub fn gamepads(&self) -> Vec<(String, String)> {
        let mappings = self.storage.store.gamepad_mappings();
        mappings.unwrap_or_else(|error| {
            tracing::error!(%error, "cannot read the buttons that were assigned");
            self.storage.gamepads.clone()
        })
    }

    /// How `item` is shown on the screen of Hub, if there is one.
    fn frame_of(&self, item: &LibraryItem, state: &AppState) -> Option<Frame> {
        if !own_screen::is_on() {
            return None;
        }
        if item.kind() == ContentKind::Video {
            let players = self.storage.players.borrow();
            return Some(Frame {
                mode: state.video_mode(item, &players),
                filter: Some(state.video_filter(item, &players)),
                played: Some(Played::Video(PlayedVideo {
                    id: item.id,
                    area: decor::area_of_video(state.episodes_around(item.id).0.len() > 1),
                })),
            });
        }
        let (system, _) = console_of(item)?;
        let retroarch = &self.players.retroarch;
        let players = self.storage.players.borrow();
        let (settings, _) = players.for_game(item, |chosen| retroarch.has(chosen));
        let aspect = match settings.widescreen {
            Some(true) => Aspect::Wide,
            _ => settings.aspect_on(system),
        };
        let source = Source::of(system, aspect);
        let other = settings.emulator.as_ref().filter(|id| *id != RETROARCH);
        let is_in_retroarch = other.is_none() && system != System::Pc;
        let has_own = matches!(settings.shader, Some(Shader::Preset(_))) && is_in_retroarch;
        Some(Frame {
            mode: settings.mode.unwrap_or_default(),
            // Two at once would spoil each other.
            filter: (!has_own).then(|| source.seen_through(settings.filter())),
            played: Some(Played::Game(PlayedGame {
                id: item.id,
                title: item.title.clone(),
                system,
                cover: item.metadata.cover.clone(),
                area: decor::area(system, aspect),
                source,
                buttons: settings.buttons.unwrap_or_default(),
            })),
        })
    }

    /// What there is to say beside the video with this `id`, of which so much was `reached`.
    pub fn beside_video(&self, id: ItemId, reached: Option<Reached>) -> VideoDecor {
        let hub = self.hub.borrow();
        let texts = self.storage.texts();
        let (episodes, at) = hub.state().episodes_around(id);
        let name = |item: &LibraryItem| {
            let number = match item.details {
                ItemDetails::Video { episode, .. } => episode,
                _ => None,
            };
            number.map_or_else(
                || item.title.clone(),
                |number| format!("{number} · {}", item.title),
            )
        };
        let Some(item) = episodes.get(at) else {
            return VideoDecor::default();
        };
        let (title, line) = match &item.details {
            ItemDetails::Video {
                show: Some(show), ..
            } => (show.clone(), name(item)),
            _ => (item.title.clone(), String::new()),
        };
        let left = reached.and_then(|reached| Some(reached.length?.saturating_sub(reached.place)));
        let next = episodes.iter().skip(at + 1).take(decor::NEXT_EPISODES);
        VideoDecor {
            is_episode: episodes.len() > 1,
            title,
            line,
            left: left.map(texts.watched.left).unwrap_or_default(),
            percent: reached.map_or(0, |reached| reached.percent()),
            next: next
                .map(|item| {
                    let metadata = &item.metadata;
                    let picture = metadata.cover.as_ref().or(metadata.background.as_ref());
                    (name(item), picture.cloned())
                })
                .collect(),
        }
    }

    /// The mode that photos are shown in.
    pub fn mode_of_photos(&self) -> Mode {
        self.storage.players.borrow().photo_mode.unwrap_or_default()
    }

    /// The mode that the comic with this `id` is shown in.
    pub fn mode_of_comic(&self, id: ItemId) -> Mode {
        let hub = self.hub.borrow();
        let players = self.storage.players.borrow();
        let comic = hub.state().library().get(id);
        let mode = comic.and_then(|comic| hub.state().comic_settings(comic, &players).0.mode);
        mode.unwrap_or_default()
    }

    /// Has the item of this `kind` with this `id` seen through this `filter` from now on.
    pub fn set_filter(&self, (kind, id): (ContentKind, ItemId), filter: Filter) {
        let scope = Scope::Item(id);
        let store = &self.storage.store;
        let mut players = self.storage.players.borrow_mut();
        let kept = self.kept(id);
        match kind {
            ContentKind::Video => {
                let settings = VideoSettings {
                    filter: Some(filter),
                    ..players.videos(&scope)
                };
                store.set_videos(std::slice::from_ref(&scope), kept, &settings);
                players.set_videos(scope, settings);
            }
            ContentKind::Game => {
                let settings = GameSettings {
                    shader: Some(Shader::Filter(filter)),
                    ..players.games(&scope)
                };
                match store.set_games(&scope, kept, &settings) {
                    Ok(()) => players.set_games(scope, settings),
                    Err(error) => tracing::error!(%error, "the filter is not kept"),
                }
            }
            // They draw what is around them in the same window.
            ContentKind::Comic | ContentKind::Music | ContentKind::Photo => {}
        }
    }

    /// Has the item of this `kind` with this `id` shown in this `mode` from now on.
    pub fn set_mode(&self, (kind, id): (ContentKind, ItemId), mode: Mode) {
        let scope = Scope::Item(id);
        let store = &self.storage.store;
        let mut players = self.storage.players.borrow_mut();
        let mode = Some(mode);
        let kept = self.kept(id);
        match kind {
            ContentKind::Photo => {
                store.set_photo_mode(mode);
                players.photo_mode = mode;
            }
            ContentKind::Comic => {
                let settings = ComicSettings {
                    mode,
                    ..players.comics(&scope)
                };
                store.set_comics(std::slice::from_ref(&scope), kept, &settings);
                players.set_comics(scope, settings);
            }
            ContentKind::Music => {
                let settings = MusicSettings {
                    mode,
                    ..players.music(&scope)
                };
                store.set_music(std::slice::from_ref(&scope), kept, &settings);
                players.set_music(scope, settings);
            }
            ContentKind::Video => {
                let settings = VideoSettings {
                    mode,
                    ..players.videos(&scope)
                };
                store.set_videos(std::slice::from_ref(&scope), kept, &settings);
                players.set_videos(scope, settings);
            }
            ContentKind::Game => {
                let settings = GameSettings {
                    mode,
                    ..players.games(&scope)
                };
                match store.set_games(&scope, kept, &settings) {
                    Ok(()) => players.set_games(scope, settings),
                    Err(error) => tracing::error!(%error, "the mode is not kept"),
                }
            }
        }
    }

    /// Opens the emulator with this id by itself.
    pub fn open_emulator(&self, id: &str) {
        let emulators = self.storage.emulators.borrow();
        let Some(emulator) = emulators.iter().find(|emulator| emulator.id == id) else {
            return;
        };
        let mappings = self
            .players
            .gamepad_mappings(ContentKind::Game, self.gamepads());
        let plan = self.players.emulators.open_plan(emulator, &mappings);
        let all_games = Scope::Kind(ContentKind::Game);
        let settings = self.storage.players.borrow().games(&all_games);
        let plan = self.players.drawn_by(settings.card.as_ref(), plan);
        // Without the borders that the desktop draws around windows.
        let frame = own_screen::is_on().then(Frame::whole);
        self.open_with(&emulator.name, plan, frame);
    }

    /// Opens the overlay over what is played, or closes it.
    pub fn ask_for_overlay(&self) {
        if let Some(handler) = self.on_player.get() {
            handler(PlayerRequest::Overlay);
        }
    }

    /// Opens a program that is called `name`, as `plan` says.
    pub fn open_program(&self, name: &str, plan: LaunchPlan) {
        self.open_with(name, plan, None);
    }

    fn open_with(&self, name: &str, plan: LaunchPlan, frame: Option<Frame>) {
        self.set_notice("");
        if let Some(handler) = self.on_player.get() {
            let output = system_sound::told(&self.storage);
            let plan = play_on(plan, output.as_ref());
            let name = name.into();
            handler(PlayerRequest::Open { name, plan, frame });
        }
    }

    /// Opens the file-explorer, which offers `places` to begin at.
    pub fn open_files(&self, places: Vec<PathBuf>) {
        self.set_notice("");
        if let Some(handler) = self.on_player.get() {
            let plan = self.players.explore(places, self.gamepads());
            handler(PlayerRequest::Explore(plan));
        }
    }

    /// Has a video of the screen played.
    fn watch(&self, video: &Capture) {
        self.set_notice("");
        if let Some(handler) = self.on_player.get() {
            handler(PlayerRequest::Open {
                name: video.title.clone(),
                plan: self.watch_short(&video.title, &video.path),
                frame: Some(Frame::whole()),
            });
        }
    }

    /// How to play `game`, which is for `system`; if `anew`, it does not go on where it was left.
    /// If it cannot be played, the user is told why.
    fn plan_game(
        &self,
        (game, anew): (&LibraryItem, bool),
        system: System,
        gamepad_mappings: &[String],
    ) -> Result<LaunchPlan, Unplayable> {
        let retroarch = &self.players.retroarch;
        let is_there = |chosen: &Installed| retroarch.has(chosen);
        let (settings, gone) = self.storage.players.borrow().for_game(game, is_there);
        let drawn = |plan| self.players.drawn_by(settings.card.as_ref(), plan);
        let emulators = self.storage.emulators.borrow();
        let mut emulators = emulators.iter();
        let chosen = settings.emulator.as_ref();
        let pc_games = self.storage.settings.borrow().pc_games();
        let own = pc_games.iter().find(|own| own.program == game.source);
        let arguments = own.map_or("", |own| &own.arguments);
        if let Some(emulator) = emulators.find(|emulator| Some(&emulator.id) == chosen) {
            self.set_notice("");
            let gamepads = Gamepads {
                names: self.players.gamepad_names(),
                mappings: gamepad_mappings.into(),
            };
            let window = self.screen.window();
            let screen = window.and_then(|window| screen_size(&window));
            let game = Game {
                system,
                file: &game.source,
                arguments,
                screen: screen.unwrap_or(USUAL_SCREEN),
            };
            let plan =
                self.players
                    .emulators
                    .launch_plan(emulator, game, &settings, &gamepads, |path| {
                        std::fs::read_to_string(path)
                    });
            return Ok(drawn(plan));
        }
        if system == System::Pc {
            self.set_notice("");
            let plan = pc::launch_plan(&game.source, arguments, gamepad_mappings);
            return Ok(drawn(plan));
        }
        self.report_gone(&gone);
        let style = self.storage.settings.borrow().gamepads();
        let gamepads = retroarch::Gamepads {
            mappings: gamepad_mappings.into(),
            dead_zone: self.players.dead_zone(&style),
            vibration: style.vibration,
        };
        let is_variable = {
            let hub = self.hub.borrow();
            let displays = hub.state().preferences().displays.as_ref();
            displays.is_some_and(Displays::is_variable)
        };
        let plan = retroarch.launch_plan(system, game, (&settings, anew), &gamepads, is_variable);
        let texts = &self.storage.texts().messages;
        plan.map(drawn).inspect_err(|unplayable| {
            self.fail(&match unplayable {
                Unplayable::NoEmulator => (texts.no_emulator)(system.label()),
                Unplayable::Incomplete => texts.incomplete.into(),
            });
        })
    }

    /// The emulator that plays `game`, if its BIOS files are Hub's concern. Another core than the
    /// usual one may do without.
    fn known_emulator(&self, game: &LibraryItem, system: System) -> Option<String> {
        let retroarch = &self.players.retroarch;
        let is_there = |chosen: &Installed| retroarch.has(chosen);
        let (settings, _) = self.storage.players.borrow().for_game(game, is_there);
        let emulators = self.storage.emulators.borrow();
        let chosen = settings.emulator.filter(|chosen| {
            let mut emulators = emulators.iter();
            emulators.any(|emulator| emulator.id == *chosen)
        });
        if chosen.is_some() {
            return chosen;
        }
        let is_usual = settings.core.is_none() || settings.core.as_deref() == system.default_core();
        is_usual.then(|| RETROARCH.into())
    }

    /// What is asked before `game` is started, if a BIOS file is missing.
    fn missing_bios(&self, game: &LibraryItem, anew: bool) -> Option<BiosQuestion> {
        let (system, region) = console_of(game)?;
        let emulator = self.known_emulator(game, system)?;
        let needs = self.players.emulators.needs(&emulator);
        needs.prefer_originals();
        let lacks = needs.lacking([(system, region)]);
        (!lacks.is_empty()).then_some(BiosQuestion {
            emulator,
            lacks,
            game: Some(game.id),
            anew,
            stage: BiosStage::Looking,
        })
    }

    /// Has the item opened by its player, unless it is a game for an unknown console. If `anew`,
    /// it does not go on where it was left.
    pub fn play(&self, id: ItemId, anew: bool) {
        self.failure.replace(None);
        let hub = self.hub.borrow();
        let Some(item) = hub.state().library().get(id) else {
            return;
        };
        let mut unplayable = None;
        // What the music-player is told, as it can go on with other music.
        let mut opening = None;
        let players = &self.players;
        let mappings = players.gamepad_mappings(item.kind(), self.gamepads());
        if item.kind() != ContentKind::Game {
            self.set_notice("");
        }
        let output = system_sound::told(&self.storage);
        let output = output.as_ref();
        let plan = {
            let chosen = &self.storage.players.borrow();
            let by = (hub.state(), &**chosen);
            match &item.details {
                ItemDetails::Game { system, .. } => System::from_label(system)
                    .map(|system| self.plan_game((item, anew), system, &mappings))
                    .and_then(|plan| plan.map_err(|why| unplayable = Some(why)).ok()),
                ItemDetails::Comic { .. } => Some(players.read((item, anew), by, &mappings)),
                ItemDetails::Photo { is_clip: true, .. } => {
                    Some(self.watch_short(&item.title, &item.source))
                }
                ItemDetails::Photo { .. } => {
                    self.broken_clips.take();
                    let way = photo::Way {
                        mode: self.mode_of_photos(),
                        ..photo::Way::default()
                    };
                    Some(self.look_at(hub.state().photos_around(id), way))
                }
                ItemDetails::Music { .. } => {
                    let listening = players.listen(item, by, output, &mappings);
                    opening = Some(listening.opening);
                    Some(listening.plan)
                }
                ItemDetails::Video { .. } => {
                    let begin = if anew { Begin::Anew } else { Begin::WhereLeft };
                    Some(players.watch((item, &begin), by, self.storage.texts(), mappings))
                }
            }
        };
        let plan = plan.map(|plan| match item.kind() {
            ContentKind::Game | ContentKind::Video => play_on(plan, output),
            ContentKind::Music | ContentKind::Comic | ContentKind::Photo => plan,
        });
        let Some(plan) = plan else {
            tracing::info!(
                title = item.title,
                kind = ?item.kind(),
                source = %item.source.display(),
                "item activated; there is no player for it"
            );
            drop(hub);
            if unplayable == Some(Unplayable::NoEmulator) {
                // Where something can be done about it.
                self.hub.borrow_mut().show_emulators();
            }
            return;
        };
        if let Some(question) = self.missing_bios(item, anew) {
            tracing::info!(title = item.title, ?question, "a BIOS file is missing");
            drop(hub);
            if let Some(handler) = self.on_lacking.get() {
                handler(question);
            }
            return;
        }
        let (player, frame) = match item.is_clip() {
            true => (ContentKind::Video, Some(Frame::whole())),
            false => (item.kind(), self.frame_of(item, hub.state())),
        };
        tracing::info!(
            title = item.title,
            program = %plan.program().display(),
            args = ?plan.args_slice(),
            // Not what is in them, which can be long.
            files = ?plan.files().iter().map(|(path, _)| path).collect::<Vec<_>>(),
            "item activated"
        );
        if let Some(handler) = self.on_player.get() {
            let item = item.kept();
            handler(match opening {
                Some(opening) => PlayerRequest::Listen {
                    item,
                    listening: Listening { plan, opening },
                },
                None => PlayerRequest::Start {
                    item,
                    player,
                    plan,
                    frame,
                },
            });
        }
    }
}

/// What a game is for, and the region it is from if that is known.
fn console_of(game: &LibraryItem) -> Option<(System, Option<&str>)> {
    match &game.details {
        ItemDetails::Game { system, region } => {
            Some((System::from_label(system)?, region.as_deref()))
        }
        _ => None,
    }
}

/// What the names of the photos end in that can be shown on this machine. That depends on what is
/// installed, so the viewer is asked each time.
fn photo_formats() -> Vec<String> {
    let mut viewer = Command::new(own_program(photo::PROGRAM));
    let answer = viewer.arg(photo::FORMATS).output();
    let answer = answer.inspect_err(|error| tracing::error!(%error, "there is no photo-viewer"));
    let formats = answer.ok().and_then(|it| photo::formats(&it.stdout));
    formats.unwrap_or_default()
}

/// A library scan running on its own thread, so browsing never waits on a disk.
pub struct Scan {
    messages: Receiver<Message>,
    /// What is being scanned now.
    current: Cell<Option<ContentKind>>,
}

/// What a scan found.
#[derive(Default)]
pub struct Scanned {
    pub library: Library,
    /// The covers of comics that are to be made.
    pub covers: Vec<Wanted>,
    /// The photos in which it is still to be read when they were taken.
    pub unread: Vec<Photo>,
    /// The small pictures there can be of all photos.
    pub thumbnails: Possible,
    /// Where photos were that were read once.
    pub gone: Vec<PathBuf>,
    /// How many photos are left out, as they cannot be shown on this machine.
    pub photos_not_shown: usize,
}

enum Message {
    Begin(ContentKind),
    Done(Box<Scanned>),
}

impl Scan {
    /// Starts scanning `roots`, unless `dirs` has a sample to show instead. What was read in
    /// photos before is in `store`.
    pub fn start(dirs: &Dirs, roots: Roots, store: Arc<Store>) -> Result<Self> {
        let (sender, receiver) = channel();
        if let Some(sample) = &dirs.sample {
            let _ = sender.send(Message::Done(Box::new(Scanned {
                library: sample.clone(),
                ..Scanned::default()
            })));
            return Ok(Self {
                messages: receiver,
                current: Cell::new(None),
            });
        }
        let covers = dirs.comic_covers.clone();
        let folder = dirs.thumbnails.clone();
        std::thread::Builder::new()
            .name("library-scan".into())
            .spawn(move || {
                let start = Instant::now();
                let known = store.dates().unwrap_or_else(|error| {
                    tracing::error!(%error, "photos are read anew");
                    HashMap::new()
                });
                let formats = photo_formats();
                let kept = Kept {
                    formats: &formats,
                    dates: &known,
                    ahead: &when::ahead,
                    thumbnails: &folder,
                };
                let found = hub_library::scan(&DesktopFs::new(), &roots, &kept, &|kind| {
                    let _ = sender.send(Message::Begin(kind));
                });
                let (library, covers) = covers::fill(&found.library, &covers);
                let photos_not_shown = found.photos_not_shown;
                let gone = dates::gone(&known, &found.photos, &roots.photos);
                let thumbnails = Possible::of(&found.photos, &folder);
                let unread = found.photos.iter().filter(|photo| !photo.is_read);
                let unread: Vec<_> = unread.cloned().collect();
                let outdated = gone.clone();
                tracing::info!(
                    items = library.len(),
                    playlists = library.playlists().len(),
                    unread_photos = unread.len(),
                    elapsed_ms = start.elapsed().as_millis(),
                    "library scanned"
                );
                // The window may have closed meanwhile; nobody is waiting then.
                let _ = sender.send(Message::Done(Box::new(Scanned {
                    library,
                    covers,
                    unread,
                    thumbnails,
                    gone,
                    photos_not_shown,
                })));
                // Nobody waits for that.
                thumbnails::remove_outdated(&folder, &found.photos, &outdated);
            })
            .context("starting the library scan")?;
        Ok(Self {
            messages: receiver,
            current: Cell::new(None),
        })
    }

    /// What was found once that is all, or `None` while still running.
    pub fn poll(&self) -> Option<Scanned> {
        loop {
            match self.messages.try_recv() {
                Ok(Message::Begin(kind)) => self.current.set(Some(kind)),
                Ok(Message::Done(scanned)) => return Some(*scanned),
                Err(TryRecvError::Empty) => return None,
                Err(TryRecvError::Disconnected) => {
                    tracing::error!("the library scan died; showing an empty library");
                    return Some(Scanned::default());
                }
            }
        }
    }

    /// The content type being scanned, as of the last [`poll`](Self::poll).
    pub fn current(&self) -> Option<ContentKind> {
        self.current.get()
    }
}
