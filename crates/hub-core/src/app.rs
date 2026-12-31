//! The pure application state machine: navigation and view state.
//!
//! [`AppState`] owns the library, the user's collections and the frontend's navigation
//! state. It turns an abstract [`NavInput`] into a state change and, where the
//! input means "do something", an [`Effect`] the orchestrator carries out
//! through the platform ports.
//!
//! The screen is a tab bar over two levels of cards. The home tab has shelves
//! of them, as the [`Layout`] says; every other tab lists collections.
//! Confirming a collection lists its items. The filter panel edits the query behind the
//! open list. Focus is in exactly one [`Zone`] at a time.
//!
//! This module is deliberately **pure**: no ports, no I/O, no time. Given a
//! state and an input it is a deterministic function of the two, so every
//! navigation rule is unit-testable on its own without any platform adapter.
//! The side-effecting half is [`Hub`](crate::hub::Hub).

mod captures;
mod cards;
mod catalog;
mod input;
mod menu;
mod panel;
mod search;
mod shown;
mod start;

use std::cell::OnceCell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;

use hub_traits::Pressed;

use crate::asking::{About, Asking, BiosQuestion};
use crate::browser::Browser;
use crate::captures::Capture;
use crate::collections::{CollectionChange, Collections, Member};
use crate::conditions::Choices;
use crate::edits::{Edits, Layers, Target};
use crate::favorites::Favorites;
use crate::filter::Filter;
use crate::hidden::Hidden;
use crate::language::Texts;
use crate::layout::{Layout, ViewType};
use crate::library::{ContentKind, ItemDetails, ItemId, KeptItem, Library, LibraryItem, Metadata};
use crate::matches::{Candidate, Matches, Question};
use crate::music::{Adding, MusicAction, NowPlaying};
use crate::names::Names;
use crate::network::Network;
use crate::player::{
    ComicSettings, Mode, MusicSettings, Players, ReadingDirection, VideoSettings, scopes_of,
};
use crate::playing::Playing;
use crate::progress::{Progress, Reached};
use crate::query::{Collection, Group, GroupKind, Query};
use crate::settings::{Listing, Looking, Preferences, SettingsPages, SettingsRequest};
use crate::system::System;
use crate::system_update::UpdateState;
use crate::taken::Taken;
use crate::typing::Typing;
use crate::view::{ViewEntry, ViewIcon, ViewJump, Zone};

/// Something the orchestrator must do as a result of an input, beyond updating
/// the view.
///
/// The state machine only *decides*; acting on an effect is the orchestrator's
/// job, because it needs the platform ports the pure core does not hold.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Effect {
    /// The user activated an item; it should be handed to its player.
    Activate(ItemId),
    /// The same, but it should not go on where it was left.
    StartOver(ItemId),
    /// All of this music is to be played, in place of what plays.
    Listen(Target),
    /// These photos are to be shown one after the other.
    Slideshow(Slides),
    /// The user wants to see this video of the screen.
    Watch(Capture),
    /// The player that has the screen should be stopped.
    Stop,
    /// Something is to be done about the music that plays.
    Music(MusicAction),
    /// These tracks are to be added to it.
    Add(Target, Adding),
    /// The favorites changed and should be persisted.
    SaveFavorites,
    /// The settings tab needs something done.
    Settings(SettingsRequest),
    /// The user asked to leave the frontend: went back at the root, and confirmed it.
    Quit,
}

/// The photos of a slideshow.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Slides {
    /// This one, and those around it.
    From(ItemId),
    /// All that are found by this.
    Of(Query),
}

use catalog::Catalog;
pub(crate) use start::Start;

/// The default number of columns the grid uses. The UI reads the value back
/// off the [`View`] so its layout matches the core's navigation.
const DEFAULT_COLUMNS: usize = 6;

/// A tab of the frontend.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab {
    /// The shelves the user chose.
    Home,
    /// The collections of one content type.
    Kind(ContentKind),
    /// The pictures and videos of the screen, if there are any.
    Captures,
    /// Hub's own settings.
    Settings,
}

impl Tab {
    fn title(self, texts: &Texts) -> &'static str {
        match self {
            Tab::Home => texts.home,
            Tab::Kind(kind) => (texts.kinds)(kind),
            Tab::Captures => texts.captures.captures,
            Tab::Settings => texts.settings_tab,
        }
    }

    fn icon(self) -> ViewIcon {
        match self {
            Tab::Home => ViewIcon::Home,
            Tab::Kind(kind) => ViewIcon::Kind(kind),
            Tab::Captures => ViewIcon::Captures,
            Tab::Settings => ViewIcon::Settings,
        }
    }
}

/// A filter the user kept, while its own query is open to be changed.
struct Editing {
    /// The name it was made with.
    name: String,
    /// The query for the collection as such.
    whole: Query,
}

/// The item list opened on top of a tab's collections.
struct OpenList {
    query: Query,
    /// The filter of the user that is being changed here, if it is one.
    editing: Option<Editing>,
    /// What it lists, in order.
    cards: Vec<Card>,
    /// The section each is in.
    sections: Vec<String>,
    /// What can be chosen in the filter panel, once that was asked for.
    choices: OnceCell<Choices>,
    focused: usize,
    /// The list this one was opened from, to go back to.
    below: Option<Box<OpenList>>,
}

impl OpenList {
    /// A list of `query`, still to be filled.
    fn new(query: Query, below: Option<Box<OpenList>>) -> Self {
        Self {
            query,
            editing: None,
            cards: Vec::new(),
            sections: Vec::new(),
            choices: OnceCell::new(),
            focused: 0,
            below,
        }
    }

    /// The collection of the user that this is a part of, through all that was opened since; or
    /// else itself.
    fn outermost(&self) -> &Self {
        let is_own = |open: &Self| matches!(open.query.group_filter(), Some(Group::Own(_)));
        let below = std::iter::successors(self.below.as_deref(), |open| open.below.as_deref());
        below.take_while(|open| is_own(open)).last().unwrap_or(self)
    }

    /// The query for what it is called, and arranged by.
    fn whole(&self) -> &Query {
        let editing = self.editing.as_ref();
        editing.map_or(&self.query, |editing| &editing.whole)
    }

    /// It and those below it.
    fn depth(&self) -> usize {
        1 + self.below.as_ref().map_or(0, |below| below.depth())
    }

    /// Has `change` applied to every query in it and below it.
    fn follow(&mut self, change: &impl Fn(&mut Query)) {
        change(&mut self.query);
        if let Some(editing) = &mut self.editing {
            change(&mut editing.whole);
        }
        self.cards.iter_mut().for_each(|card| card.follow(change));
        if let Some(below) = &mut self.below {
            below.follow(change);
        }
    }
}

/// A search under way.
struct Search {
    typing: Typing,
    /// The list that was open before, to go back to.
    before: Option<OpenList>,
}

/// What a card stands for.
enum Card {
    Collection(Box<Collection>),
    Item(ItemId),
}

impl Card {
    /// Whether both stand for the same.
    fn is_same(&self, other: &Card) -> bool {
        match (self, other) {
            (Card::Item(one), Card::Item(other)) => one == other,
            (Card::Collection(one), Card::Collection(other)) => one.query == other.query,
            _ => false,
        }
    }

    fn follow(&mut self, change: &impl Fn(&mut Query)) {
        if let Card::Collection(collection) = self {
            change(&mut collection.query);
        }
    }
}

/// A shelf of the home tab. Sections with nothing to show have none.
struct HomeShelf {
    /// Which of the layout's shelves it is.
    index: usize,
    title: String,
    cards: Vec<Card>,
    /// `cards`, for display.
    entries: Rc<Vec<ViewEntry>>,
    focused: usize,
    square_covers: bool,
}

/// Where the user is on a tab. What is listed is made anew on coming back; from what it was
/// then, focus finds the same card.
#[derive(Default)]
struct TabPlace {
    collections: Vec<Collection>,
    collection_focus: usize,
    open: Option<OpenList>,
    shelves: Vec<HomeShelf>,
    shelf: usize,
}

impl TabPlace {
    /// Has `change` applied to every query in it.
    fn follow(&mut self, change: &impl Fn(&mut Query)) {
        if let Some(open) = &mut self.open {
            open.follow(change);
        }
        for collection in &mut self.collections {
            change(&mut collection.query);
        }
        let cards = self.shelves.iter_mut().flat_map(|shelf| &mut shelf.cards);
        cards.for_each(|card| card.follow(change));
    }
}

/// The frontend's navigation and view state.
pub struct AppState {
    /// What the library is made of.
    layers: Layers,
    /// What its collections are called.
    names: Names,
    /// The library as it is shown.
    library: Library,
    scanning: bool,
    /// The collections there are.
    catalog: Catalog,
    favorites: Favorites,
    /// How far the user is with each item.
    progress: Progress,
    /// As it is kept.
    layout: Layout,
    /// The same for the collections as they are called.
    shown_layout: Layout,
    /// How many columns a grid has.
    columns: usize,
    tabs: Vec<Tab>,
    /// Where the user was on other tabs, until Hub ends.
    left: Vec<(Tab, TabPlace)>,
    /// Index into `tabs`.
    tab: usize,
    zone: Zone,
    panel_row: usize,
    /// The value that has focus while one is chosen from a list, for that row.
    panel_choice: Option<usize>,
    /// The active tab's collections.
    collections: Vec<Collection>,
    /// The pictures and videos of the screen, the newest first.
    captures: Vec<Capture>,
    /// Whether the focused one is on all of the screen.
    viewing: bool,
    /// Focus within `collections` or `captures`, kept while a list is open so that going
    /// back returns to the collection it was opened from.
    collection_focus: usize,
    open: Option<OpenList>,
    /// The search `open` is the result of, if it is one.
    search: Option<Search>,
    /// The home tab's shelves, while that tab is active.
    shelves: Vec<HomeShelf>,
    /// Index into `shelves` of the focused one.
    shelf: usize,
    /// The settings tab, or the menu of the focused card.
    settings: SettingsPages,
    /// The question that is asked, while [`Zone::Dialog`] has focus.
    asking: Option<Asking>,
    /// Whether the user was asked about drivers, which is done once.
    asked_for_drivers: bool,
    /// What an external player is playing. Nothing else reacts meanwhile.
    playing: Option<Playing>,
    /// The music that goes on while browsing.
    music: Option<NowPlaying>,
    /// Which of [`MusicAction::ALL`] has focus, or had it last.
    music_focus: usize,
    /// Whether a video of the screen is being made.
    recording: bool,
    /// The section just jumped to.
    jump: Option<ViewJump>,
    /// How many jumps there were.
    jumps: usize,
    /// The cards of whichever level is showing.
    entries: Rc<Vec<ViewEntry>>,
}

impl AppState {
    /// A fresh state browsing `library`, with the default grid width.
    pub fn new(library: Library) -> Self {
        Self::with_columns(library, DEFAULT_COLUMNS)
    }

    /// A fresh state browsing `library` with an explicit grid width. `columns`
    /// is clamped to at least 1, so navigation always has a valid row width.
    pub fn with_columns(library: Library, columns: usize) -> Self {
        let mut state = Self {
            layers: Layers {
                scanned: library.clone(),
                ..Layers::default()
            },
            names: Names::default(),
            library,
            scanning: false,
            catalog: Catalog::default(),
            favorites: Favorites::default(),
            progress: Progress::default(),
            layout: Layout::default(),
            shown_layout: Layout::default(),
            columns: columns.max(1),
            tabs: Vec::new(),
            left: Vec::new(),
            tab: 0,
            zone: Zone::Grid,
            panel_row: 0,
            panel_choice: None,
            collections: Vec::new(),
            captures: Vec::new(),
            viewing: false,
            collection_focus: 0,
            open: None,
            search: None,
            shelves: Vec::new(),
            shelf: 0,
            settings: SettingsPages::new(),
            asking: None,
            asked_for_drivers: false,
            playing: None,
            music: None,
            music_focus: MusicAction::TOGGLE,
            recording: false,
            jump: None,
            jumps: 0,
            entries: Rc::default(),
        };
        state.library = state.layers.library(&state.names);
        state.catalogue();
        state.set_layout(Layout::default());
        state
    }

    /// The library being browsed.
    pub fn library(&self) -> &Library {
        &self.library
    }

    /// The library to look up what is missing in: as the user names things, and without
    /// what services have answered.
    pub fn library_for_lookups(&self) -> Library {
        self.layers.for_lookups()
    }

    /// Arranges the frontend by `layout`, starting on its first tab.
    pub fn set_layout(&mut self, layout: Layout) {
        self.apply_layout(layout);
        self.left.clear();
        self.leave_tab();
        self.zone = Zone::Grid;
        self.enter_tab(0);
    }

    /// Arranges the frontend by `layout`, leaving the user where they are.
    pub fn rearrange(&mut self, layout: Layout) {
        let tab = self.tabs[self.tab];
        if layout.home != self.layout.home {
            // Its shelves are known by their places.
            self.forget_place(Tab::Home);
        }
        self.apply_layout(layout);
        match self.tabs.iter().position(|other| *other == tab) {
            Some(index) => {
                self.tab = index;
                self.refresh();
            }
            None => {
                self.leave_tab();
                self.viewing = false;
                self.asking = None;
                self.zone = Zone::Grid;
                self.enter_tab(0);
            }
        }
    }

    fn apply_layout(&mut self, layout: Layout) {
        let has_home = layout.home.iter().any(|shelf| !shelf.hidden);
        let home = has_home.then_some(Tab::Home);
        let kinds = ContentKind::ALL.map(Tab::Kind);
        let tabs = home.into_iter().chain(kinds);
        let captures = (!self.captures.is_empty()).then_some(Tab::Captures);
        let tabs = tabs.chain(captures);
        self.tabs = tabs.chain([Tab::Settings]).collect();
        self.shown_layout = self.names.layout(&layout);
        self.layout = layout;
    }

    /// Supplies what the settings tab shows.
    pub fn set_preferences(&mut self, preferences: Preferences) {
        let is_reworded = preferences.language != self.settings.language()
            || preferences.time.date != self.preferences().time.date;
        let had_to_sign_in = self.has_to_sign_in();
        let tried_display = self.tries_display();
        let had_drivers = self.has_new_drivers();
        self.settings.set_preferences(preferences);
        self.follow_sign_in(had_to_sign_in);
        self.follow_display(tried_display);
        self.follow_drivers(had_drivers);
        if is_reworded {
            self.update();
        }
    }

    /// What the settings tab shows.
    pub fn preferences(&self) -> &Preferences {
        self.settings.preferences()
    }

    /// Whether nothing can be reached before a page of the network was seen, and there is something to
    /// open that with.
    fn has_to_sign_in(&self) -> bool {
        let Preferences {
            network, browser, ..
        } = self.preferences();
        let sign_in = network
            .as_ref()
            .and_then(|network| network.sign_in.as_ref());
        sign_in.is_some() && *browser == Some(Browser::Ready)
    }

    /// Asks once whether to open that page, unless something else has the screen. It is also in
    /// the settings.
    fn follow_sign_in(&mut self, had_to: bool) {
        let asked = self.asking.as_ref().map(|asking| &asking.about);
        match (self.has_to_sign_in(), asked) {
            (true, None) if !had_to && !self.is_playing() => self.ask(About::SigningIn),
            (false, Some(About::SigningIn)) => self.stop_asking(),
            _ => {}
        }
    }

    /// Whether a display is on trial.
    fn tries_display(&self) -> bool {
        let displays = self.preferences().displays.as_ref();
        displays.is_some_and(|displays| displays.is_on_trial)
    }

    /// Asks once whether to go on with that, for as long as it is so.
    fn follow_display(&mut self, had_trial: bool) {
        let asked = self.asking.as_ref().map(|asking| &asking.about);
        match (self.tries_display(), asked) {
            (true, _) if !had_trial => self.ask(About::KeepingDisplay),
            (false, Some(About::KeepingDisplay)) => self.stop_asking(),
            _ => {}
        }
    }

    /// Whether drivers that were asked for wait for the computer to start again.
    fn has_new_drivers(&self) -> bool {
        let preferences = self.preferences();
        let update = preferences.system_update.as_ref();
        preferences.drivers.is_asked_for
            && update.is_some_and(|update| update.state == UpdateState::Ready)
    }

    /// Asks once about drivers that are missing, as soon as they could be had, and once more when they are
    /// there. Both are also in the settings.
    fn follow_drivers(&mut self, had_new: bool) {
        if self.asking.is_some() || self.is_playing() {
            return;
        }
        if self.has_new_drivers() && !had_new {
            return self.ask(About::DriversReady);
        }
        let Preferences {
            network, drivers, ..
        } = self.preferences();
        let is_connected = network.as_ref().is_some_and(Network::is_connected);
        // At the first start that is one of the things to choose from.
        let is_time = is_connected && !drivers.is_refused && !self.settings.is_first_start();
        if is_time && !self.asked_for_drivers {
            self.ask_for_drivers();
        }
    }

    /// Asks whether to install the drivers that are missing, if some are.
    pub fn ask_for_drivers(&mut self) {
        let Preferences {
            drivers,
            system_update,
            ..
        } = self.preferences();
        // Then another system is being made, or waits already.
        let is_busy = system_update
            .as_ref()
            .is_some_and(|update| update.state.is_under_way());
        if drivers.missing.is_empty() || is_busy {
            return;
        }
        let (which, size) = (drivers.missing.clone(), drivers.size());
        self.asked_for_drivers = true;
        self.ask(About::Drivers { which, size });
    }

    /// What is to be looked for, for what the user sees.
    pub fn looking(&self) -> Option<Looking> {
        let is_seen = self.on_settings() && !self.is_playing();
        is_seen.then(|| self.settings.looking()).flatten()
    }

    /// What to say, in the language that is set.
    fn texts(&self) -> &'static Texts {
        self.settings.language().texts()
    }

    /// Takes what is typed so far where a text is being entered.
    pub fn edit_text(&mut self, text: &str) {
        match &mut self.search {
            Some(search) if self.zone == Zone::Typing => {
                search.typing.set_text(text);
                self.run_search();
            }
            _ => self.settings.edit(text),
        }
    }

    /// Takes the text that was entered. For the settings tab, something may need doing.
    pub fn submit_text(&mut self, text: &str) -> Option<SettingsRequest> {
        if self.zone != Zone::Typing {
            let request = self.settings.submit(text);
            self.end_settings();
            return request;
        }
        self.edit_text(text);
        self.finish_typing();
        None
    }

    /// Shows a folder in the settings tab's folder browser.
    pub fn set_listing(&mut self, listing: Listing) {
        self.settings.set_listing(listing);
    }

    /// Tells the user, on the settings tab, what came of a request.
    pub fn set_settings_message(&mut self, message: String) {
        self.settings.set_message(message);
    }

    /// Shows the emulators there are in the settings, as there is none for what was to be played.
    pub fn show_emulators(&mut self) {
        let settings = self.tabs.iter().position(|tab| *tab == Tab::Settings);
        self.switch_tab(settings.unwrap_or(0));
        self.settings.show_emulators();
    }

    /// Opens `tab` from its top, whatever the user was doing. Returns whether there is such a tab
    /// now.
    pub fn open_tab(&mut self, tab: Tab) -> bool {
        self.forget_place(tab);
        let at = self.tabs.iter().position(|other| *other == tab);
        if let Some(at) = at {
            self.switch_tab(at);
        }
        at.is_some()
    }

    /// The tab that is open.
    pub fn tab(&self) -> Tab {
        self.tabs[self.tab]
    }

    /// Says or asks something about BIOS files, in place of what was asked before.
    pub fn ask_for_bios(&mut self, question: BiosQuestion) {
        self.ask(About::Bios(question));
    }

    /// What is said or asked about BIOS files now.
    pub fn bios_question(&self) -> Option<&BiosQuestion> {
        match &self.asking.as_ref()?.about {
            About::Bios(question) => Some(question),
            _ => None,
        }
    }

    /// Asks nothing any more, and leaves the user where they were.
    pub fn stop_asking(&mut self) {
        if let Some(asking) = self.asking.take() {
            self.zone = asking.from;
        }
    }

    fn ask(&mut self, about: About) {
        let from = self.asking.take().map_or(self.zone, |asking| asking.from);
        self.asking = Some(Asking {
            about,
            focused: 0,
            from,
        });
        self.zone = Zone::Dialog;
    }

    /// Whether the user is where the settings show the emulator with this id.
    pub fn shows_emulator(&self, id: &str) -> bool {
        self.asking.is_none() && self.on_settings() && self.settings.shows_emulator(id)
    }

    /// Marks whether a library scan is running.
    pub fn set_scanning(&mut self, scanning: bool) {
        self.scanning = scanning;
        self.settings.set_scanning(scanning);
    }

    /// The favorites.
    pub fn favorites(&self) -> &Favorites {
        &self.favorites
    }

    /// What counts for `comic` in the settings of `players`, and the direction it has if it
    /// does not say its own.
    pub fn comic_settings(
        &self,
        comic: &LibraryItem,
        players: &Players,
    ) -> (ComicSettings, Option<ReadingDirection>) {
        players.for_comic(&scopes_of(comic, &self.names))
    }

    /// What to play when the user opens the track `id`, and its place there: the list that is
    /// open, or else its album. What a search finds is no list to listen to. An album that was
    /// opened from a collection of the user goes on with the rest of that.
    pub fn tracks_around(&self, id: ItemId) -> (Vec<&LibraryItem>, usize) {
        let open = self.open.as_ref().filter(|_| self.search.is_none());
        let open = open.map(|open| open.outermost().query.run(&self.library));
        // It need not be in what is open: the command line can name any.
        let open = open.filter(|open| open.iter().any(|item| item.id == id));
        let mut tracks = match (open, self.library.get(id)) {
            (Some(open), _) => open,
            (None, Some(item)) => {
                let mut groups = Group::of(item).into_iter();
                let album = groups.find(|group| group.kind_of_group() == GroupKind::Album);
                album.map_or_else(
                    || vec![item],
                    |album| Query::group(album).run(&self.library),
                )
            }
            (None, None) => Vec::new(),
        };
        tracks.retain(|item| item.kind() == ContentKind::Music);
        let place = tracks.iter().position(|item| item.id == id);
        (tracks, place.unwrap_or(0))
    }

    /// What to show when the user opens the photo `id`, and its place there: the photos of the
    /// list it is in, as they are on the screen, whatever that is. If it is in none, its album, or
    /// else all.
    pub fn photos_around(&self, id: ItemId) -> (Vec<&LibraryItem>, usize) {
        let cards = self.listed().iter();
        let ids = cards.filter_map(|card| match card {
            Card::Item(id) => Some(*id),
            Card::Collection(_) => None,
        });
        let mut photos: Vec<_> = ids.filter_map(|id| self.library.get(id)).collect();
        if !photos.iter().any(|photo| photo.id == id) {
            let album = self.library.get(id).map(Group::of);
            let mut album = album.into_iter().flatten();
            let album = album.find(|group| group.kind_of_group() == GroupKind::Photos);
            let query = album.map_or_else(|| Query::kind(Some(ContentKind::Photo)), Query::group);
            photos = query.run(&self.library);
        }
        photos.retain(|item| item.kind() == ContentKind::Photo);
        let place = photos.iter().position(|item| item.id == id);
        (photos, place.unwrap_or(0))
    }

    /// The photos of a slideshow, and the place there of the one it begins with.
    pub fn slides(&self, slides: &Slides) -> (Vec<&LibraryItem>, usize) {
        match slides {
            Slides::From(id) => self.photos_around(*id),
            Slides::Of(query) => {
                let mut photos = query.run(&self.library);
                photos.retain(|item| item.kind() == ContentKind::Photo);
                (photos, 0)
            }
        }
    }

    /// The cards of the list or the shelf that has focus.
    fn listed(&self) -> &[Card] {
        match &self.open {
            Some(open) => &open.cards,
            None if self.on_shelves() => {
                let shelf = self.shelves.get(self.shelf);
                shelf.map_or(&[], |shelf| &shelf.cards)
            }
            None => &[],
        }
    }

    /// Gives focus to the item `id` where that is in the list that is open or on the same shelf:
    /// the user went on to it in its player.
    pub fn go_to(&mut self, id: ItemId) {
        let is_it = |card: &Card| matches!(card, Card::Item(other) if *other == id);
        let Some(place) = self.listed().iter().position(is_it) else {
            return;
        };
        match &mut self.open {
            Some(open) => open.focused = place,
            None => self.shelves[self.shelf].focused = place,
        }
    }

    /// The tracks that `target` stands for, in the order they are played.
    pub fn tracks_of(&self, target: &Target) -> Vec<&LibraryItem> {
        let mut tracks = match target {
            Target::Item(id) => self.library.get(*id).into_iter().collect(),
            Target::Groups(groups) => groups.first().map_or_else(Vec::new, |group| {
                Query::group(self.names.shown(group)).run(&self.library)
            }),
        };
        tracks.retain(|item| item.kind() == ContentKind::Music);
        tracks
    }

    /// What to play when the user opens the video `id`, and its place there: every episode of
    /// its show, wherever it was opened, or a movie alone.
    pub fn episodes_around(&self, id: ItemId) -> (Vec<&LibraryItem>, usize) {
        let Some(place) = self.library.place_of(id) else {
            return (Vec::new(), 0);
        };
        let work = self.library.work_at(place);
        let episodes = work.map_or(std::slice::from_ref(&place), |(_, _, episodes)| episodes);
        let at = episodes.iter().position(|episode| *episode == place);
        let items = episodes.iter().map(|at| &self.library.items()[*at]);
        (items.collect(), at.unwrap_or(0))
    }

    /// What is set for `track` in the settings of `players` by more than all music.
    pub fn track_settings(&self, track: &LibraryItem, players: &Players) -> MusicSettings {
        players.for_track(&scopes_of(track, &self.names))
    }

    /// The mode that the settings of `players` have for `track`.
    pub fn track_mode(&self, track: &LibraryItem, players: &Players) -> Mode {
        players.mode_of_track(&scopes_of(track, &self.names))
    }

    /// What is set for `video` in the settings of `players` by more than all videos.
    pub fn video_settings(&self, video: &LibraryItem, players: &Players) -> VideoSettings {
        players.for_video(&scopes_of(video, &self.names))
    }

    /// The filter that the settings of `players` have for `video`.
    pub fn video_filter(&self, video: &LibraryItem, players: &Players) -> Filter {
        players.filter_of_video(&scopes_of(video, &self.names))
    }

    /// The mode that the settings of `players` have for `video`.
    pub fn video_mode(&self, video: &LibraryItem, players: &Players) -> Mode {
        players.mode_of_video(&scopes_of(video, &self.names))
    }

    /// How far the user is with each item.
    pub fn progress(&self) -> &Progress {
        &self.progress
    }

    /// Restores how far the user is with each item.
    pub fn set_progress(&mut self, progress: Progress) {
        self.progress = progress;
        self.follow_statuses();
    }

    /// Notes how far the item `id`, of a `kind`, was gone through at a `time`, in seconds since
    /// the Unix epoch, and returns whether that was worth it.
    pub fn note(&mut self, id: ItemId, kind: ContentKind, reached: Reached, time: i64) -> bool {
        let is_news = self.progress.note(id, kind, reached, time);
        if is_news {
            self.follow_statuses();
        }
        is_news
    }

    /// Takes the user's word that they are through with the item `id`, or have not begun it, and
    /// returns how far that is.
    pub fn mark_finished(&mut self, id: ItemId, finished: bool, time: i64) -> Reached {
        let reached = self.progress.mark(id, finished, time);
        self.follow_statuses();
        reached
    }

    /// Notes that the item `id` was played or heard once more, at a `time`, and returns how far
    /// that is.
    pub fn count(&mut self, id: ItemId, time: i64) -> Reached {
        let reached = self.progress.count(id, time);
        self.follow_statuses();
        reached
    }

    /// Marks `item` as a favorite, or no longer, as `on` says. Returns whether that is new.
    pub fn mark(&mut self, item: KeptItem, on: bool) -> bool {
        let is_new = self.favorites.set(item, on);
        if is_new {
            self.follow_marks();
        }
        is_new
    }

    /// The collections the user made.
    pub fn own(&self) -> &Collections {
        &self.layers.own
    }

    /// Restores the collections the user made, e.g. from disk at startup.
    pub fn set_own(&mut self, own: Collections) {
        self.layers.own = own;
        self.derive();
    }

    /// Changes the user's collections, and returns whether that changed anything. The user stays
    /// where they are.
    pub fn change_own(&mut self, change: &CollectionChange) -> bool {
        let mut own = self.layers.own.clone();
        let member = |target: &Target| match target {
            Target::Item(id) => Some(Member::Item(self.library.get(*id)?.kept())),
            Target::Groups(groups) => groups.first().cloned().map(Member::Collection),
        };
        let is_new = match change {
            CollectionChange::Add(name, target) => {
                member(target).is_some_and(|member| own.add(name, member))
            }
            CollectionChange::New(name, target) => {
                let name = own.free_name(name, &self.names);
                member(target).is_some_and(|member| own.add(&name, member))
            }
            CollectionChange::Swap(name, one, other) => own.swap(name, *one, *other),
            CollectionChange::Remove(name, target) => own.remove(name, target),
            CollectionChange::Filter(name, query) => {
                let is_new = own.filter(name, query.clone());
                let open = self.open.as_mut();
                if let Some(open) = open.filter(|_| is_new)
                    && let Some(editing) = open.editing.take_if(|editing| editing.name == *name)
                {
                    open.query = editing.whole;
                }
                is_new
            }
            CollectionChange::Save(name, query) => {
                let name = own.free_name(name, &self.names);
                let is_new = own.filter(&name, query.clone());
                self.follow_saved(name, query);
                is_new
            }
            CollectionChange::Delete(name) => own.delete(name),
        };
        if is_new {
            self.set_own(own);
        }
        is_new
    }

    /// Has the list that `query` is kept from be the collection `name` that it is now.
    fn follow_saved(&mut self, name: String, query: &Query) {
        if let Some(open) = &mut self.open
            && self.names.origin(&open.query) == *query
        {
            let whole = Query::group(Group::Own(name));
            open.query = whole.within_kind(open.query.content_kind());
            open.editing = None;
        }
    }

    /// Has the collection `group` be no favorite any more. Returns whether it was one.
    pub fn forget_favorite(&mut self, group: &Group) -> bool {
        let was_one = self.favorites.groups().any(|marked| marked == group);
        if was_one {
            self.favorites.toggle_groups(std::slice::from_ref(group));
            self.follow_marks();
        }
        was_one
    }

    /// Restores the favorites, e.g. from disk at startup.
    pub fn set_favorites(&mut self, favorites: Favorites) {
        self.favorites = favorites;
        self.follow_marks();
    }

    /// Replaces what is on disk, when a scan finishes, and forgets what services answered.
    /// The user stays where they are: focus follows the focused collection or item if it
    /// still exists, and otherwise stays as near as the new list allows.
    pub fn replace_library(&mut self, scanned: Library) {
        if self.library.items().is_empty() {
            // The user has not been anywhere: Home begins at the top, not at the shelf of
            // their own collections, which needs no library.
            self.shelves.clear();
            self.shelf = 0;
            self.left.clear();
        }
        self.layers.scanned = scanned;
        self.layers.found.clear();
        self.follow_names();
        self.derive();
    }

    /// Takes everything the user entered about items. As with
    /// [`replace_library`](Self::replace_library), the user stays where they are.
    pub fn set_edits(&mut self, edits: Edits) {
        if edits == self.layers.edits {
            return;
        }
        self.layers.edits = edits;
        self.follow_names();
        self.derive();
    }

    /// Has what is on the screen go along with new names of collections.
    fn follow_names(&mut self) {
        let before = std::mem::replace(&mut self.names, self.layers.names());
        if self.names == before {
            return;
        }
        let names = self.names.clone();
        let follow = |query: &mut Query| *query = names.query(&before.origin(query));
        let mut search = self.search.take();
        if let Some(before) = search.as_mut().and_then(|search| search.before.as_mut()) {
            before.follow(&follow);
        }
        let mut here = self.leave_tab();
        here.follow(&follow);
        self.come_to(here);
        self.search = search;
        for (_, place) in &mut self.left {
            place.follow(&follow);
        }
    }

    /// Takes everything the user said about entries of services. The next lookup follows it.
    pub fn set_matches(&mut self, matches: Matches) {
        self.layers.matches = matches;
        self.refresh();
    }

    /// Takes the items the user does not want to see. As with
    /// [`replace_library`](Self::replace_library), the user stays where they are.
    pub fn set_hidden(&mut self, hidden: Hidden) {
        if hidden != self.layers.hidden {
            self.layers.hidden = hidden;
            self.derive();
        }
    }

    /// Shows, in a menu, what a service answered.
    pub fn set_candidates(&mut self, question: &Question, answer: Result<Vec<Candidate>, String>) {
        self.settings.set_candidates(question, answer);
    }

    /// Shows on the settings tab how far asking for the buttons of a gamepad is: whether it
    /// has each of [`Control::ASKED`](hub_traits::Control::ASKED) so far, or `None` once that is
    /// over.
    pub fn set_assigning(&mut self, given: Option<Vec<bool>>) {
        self.settings.set_assigning(given);
    }

    /// Shows whether something is to be pressed for the button of a console that has focus.
    pub fn set_hearing(&mut self, hearing: bool) {
        self.settings.set_hearing(hearing);
    }

    /// What there is to do as this was `pressed` for the button of a console that has focus.
    pub fn heard(&self, pressed: Pressed) -> Option<SettingsRequest> {
        self.settings.heard(pressed)
    }

    /// Takes everything services have answered, in place of what they had before.
    pub fn set_found(&mut self, found: HashMap<ItemId, Metadata>) {
        if found != self.layers.found {
            self.layers.found = found;
            self.derive();
        }
    }

    /// Takes more that services have answered, which counts over what they had before.
    pub fn add_found(&mut self, found: HashMap<ItemId, Metadata>) {
        if found.is_empty() {
            return;
        }
        let changed: HashSet<_> = found.keys().copied().collect();
        for (id, mut metadata) in found {
            if let Some(earlier) = self.layers.found.get(&id) {
                metadata.fill(earlier);
            }
            self.layers.found.insert(id, metadata);
        }
        self.dress(&changed);
    }

    /// Takes covers of items on disk that had none, which count as if they had been found
    /// with them.
    pub fn add_covers(&mut self, covers: HashMap<ItemId, PathBuf>) {
        let changed: HashSet<_> = covers.keys().copied().collect();
        for item in self.layers.scanned.items_mut() {
            if let (None, Some(cover)) = (&item.metadata.cover, covers.get(&item.id)) {
                item.metadata.cover = Some(cover.clone());
            }
        }
        self.dress(&changed);
    }

    /// Takes in when photos were taken, which was read in them.
    pub fn set_taken(&mut self, read: &HashMap<ItemId, Taken>) {
        let mut is_other = false;
        for item in self.layers.scanned.items_mut() {
            let (Some(read), ItemDetails::Photo { taken, .. }) =
                (read.get(&item.id), &mut item.details)
            else {
                continue;
            };
            if *taken != Some(*read) {
                *taken = Some(*read);
                item.metadata.year = Some(read.year());
                is_other = true;
            }
        }
        if is_other {
            // What is where goes by that.
            self.derive();
        }
    }

    /// Shows the items in `changed` anew. Only these, as this happens often while more is
    /// being found.
    fn dress(&mut self, changed: &HashSet<ItemId>) {
        // They are in the same order.
        let items = self.library.items_mut().zip(self.layers.visible());
        for (shown, scanned) in items {
            if changed.contains(&scanned.id) {
                let mut anew = self.layers.shown(scanned, &self.names);
                anew.favorite = shown.favorite;
                *shown = anew;
            }
        }
        self.update();
    }

    /// Makes the library anew from what it is made of.
    fn derive(&mut self) {
        self.names = self.layers.names();
        self.shown_layout = self.names.layout(&self.layout);
        self.settings.set_names(self.names.clone());
        self.library = self.layers.library(&self.names);
        self.update();
    }

    /// Shows what became of the library, or of what is known about it.
    fn update(&mut self) {
        let games = self.library.items().iter().filter(|item| {
            matches!(&item.details, ItemDetails::Game { system, .. } if system == System::Pc.label())
        });
        let titles = games.map(|game| (game.source.clone(), game.title.clone()));
        self.settings.set_pc_titles(titles.collect());
        self.catalogue();
        self.settings.set_of_photos(self.collections_of_photos());
        self.refresh();
    }

    /// The content type the active tab shows, or `None` if it is not for one.
    pub fn tab_kind(&self) -> Option<ContentKind> {
        match self.tabs[self.tab] {
            Tab::Kind(kind) => Some(kind),
            Tab::Home | Tab::Captures | Tab::Settings => None,
        }
    }

    /// The content type whose theme the cards are shown in. Home has none, nor has what a
    /// search finds, which can be of any type: they have Hub's own look.
    fn theme(&self) -> Option<ContentKind> {
        self.tab_kind().filter(|_| self.search.is_none())
    }

    /// Whether the home tab's shelves are showing.
    fn on_shelves(&self) -> bool {
        self.open.is_none() && self.tabs[self.tab] == Tab::Home
    }

    /// Whether the settings are showing, or a menu.
    pub fn is_in_settings(&self) -> bool {
        self.on_settings() && !self.in_menu() && self.asking.is_none() && !self.is_playing()
    }

    /// Whether these pages are showing, for the settings or for a menu.
    fn on_settings(&self) -> bool {
        self.in_menu() || (self.open.is_none() && self.tabs[self.tab] == Tab::Settings)
    }

    /// How the list showing is laid out.
    fn view_type(&self) -> ViewType {
        match &self.open {
            Some(open) => self.shown_layout.of_query(open.whole(), self.theme()),
            // Shelves and settings are arranged in their own way.
            None => self
                .tab_kind()
                .map_or_else(ViewType::default, |kind| self.layout.of_tab(kind)),
        }
    }

    /// Says that an external player has the screen, with something called `title`, which is
    /// `item` if it is of the library.
    pub fn set_playing(&mut self, title: String, item: Option<ItemId>) {
        self.playing = Some(Playing::new(title, item));
    }

    /// Says that no external player has the screen any more, which leaves the user where they
    /// were.
    pub fn end_playing(&mut self) {
        self.playing = None;
    }

    /// Whether an external player has the screen.
    pub fn is_playing(&self) -> bool {
        self.playing.is_some()
    }

    /// What an external player has on the screen: what it is called, and its type if that is
    /// known.
    pub fn on_screen(&self) -> Option<(Option<ContentKind>, &str)> {
        let playing = self.playing.as_ref()?;
        let item = playing.item().and_then(|id| self.library.get(id));
        let title = playing.title();
        let is_music = |music: &&NowPlaying| music.title == title;
        let music = self.music.as_ref().filter(is_music);
        let kind = item.map(LibraryItem::kind);
        Some((kind.or(music.map(|_| ContentKind::Music)), title))
    }

    /// Says whether a video of the screen is being made.
    pub fn set_recording(&mut self, recording: bool) {
        self.recording = recording;
    }

    /// Says what the music-player plays, or that it plays nothing.
    pub fn set_now_playing(&mut self, music: Option<NowPlaying>) {
        self.music = music;
        if self.music.is_none() && self.zone == Zone::Music {
            self.zone = Zone::Tabs;
        }
    }

    /// The music that goes on while browsing.
    pub fn now_playing(&self) -> Option<&NowPlaying> {
        self.music.as_ref()
    }
}

#[cfg(test)]
mod tests;
