//! The settings tab: pages of rows, built from what is configured now.
//!
//! Like the rest of the core this is pure. The adapter supplies the current
//! [`Preferences`]; a page turns them into rows, and acting on a row yields a
//! [`SettingsRequest`]. The adapter carries it out, stores it, and supplies the
//! preferences again, so a page always shows what is really in effect.
//!
//! The menu of an item or a collection is made of the same pages.
//!
//! The first page lists the sections. It stays in view beside the page that is open,
//! or beside a preview of the one the focused section opens.

mod bluetooth;
mod captures;
mod collections;
mod content;
mod controls;
mod details;
mod display;
mod emulators;
mod files;
mod first_start;
mod gamepads;
mod input;
mod interface;
mod library;
mod matching;
mod menu;
mod network;
mod pc;
mod player;
mod shelves;
mod sound;
mod time;
mod utilities;

use std::collections::HashMap;
use std::fmt;
use std::path::PathBuf;

use hub_traits::{Device, Gamepad, NavInput};

use crate::asking::{BiosQuestion, Ending};
use crate::bluetooth::{Bluetooth, BluetoothRequest};
use crate::browser::Browser;
use crate::collections::CollectionChange;
use crate::controls::Drawing;
use crate::display::{DisplayRequest, Displays};
use crate::drivers::{DriverRequest, Drivers};
use crate::drives::Drive;
use crate::edits::{Edit, Field, Target};
use crate::emulator::{Emulator, Offer, Upkeep};
use crate::hardware::{self, GraphicsCard};
use crate::hidden::Hidden;
use crate::idle::IdleShow;
use crate::input::{GamepadStyle, InputStyle, KeyboardStyle, MouseStyle};
use crate::language::{Language, Texts};
use crate::layout::{Layout, Which};
use crate::library::{ContentKind, ItemId};
use crate::matches::{Match, Question, Service};
use crate::music::{Adding, Music, MusicPlace, Soundtrack};
use crate::names::Names;
use crate::network::{Network, NetworkRequest, WifiId};
use crate::output::{Output, SystemSound};
use crate::pc::PcGame;
use crate::player::{
    ComicSettings, Core, GameSettings, Installed, Mode, MusicSettings, Players, Scope,
    VideoSettings,
};
use crate::system::System;
use crate::system_update::{SystemUpdate, UpdateRequest};
use crate::time::TimeStyle;
use crate::typing::{Typed, Typing};
use crate::view::{ViewChoices, ViewControl, ViewIcon, ViewSettings, ViewSettingsRow, ViewTyping};

use collections::Naming;
pub(crate) use collections::{Choice, Lists, OwnList};
use controls::COLUMNS;
use emulators::Part;
use files::Browse;
use matching::Asked;
pub(crate) use menu::Subject;
use network::{AddressDraft, AddressPart, has_page};

/// How large the interface can be, in percent of what fits the screen best.
pub const SIZES: [u32; 4] = [80, 90, 100, 110];
/// The colors that what is on or chosen can have, in red, green and blue. The first is the usual
/// one.
pub const ACCENTS: [[u8; 3]; 6] = [
    [0x7d, 0xa2, 0xff],
    [0x5f, 0xd0, 0xc5],
    [0x4f, 0xd6, 0xa0],
    [0xf2, 0xb0, 0x5e],
    [0xff, 0x8a, 0x6b],
    [0xf1, 0x83, 0xc0],
];

/// The size where the user has not chosen one.
pub const DEFAULT_SIZE: u32 = 100;

/// How loud Hub is, in percent. At 0 there is nothing to hear.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Volumes {
    /// Of the sounds of the interface.
    pub sounds: u32,
    /// Of background music.
    pub music: u32,
}

impl Default for Volumes {
    fn default() -> Self {
        Self {
            sounds: 50,
            music: 30,
        }
    }
}

/// What is configured now, as far as the settings tab shows it.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct Preferences {
    /// The themes of each content type.
    pub themes: Vec<Themes>,
    /// The folders that are scanned, per use.
    pub folders: Vec<Folders>,
    /// How the screens are arranged.
    pub layout: Layout,
    /// Whether metadata is looked up online.
    pub online: bool,
    /// The services the user has given a key for.
    pub keys: Vec<Service>,
    /// The language of the interface.
    pub language: Language,
    /// Whether Hub fills the screen.
    pub fullscreen: bool,
    /// Whether Shift+Tab opens the overlay.
    pub overlay_key: bool,
    /// How large the interface is, as one of [`SIZES`].
    pub size: u32,
    /// The color of what is on or chosen, as one of [`ACCENTS`].
    pub accent: [u8; 3],
    /// How dates and times are shown.
    pub time: TimeStyle,
    /// How loud it is.
    pub volumes: Volumes,
    /// What music is chosen.
    pub music: Soundtrack,
    /// How the keyboard, the mouse and gamepads are set up.
    pub input: InputStyle,
    /// The gamepads that are connected.
    pub gamepads: Vec<Gamepad>,
    /// How players are set up.
    pub players: Players,
    /// The cores there are for games.
    pub cores: Vec<Core>,
    /// The emulators besides the RetroArch that comes with Hub.
    pub emulators: Vec<Emulator>,
    /// The photos that show while nobody uses Hub.
    pub idle: IdleShow,
    /// How many photos are left out, as they cannot be shown on this machine.
    pub photos_not_shown: usize,
    /// Whether H.264 is played by the codec of Cisco. Nothing if this machine has one of its own.
    pub codec: Option<bool>,
    /// How it is with the browser that comes with Hub, if there is one for this machine.
    pub browser: Option<Browser>,
    /// Whether content can have a part of the screen, with something around it.
    pub decorates: bool,
    /// The games for the PC that the user added.
    pub pc_games: Vec<PcGame>,
    /// Those that Hub can install, whether it has or not.
    pub offers: Vec<Offer>,
    /// The consoles there are games for.
    pub consoles: Vec<System>,
    /// How it is with the RetroArch that comes with Hub.
    pub retroarch: Upkeep,
    /// Everywhere that sound can come out now.
    pub outputs: Vec<Output>,
    /// The one that is chosen, and none if it is up to the system.
    pub output: Option<Output>,
    pub sound: SystemSound,
    /// What there is to show on. Nothing if that is not known.
    pub displays: Option<Displays>,
    /// Nothing if nobody can be asked about it, here and below.
    pub network: Option<Network>,
    pub bluetooth: Option<Bluetooth>,
    /// What the machine is made of. Nothing on a desktop, which can show that.
    pub hardware: Vec<hardware::Part>,
    /// What games can be drawn by.
    pub graphics_cards: Vec<GraphicsCard>,
    /// How it is with drivers that Fedora leaves out. None are missing on a desktop.
    pub drivers: Drivers,
    /// How far the machine is with updates. Nothing on a desktop, which sees to that.
    pub system_update: Option<SystemUpdate>,
    /// The drives that can be taken out. None on a desktop, which sees to that.
    pub drives: Vec<Drive>,
    /// Whether the computer can be started again and turned off from here.
    pub ends_computer: bool,
    /// What is chosen for players but not installed.
    pub gone: Vec<Installed>,
    /// The items the user does not want to see.
    pub hidden: Hidden,
}

/// The themes for one content type.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Themes {
    /// The type.
    pub kind: ContentKind,
    /// What there is to choose from, in the order to list it.
    pub choices: Vec<ThemeChoice>,
    /// The [`id`](ThemeChoice::id) of the one on screen.
    pub chosen: String,
    /// Why it cannot be changed here, if so.
    pub locked: Option<String>,
    /// What the user can change about that one.
    pub fields: Vec<ThemeField>,
}

/// Something about a theme that its maker lets the user change (ADR-0045).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ThemeField {
    /// What it is called in the theme.
    pub name: String,
    /// What it is called for the user.
    pub label: String,
    /// What there is to choose from, in order.
    pub options: Vec<FieldOption>,
    /// Whether the options go from the least to the most, rather than around.
    pub is_range: bool,
    /// The [`value`](FieldOption::value) of the option in use.
    pub value: String,
    /// That of the theme's own.
    pub original: String,
}

/// One value a [`ThemeField`] can have.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct FieldOption {
    /// The value, as it is stored.
    pub value: String,
    /// What to call it. Empty for a color without a name.
    pub label: String,
    /// The color it is, in red, green and blue.
    pub color: Option<[u8; 3]>,
}

/// An installed theme.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ThemeChoice {
    /// What it is chosen by.
    pub id: String,
    /// Its name.
    pub name: String,
    /// Why it cannot be used, if so.
    pub problem: Option<String>,
}

/// What is to be looked for while a page about it is open.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Looking {
    Networks,
    BluetoothDevices,
}

/// Text that must not be logged.
#[derive(Clone, PartialEq, Eq)]
pub struct Secret(pub String);

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret")
    }
}

/// What folders are for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FolderUse {
    /// Content of a type.
    Content(ContentKind),
    /// RetroArch's playlists, which name games.
    Playlists,
    /// RetroArch's thumbnails, which are covers of games.
    Thumbnails,
}

impl FolderUse {
    /// Every use.
    pub const ALL: [Self; 7] = [
        Self::Content(ContentKind::Game),
        Self::Content(ContentKind::Video),
        Self::Content(ContentKind::Music),
        Self::Content(ContentKind::Comic),
        Self::Content(ContentKind::Photo),
        Self::Playlists,
        Self::Thumbnails,
    ];
}

/// The folders scanned for one use.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Folders {
    /// What they are for.
    pub of: FolderUse,
    /// The folders.
    pub paths: Vec<PathBuf>,
    /// Whether they are the usual places, rather than chosen by the user.
    pub default: bool,
}

/// The files to list besides folders while browsing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Files {
    /// None: a folder is to be chosen.
    None,
    /// Presets of shaders.
    Shaders,
    /// Images.
    Images,
    /// Music that can be played in the background.
    Music,
    /// Programs.
    Programs,
}

/// What is in a folder being browsed.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct Listing {
    /// The folder. Empty for the place above all others, which cannot be chosen.
    pub path: PathBuf,
    /// The one above it, if there is one.
    pub parent: Option<PathBuf>,
    /// The folders in it, in the order to list them.
    pub folders: Vec<PathBuf>,
    /// The files in it, of those asked for.
    pub files: Vec<PathBuf>,
}

/// Something the adapter must do for the settings tab.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum SettingsRequest {
    /// Supply the preferences again: a page showing them was opened.
    Refresh,
    /// Use the theme with this id for a content type.
    Theme(ContentKind, String),
    /// Use this value for the [`ThemeField`] of that name, in the theme of a content type.
    ThemeField(ContentKind, String, String),
    /// Use the theme's own values for all of them, and its view type.
    ResetTheme(ContentKind),
    /// Supply the [`Listing`] of a folder, or of a good place to start.
    Browse(Files, Option<PathBuf>),
    /// Scan these folders for a use; `None` for the usual ones.
    Folders(FolderUse, Option<Vec<PathBuf>>),
    /// Have these games for the PC, and no others.
    PcGames(Vec<PcGame>),
    /// Scan all folders again.
    Rescan,
    /// Open the program for files.
    OpenFiles,
    /// Play H.264 by the codec of Cisco, or do without.
    Codec(bool),
    /// Have the drive with this id ready to be taken out.
    TakeOut(String),
    /// Looks for a newer system, or changes it.
    UpdateSystem(UpdateRequest),
    /// Do this about drivers that are missing.
    Drivers(DriverRequest),
    /// Opens the browser.
    OpenBrowser,
    /// Installs it.
    InstallBrowser,
    /// Deletes it.
    RemoveBrowser {
        /// Whether what it keeps about the user goes too.
        with_data: bool,
    },
    /// Arrange the screens like this.
    Layout(Layout),
    /// Look metadata up online, or stop doing so.
    Online(bool),
    /// Use this key for a service, or none.
    Key(Service, Option<Secret>),
    /// Use this language for the interface.
    Language(Language),
    /// Fill the screen, or be a window.
    Fullscreen(bool),
    /// End, and start anew.
    Restart,
    /// Do not show again what can be set up at the first start.
    EndFirstStart,
    /// End, and have the computer do so.
    EndComputer(Ending),
    /// Ask the desktop to hear Shift+Tab for the overlay, or do without.
    OverlayKey(bool),
    /// Delete this picture or video of the screen.
    DeleteCapture(PathBuf),
    /// Make the interface this large, as one of [`SIZES`].
    Size(u32),
    /// Use this color for what is on or chosen, as one of [`ACCENTS`].
    Accent([u8; 3]),
    /// Show dates and times like this.
    Time(TimeStyle),
    /// Be this loud.
    Volumes(Volumes),
    /// Play this in the background.
    Music(MusicPlace, Music),
    /// Set the keyboard up like this.
    Keyboard(KeyboardStyle),
    /// The same for the mouse.
    Mouse(MouseStyle),
    Display(DisplayRequest),
    /// Tell players this about gamepads.
    Gamepads(GamepadStyle),
    /// Ask for the buttons of the gamepad with this id; see [`Gamepad::id`].
    AssignButtons(u32),
    /// Forget what the user said they are.
    ResetButtons(u32),
    /// Take what is pressed next, on any device, for the button in focus; see
    /// [`AppState::heard`](crate::AppState::heard).
    Hear,
    /// Start games like this. A shader's file may be given by its whole path.
    Game(Scope, GameSettings),
    /// Keep this emulator, in place of the one with the same id.
    Emulator(Emulator),
    /// Forget the one with this id, and play nothing with it.
    RemoveEmulator {
        /// The id.
        id: String,
        /// Whether to delete what it saved, too, if Hub installed it.
        with_saves: bool,
    },
    /// Do all there is to do for the emulator with this id: install the newest version of an
    /// [`Offer`] in place of the one there is, and get the BIOS files it needs.
    UpdateEmulator(String),
    /// Take the BIOS files that are missing from this folder. The question says what for.
    BiosFolder(BiosQuestion, PathBuf),
    /// Start it without a game, as the user has something to set up in it.
    OpenEmulator(String),
    /// Show comics like this. There are several scopes where a collection is several that were
    /// given the same name.
    Comic(Vec<Scope>, ComicSettings),
    /// Have photos on so much of the screen.
    PhotoMode(Option<Mode>),
    /// Have these photos show while nobody uses Hub, or none.
    Idle(IdleShow),
    /// Play music like this. The same goes for the scopes.
    Listening(Vec<Scope>, MusicSettings),
    /// Play videos like this. The same goes for the scopes.
    Watching(Vec<Scope>, VideoSettings),
    /// Play on this device, or on what the system says.
    Output(Option<Output>),
    /// Make what is played on so loud, in percent.
    SystemVolume(u32),
    /// Have it be silent, or not any more.
    SystemMuted(bool),
    /// Record from this one, by what the system calls it.
    Microphone(String),
    /// Make it so loud, in percent.
    MicrophoneVolume(u32),
    Network(NetworkRequest),
    Bluetooth(BluetoothRequest),
    /// Take this for a field, or what was found. An image is to be copied.
    Edit(Target, Field, Option<Edit>),
    /// Supply the [`Candidate`](crate::Candidate)s for this.
    Candidates(Question),
    /// Use this entry of a service, or leave it to the lookup.
    Match(Target, Service, Option<Match>),
    /// Take the user's word that they are through with this item, or have not begun it.
    MarkFinished(ItemId, bool),
    /// Leave this item out everywhere.
    Hide(ItemId),
    /// Stop doing so.
    Show(ItemId),
    /// Change the user's collections.
    Collection(CollectionChange),
}

/// What acting on a page led to.
pub(crate) enum Outcome {
    /// Nothing for anyone else to do.
    Handled,
    /// Focus leaves the page upwards.
    Above,
    /// Back was pressed on the first page.
    Leave,
    /// What the menu is about is to be started.
    Start {
        /// Whether from its beginning, wherever it was left.
        anew: bool,
    },
    /// The photos that the menu is about are to be shown one after the other.
    Slideshow,
    /// What the menu is about is to be a favorite, or no longer.
    Favorite,
    /// What the menu is about is to be added to the music that plays.
    Add(Adding),
    /// The adapter must do something.
    Request(SettingsRequest),
}

/// What of a video is in a language.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Spoken {
    Audio,
    Subtitles,
}

#[derive(Clone, PartialEq, Eq, Debug)]
enum Page {
    Sections,
    /// How Hub itself looks.
    Interface,
    /// How dates and times are shown.
    Time,
    /// The parts of the world that a time zone can be in.
    Regions,
    /// The time zones of one of them.
    Zones(&'static str),
    Sound,
    /// The places that background music can be chosen for.
    Soundtrack,
    /// What the user has in their hands.
    Input,
    Keyboard,
    /// The layouts of the keyboard.
    KeyLayouts,
    /// Those for the same language as this one.
    Variants(String),
    Mouse,
    /// Those that are connected.
    Gamepads,
    /// One of them, by its id.
    Gamepad(u32),
    /// Asking for its buttons.
    Assign,
    /// What to show on.
    Display,
    /// How this machine is connected.
    Network,
    /// One network that is known or in use.
    Wifi(WifiId),
    /// The address in it.
    Address(WifiId),
    Bluetooth,
    /// One device, by its id.
    BluetoothDevice(String),
    /// What is asked before one can be used.
    Pairing,
    /// Where content comes from.
    Library,
    /// Programs beside the content.
    Utilities,
    /// What to do with what the browser keeps when it is removed.
    RemoveBrowser,
    /// What the machine is made of.
    Hardware,
    /// Whether to have the system from before the last update again.
    GoBack,
    /// What is looked up online, and the keys for that.
    Online,
    /// The hidden items.
    Hidden,
    /// The collections that the user put nowhere.
    HiddenCollections,
    /// How one content type looks and is played.
    Kind(ContentKind),
    Themes(ContentKind),
    /// What can be changed about the look of a type.
    ThemeFields(ContentKind),
    Folders(FolderUse),
    /// Choosing a file or folder.
    Browse(Browse),
    /// The background music for a place.
    Music(MusicPlace),
    /// How the player is set up, in a menu.
    Player,
    /// The consoles whose buttons can be assigned.
    Controls,
    /// The buttons of one of them, and what is pressed for each.
    Buttons(System),
    /// What games are played with.
    Emulators,
    /// One that the user added, by its id.
    Emulator(String),
    /// The consoles it can play.
    Consoles(String),
    /// What to do with what it saved when it is removed.
    RemoveEmulator(String),
    /// Choosing what plays a console or a game, in a menu.
    PlayedBy,
    /// How the RetroArch that comes with Hub is set up.
    RetroArch,
    /// The games for the PC.
    PcGames,
    /// One of them, by its program.
    PcGame(PathBuf),
    /// Choosing a core.
    Cores,
    /// Choosing the language of this.
    Languages(Spoken),
    /// The shelves of the home tab.
    Shelves,
    /// One of them, by its place among [`Layout::all_shelves`].
    Shelf(usize),
    /// What is known about the item the menu is for.
    Details,
    /// What can be done about one of these.
    Detail(Field),
    /// The services that can have an entry for what the menu is for.
    Matches,
    /// Choosing the entry of one.
    Match(Service),
    /// Choosing a collection to add what the menu is for to.
    Collections,
    /// What was picked for the collection the menu is for.
    Contents,
    /// Whether to delete it.
    DeleteCollection,
    /// Whether to delete the picture or video that the menu is for.
    DeleteCapture,
    /// Typing a text.
    Text(Input),
    /// The values to choose from for the focused row of the page below.
    Choices,
}

impl Page {
    /// Whether it only has values of which one is chosen. It opens as a list at the row it is
    /// for, over the page that has that.
    fn is_choice(&self) -> bool {
        matches!(
            self,
            Self::Choices | Self::Themes(_) | Self::PlayedBy | Self::Cores | Self::Languages(_)
        )
    }
}

/// What a text is typed for.
#[derive(Clone, PartialEq, Eq, Debug)]
enum Input {
    /// A field of an item.
    Detail(Field),
    /// The key for a service.
    Key(Service),
    /// The title of a shelf, by its place.
    ShelfTitle(usize),
    /// What to look for at a service.
    Match(Service),
    /// Something about the emulator whose page is below.
    Emulator(Part),
    /// What the game whose page is below is started with.
    PcArguments,
    /// The name of a new collection.
    Collection,
    /// The name of a filter to keep.
    Filter,
    /// The password of a network.
    WifiPassword(WifiId),
    /// The name of one that does not say it, and then its password.
    HiddenName,
    HiddenPassword(String),
    /// A part of the address on the page below.
    Address(AddressPart),
}

/// What confirming a row does.
enum Action {
    Open(Page),
    /// Opens a list with these to choose from.
    Choose(Vec<Row>),
    /// Shows the file browser.
    Browse(Browse),
    /// Shows what a service has for what the menu is for.
    Ask(Service),
    /// Makes the request and shows this in place of the page.
    Replace(Page, SettingsRequest),
    /// Makes the request and leaves the page.
    Finish(SettingsRequest),
    /// Only leaves the page.
    Leave,
    Request(SettingsRequest),
    /// Nothing, as there is nothing to do.
    Nothing,
    /// Starts what the menu is about.
    Start {
        anew: bool,
    },
    /// Shows the photos that the menu is about one after the other.
    Slideshow,
    /// Leaves what can be set up at the first start.
    EndFirstStart,
    /// Marks what the menu is about as a favorite, or no longer.
    Favorite,
    /// Adds what the menu is about to the music that plays.
    Add(Adding),
    /// Nothing, for the reason given.
    Refuse(String),
    /// Takes this as the address that is being set up.
    Draft(AddressDraft),
}

/// What left or right does on a row.
struct Step {
    request: SettingsRequest,
    /// Where focus goes, to stay on what was moved.
    focus: usize,
}

struct Row {
    shown: ViewSettingsRow,
    action: Action,
    left: Option<Step>,
    right: Option<Step>,
}

impl Row {
    fn new(label: impl Into<String>, action: Action) -> Self {
        let control = match &action {
            Action::Choose(_) => ViewControl::Choice,
            Action::Open(page) if page.is_choice() => ViewControl::Choice,
            _ => ViewControl::None,
        };
        let shown = ViewSettingsRow {
            label: label.into(),
            control,
            enabled: !matches!(action, Action::Refuse(_)),
            ..ViewSettingsRow::default()
        };
        Self {
            shown,
            action,
            left: None,
            right: None,
        }
    }

    fn value(mut self, value: impl Into<String>) -> Self {
        self.shown.value = value.into();
        self
    }

    fn control(mut self, control: ViewControl) -> Self {
        self.shown.control = control;
        self
    }

    fn icon(mut self, icon: ViewIcon) -> Self {
        self.shown.icon = Some(icon);
        self
    }

    /// Marks it if it is the one that is `chosen` on its page.
    fn chosen(self, chosen: bool) -> Self {
        match chosen {
            true => self.control(ViewControl::Chosen),
            false => self,
        }
    }
}

/// The settings tab's state.
pub(crate) struct SettingsPages {
    preferences: Preferences,
    /// What collections are called, as shelves can be named after them.
    names: Names,
    /// What the games for the PC are called in the library, by their programs.
    pc_titles: HashMap<PathBuf, String>,
    /// The collections with photos that are on their tab, and what they are called there.
    of_photos: Vec<(String, Which)>,
    /// What the menu showing is about; `None` for the settings themselves.
    subject: Option<Subject>,
    /// The picture or video of the screen that it is about instead: what that shows, and its
    /// file.
    capture: Option<(String, PathBuf)>,
    /// The collection that is always there which it is about instead, and what that is called.
    fixed: Option<(String, Which)>,
    /// The open pages, each with its focused row; the last one is showing.
    /// Never empty.
    pages: Vec<(Page, usize)>,
    /// What came of the last action, until the next input.
    message: String,
    /// What is being typed, on a page for a text.
    typing: Typing,
    /// What the file browser shows; empty until the adapter has answered.
    listing: Listing,
    /// What a service was asked for last, in a menu.
    asked: Option<Asked>,
    /// What a folder with BIOS files is chosen for.
    bios: Option<BiosQuestion>,
    /// Whether that is all there is, as it did not begin in the settings.
    is_apart: bool,
    /// Whether they are what can be set up at the first start.
    is_first_start: bool,
    /// A filter that is about to be kept.
    naming: Option<Naming>,
    /// While the buttons of a gamepad are asked for, whether it has each of those so far.
    assigning: Vec<bool>,
    /// Whether something is to be pressed for the button of a console that has focus.
    hearing: bool,
    /// Which column of these buttons has focus.
    column: Device,
    scanning: bool,
    /// The address that is being set up, until it is applied.
    address: AddressDraft,
}

impl SettingsPages {
    pub(crate) fn new() -> Self {
        Self {
            preferences: Preferences::default(),
            names: Names::default(),
            pc_titles: HashMap::new(),
            of_photos: Vec::new(),
            subject: None,
            capture: None,
            fixed: None,
            pages: vec![(Page::Sections, 0)],
            message: String::new(),
            typing: Typing::default(),
            listing: Listing::default(),
            asked: None,
            bios: None,
            is_apart: false,
            is_first_start: false,
            naming: None,
            assigning: Vec::new(),
            hearing: false,
            column: Device::Keyboard,
            scanning: false,
            address: AddressDraft::default(),
        }
    }

    pub(crate) fn set_scanning(&mut self, scanning: bool) {
        self.scanning = scanning;
    }

    /// What it shows, as the adapter supplied it.
    pub(crate) fn preferences(&self) -> &Preferences {
        &self.preferences
    }

    pub(crate) fn set_preferences(&mut self, preferences: Preferences) {
        let emulator = self.focused_emulator();
        let network = self.focused_network();
        let device = self.focused_device();
        let section = self.section_label();
        self.preferences = preferences;
        if let Some(section) = section {
            self.follow_section(&section);
        }
        if let Some(network) = network {
            self.follow_network(&network);
        }
        if let Some(device) = device {
            self.follow_device(&device);
        }
        if let Some(emulator) = emulator {
            self.follow_emulator(&emulator);
        }
        // A gamepad that is gone takes its page with it, as does the last hidden item.
        let gamepads = &self.preferences.gamepads;
        let hides = !self.hidden_items().is_empty();
        let hides_collections = self.hidden_collections() > 0;
        let has_browser = self.has_browser();
        let has_earlier = self.has_earlier_system();
        let has_controls = !self.consoles_with_games().is_empty();
        let has_keyboard = self.preferences.input.keyboard.is_some();
        let has_mouse = self.preferences.input.mouse.is_some();
        let has_display = !self.display().is_empty();
        self.pages.retain(|(page, _)| match page {
            Page::Keyboard | Page::KeyLayouts | Page::Variants(_) => has_keyboard,
            Page::Mouse => has_mouse,
            Page::Gamepads => !gamepads.is_empty(),
            Page::Display => has_display,
            Page::Network => self.preferences.network.is_some(),
            Page::Wifi(id) | Page::Address(id) => {
                let network = &self.preferences.network;
                network
                    .as_ref()
                    .is_some_and(|network| has_page(network, id))
            }
            Page::Bluetooth => self.preferences.bluetooth.is_some(),
            Page::BluetoothDevice(id) => {
                let bluetooth = self.preferences.bluetooth.iter();
                let mut devices = bluetooth.flat_map(|bluetooth| &bluetooth.devices);
                devices.any(|device| device.is_paired && device.id == *id)
            }
            Page::Pairing => {
                let bluetooth = self.preferences.bluetooth.as_ref();
                bluetooth.is_some_and(|bluetooth| bluetooth.question.is_some())
            }
            Page::Hidden => hides,
            Page::HiddenCollections => hides_collections,
            Page::Controls => has_controls,
            Page::RemoveBrowser => has_browser,
            Page::GoBack => has_earlier,
            Page::PcGame(program) => {
                let mut games = self.preferences.pc_games.iter();
                games.any(|game| game.program == *program)
            }
            Page::Emulator(id) | Page::Consoles(id) | Page::RemoveEmulator(id) => {
                let mut emulators = self.preferences.emulators.iter();
                emulators.any(|emulator| emulator.id == *id)
            }
            Page::Gamepad(id) => gamepads.iter().any(|gamepad| gamepad.id == *id),
            _ => true,
        });
        // The row it was for can be gone.
        if self.is_choosing() && self.rows().is_empty() {
            self.pages.pop();
        }
        self.show_question();
        self.clamp();
    }

    /// Shows how far asking for the buttons of a gamepad is: whether it has each of
    /// [`Control::ASKED`] so far, or `None` once that is over.
    pub(crate) fn set_assigning(&mut self, given: Option<Vec<bool>>) {
        let asking = *self.page() == Page::Assign;
        match given {
            Some(given) => {
                if !asking {
                    self.pages.push((Page::Assign, 0));
                }
                self.assigning = given;
                self.focus(self.assigning.len());
            }
            None if asking => {
                self.pages.pop();
            }
            None => {}
        }
    }

    /// Takes the collections with photos, and what they are called.
    pub(crate) fn set_of_photos(&mut self, of_photos: Vec<(String, Which)>) {
        self.of_photos = of_photos;
    }

    pub(crate) fn set_pc_titles(&mut self, titles: HashMap<PathBuf, String>) {
        self.pc_titles = titles;
    }

    pub(crate) fn set_names(&mut self, names: Names) {
        self.names = names;
    }

    /// The language of the interface.
    pub(crate) fn language(&self) -> Language {
        self.preferences.language
    }

    fn texts(&self) -> &'static Texts {
        self.language().texts()
    }

    pub(crate) fn set_message(&mut self, message: String) {
        self.message = message;
    }

    /// Whether the page asks for a text.
    pub(crate) fn is_typing(&self) -> bool {
        matches!(self.page(), Page::Text(_))
    }

    /// The keyboard, if the page asks for a text.
    pub(crate) fn keyboard(&self) -> Option<&Typing> {
        self.is_typing().then_some(&self.typing)
    }

    /// How many pages are open on top of the first.
    pub(crate) fn depth(&self) -> usize {
        self.pages.len() - 1
    }

    /// The text being typed, if the page asks for one.
    pub(crate) fn typing(&self) -> Option<ViewTyping> {
        let texts = &self.texts().keys;
        let Page::Text(input) = self.page() else {
            return None;
        };
        let secret = matches!(
            input,
            Input::Key(_) | Input::WifiPassword(_) | Input::HiddenPassword(_)
        );
        Some(self.typing.view(secret, texts))
    }

    /// Takes the text typed so far.
    pub(crate) fn edit(&mut self, text: &str) {
        if self.is_typing() {
            self.typing.set_text(text);
        }
    }

    /// Takes the text typed where a page asks for one, and leaves the page.
    pub(crate) fn submit(&mut self, text: &str) -> Option<SettingsRequest> {
        let Page::Text(input) = self.page().clone() else {
            return None;
        };
        let text = match input {
            // There can be spaces at its ends.
            Input::WifiPassword(_) | Input::HiddenPassword(_) => text,
            _ => text.trim(),
        };
        let text = (!text.is_empty()).then(|| text.to_string());
        let edit = match input {
            Input::Detail(field) => match self.enter_detail(field, text.as_deref()) {
                Ok(request) => Some(request),
                Err(problem) => {
                    self.typing.set_text(&text.unwrap_or_default());
                    self.message = problem.into();
                    return None;
                }
            },
            Input::Address(part) => {
                if let Err(problem) = self.enter_address(part, text.as_deref()) {
                    self.typing.set_text(&text.unwrap_or_default());
                    self.message = problem.into();
                    return None;
                }
                None
            }
            Input::Filter => match self.name_filter(text.as_deref()) {
                Ok(request) => request,
                Err(problem) => {
                    self.typing.set_text(&text.unwrap_or_default());
                    self.message = problem.into();
                    return None;
                }
            },
            _ => None,
        };
        self.finish();
        self.typing = Typing::default();
        match input {
            Input::Detail(_) | Input::Filter | Input::Address(_) => edit,
            Input::WifiPassword(id) => {
                let join = NetworkRequest::Join(id, Some(Secret(text?)));
                Some(SettingsRequest::Network(join))
            }
            Input::HiddenName => {
                self.pages
                    .push((Page::Text(Input::HiddenPassword(text?)), 0));
                self.typing = Typing::new("");
                None
            }
            Input::HiddenPassword(name) => {
                let join = NetworkRequest::JoinHidden(name, text.map(Secret));
                Some(SettingsRequest::Network(join))
            }
            Input::Match(service) => self.ask(service, text),
            Input::Emulator(part) => self.enter_part(part, text),
            Input::PcArguments => self.enter_pc_arguments(text),
            Input::Collection => self.add_to_new(&text?),
            Input::Key(service) => Some(SettingsRequest::Key(service, text.map(Secret))),
            Input::ShelfTitle(index) => Some(self.arrange_shelves(|shelves| {
                if let Some(shelf) = shelves.get_mut(index) {
                    shelf.title = text;
                }
            })),
        }
    }

    /// What a text is before it is changed.
    fn text_of(&self, page: &Page) -> String {
        match page {
            Page::Text(Input::ShelfTitle(index)) => {
                let shelf = self
                    .preferences
                    .layout
                    .all_shelves()
                    .into_iter()
                    .nth(*index);
                shelf.and_then(|shelf| shelf.title).unwrap_or_default()
            }
            Page::Text(Input::Detail(field)) => self.detail_text(*field),
            Page::Text(Input::Match(_)) => self.asked_name(),
            Page::Text(Input::Emulator(part)) => self.part(*part),
            Page::Text(Input::PcArguments) => self.pc_arguments(),
            Page::Text(Input::Address(part)) => self.address.text(*part),
            _ => String::new(),
        }
    }

    /// Returns to the first page of the settings.
    pub(crate) fn reset(&mut self) {
        self.subject = None;
        self.capture = None;
        self.fixed = None;
        self.asked = None;
        self.bios = None;
        self.is_apart = false;
        self.is_first_start = false;
        self.naming = None;
        self.pages = vec![(Page::Sections, 0)];
        self.typing = Typing::default();
        self.message.clear();
    }

    pub(crate) fn view(&self) -> ViewSettings {
        let page = self.beside();
        let note = if self.message.is_empty() {
            let choices = self.is_choosing().then(|| self.page().clone());
            match choices.as_ref().or(page.as_ref()) {
                Some(Page::Browse(_)) => self.listing.path.display().to_string(),
                Some(Page::Match(_)) => self.match_note(),
                Some(Page::Input) if self.input().is_empty() => {
                    self.texts().settings.no_gamepad.into()
                }
                Some(Page::Pairing) => self.pairing_note(),
                Some(Page::Text(input)) => self.network_note(input),
                _ => String::new(),
            }
        } else {
            self.message.clone()
        };
        let shown = |rows: Vec<Row>| rows.into_iter().map(|row| row.shown).collect();
        let in_sections = self.in_sections();
        let choices = self.is_choosing().then(|| ViewChoices {
            rows: shown(self.rows()),
            focused: self.focused(),
        });
        let buttons_of = match page {
            Some(Page::Buttons(system)) => Some(system),
            _ => None,
        };
        ViewSettings {
            sections: shown(self.sections()),
            section: self.pages[0].1,
            in_sections,
            rows: shown(page.as_ref().map_or(Vec::new(), |page| self.rows_of(page))),
            page: page.map_or(String::new(), |page| format!("{page:?}")),
            focused: if in_sections { 0 } else { self.open_page().1 },
            choices,
            column: self.column(),
            drawing: buttons_of.map(Drawing::of),
            hearing: self.hearing,
            note,
        }
    }

    pub(crate) fn handle_input(&mut self, input: NavInput) -> Outcome {
        self.message.clear();
        if self.is_typing() && input != NavInput::Back {
            if self.typing.handle_input(input) == Typed::Done {
                let text = self.typing.text().to_string();
                return self
                    .submit(&text)
                    .map_or(Outcome::Handled, Outcome::Request);
            }
            return Outcome::Handled;
        }
        let focused = self.focused();
        if self.is_choosing() {
            match input {
                NavInput::Up => self.focus(focused.saturating_sub(1)),
                NavInput::Down => self.focus(focused + 1),
                NavInput::Confirm => return self.confirm(),
                NavInput::Back => {
                    self.pages.pop();
                }
                _ => {}
            }
            return Outcome::Handled;
        }
        if let Some(outcome) = self.move_on_drawing(input) {
            return outcome;
        }
        match input {
            NavInput::Up if focused == 0 => return Outcome::Above,
            NavInput::Up => self.focus(focused - 1),
            NavInput::Down => self.focus(focused + 1),
            NavInput::Confirm => return self.confirm(),
            NavInput::Left | NavInput::Right if matches!(self.page(), Page::Buttons(_)) => {
                self.column = match input {
                    NavInput::Left => Device::Keyboard,
                    _ => Device::Gamepad,
                };
            }
            // Between the sections and the page beside them.
            NavInput::Right if self.in_sections() && self.beside().is_some() => {
                return self.confirm();
            }
            NavInput::Left if self.pages.len() == 2 && !self.steps_left() && !self.is_apart => {
                self.pages.pop();
            }
            NavInput::Left => return self.step(|row| row.left),
            NavInput::Right => return self.step(|row| row.right),
            NavInput::Back if self.in_sections() && self.is_first_start => {
                return self.end_first_start();
            }
            NavInput::Back if self.in_sections() => return Outcome::Leave,
            NavInput::Back if *self.page() == Page::Pairing => {
                let no = SettingsRequest::Bluetooth(BluetoothRequest::Answer(false));
                return Outcome::Request(no);
            }
            NavInput::Back => {
                self.pages.pop();
            }
            _ => {}
        }
        Outcome::Handled
    }

    /// Opens the section at `section`, from any page.
    pub(crate) fn pick_section(&mut self, section: usize) -> Outcome {
        if section >= self.sections().len() {
            return Outcome::Handled;
        }
        self.message.clear();
        self.typing = Typing::default();
        self.pages = vec![(Page::Sections, section)];
        self.confirm()
    }

    /// Chooses the value at `choice` of the list that is open.
    pub(crate) fn pick_choice(&mut self, choice: usize) -> Outcome {
        if !self.is_choosing() || choice >= self.rows().len() {
            return Outcome::Handled;
        }
        self.message.clear();
        self.focus(choice);
        self.confirm()
    }

    /// Does what confirming the row at `row` does, on the page beside the sections.
    pub(crate) fn pick_row(&mut self, row: usize) -> Outcome {
        if self.is_choosing() {
            self.pages.pop();
        }
        let Some(page) = self.beside() else {
            return Outcome::Handled;
        };
        if row >= self.rows_of(&page).len() {
            return Outcome::Handled;
        }
        self.message.clear();
        if self.in_sections() {
            self.pages.push((page, 0));
        }
        self.focus(row);
        self.confirm()
    }

    /// The same for a cell of that row, where there is one for each device.
    pub(crate) fn pick_cell(&mut self, row: usize, column: usize) -> Outcome {
        let Some(column) = COLUMNS.get(column) else {
            return Outcome::Handled;
        };
        self.column = *column;
        self.pick_row(row)
    }

    fn confirm(&mut self) -> Outcome {
        let mut rows = self.rows();
        if rows.is_empty() {
            return Outcome::Handled;
        }
        match rows.swap_remove(self.focused()).action {
            // There is nothing to focus on it, such as without a gamepad.
            Action::Open(page) if self.in_sections() && self.rows_of(&page).is_empty() => {
                Outcome::Handled
            }
            Action::Open(page) => {
                if let Page::Address(id) = &page {
                    self.address = self.address_of(id);
                }
                self.typing = Typing::new(&self.text_of(&page));
                let request = SettingsRequest::Refresh;
                // Among so many, the one that is chosen is where to begin.
                let at = match page {
                    Page::Zones(region) => self.zone_in(region),
                    Page::KeyLayouts => self.layout_in_use(),
                    Page::Variants(ref layout) => self.variant_in(layout),
                    _ if page.is_choice() => chosen_of(&self.rows_of(&page)),
                    _ => 0,
                };
                self.pages.push((page, at));
                Outcome::Request(request)
            }
            Action::Choose(choices) => {
                self.pages.push((Page::Choices, chosen_of(&choices)));
                Outcome::Handled
            }
            Action::Browse(of) => {
                self.pages.push((Page::Browse(of), 0));
                self.listing = Listing::default();
                Outcome::Request(SettingsRequest::Browse(of.files(), None))
            }
            Action::Ask(service) => {
                self.pages.push((Page::Match(service), 0));
                self.ask(service, None)
                    .map_or(Outcome::Handled, Outcome::Request)
            }
            Action::Replace(page, request) => {
                self.finish();
                self.pages.push((page, 0));
                Outcome::Request(request)
            }
            Action::Finish(request) => {
                self.finish();
                Outcome::Request(request)
            }
            Action::Leave => {
                self.finish();
                Outcome::Handled
            }
            Action::Request(request) => Outcome::Request(request),
            Action::Nothing => Outcome::Handled,
            Action::Start { anew } => Outcome::Start { anew },
            Action::Slideshow => Outcome::Slideshow,
            Action::EndFirstStart => self.end_first_start(),
            Action::Favorite => Outcome::Favorite,
            Action::Add(place) => {
                if let Some(subject) = &mut self.subject {
                    subject.added = Some(place);
                }
                Outcome::Add(place)
            }
            Action::Refuse(reason) => {
                self.message = reason;
                Outcome::Handled
            }
            Action::Draft(address) => {
                self.address = address;
                Outcome::Handled
            }
        }
    }

    /// Leaves the page, as something was chosen on it. For a field of an item or a time zone,
    /// that is all there was to do about it.
    fn finish(&mut self) {
        self.pages.pop();
        if let Page::Detail(_) | Page::Regions = self.page() {
            self.pages.pop();
        }
    }

    fn step(&mut self, direction: impl Fn(Row) -> Option<Step>) -> Outcome {
        let row = self.rows().into_iter().nth(self.focused());
        let Some(step) = row.and_then(direction) else {
            return Outcome::Handled;
        };
        self.focus(step.focus);
        Outcome::Request(step.request)
    }

    /// Whether left changes the focused row.
    fn steps_left(&self) -> bool {
        let row = self.rows().into_iter().nth(self.focused());
        row.is_some_and(|row| row.left.is_some())
    }

    /// Whether a list of values is open, over the page with the row it is for.
    fn is_choosing(&self) -> bool {
        self.page().is_choice()
    }

    /// The pages without such a list. Never empty, as that is always over one.
    fn pages_below_choices(&self) -> &[(Page, usize)] {
        &self.pages[..self.pages.len() - usize::from(self.is_choosing())]
    }

    /// The last of those, with its focused row.
    fn open_page(&self) -> &(Page, usize) {
        let pages = self.pages_below_choices();
        &pages[pages.len() - 1]
    }

    fn in_sections(&self) -> bool {
        self.pages_below_choices().len() == 1
    }

    /// The page beside the sections: the open one, or what the focused section opens.
    fn beside(&self) -> Option<Page> {
        if !self.in_sections() {
            return Some(self.open_page().0.clone());
        }
        match self.sections().into_iter().nth(self.open_page().1) {
            Some(Row {
                action: Action::Open(page),
                ..
            }) => Some(page),
            _ => None,
        }
    }

    /// What the section that has focus or whose page is open is called.
    fn section_label(&self) -> Option<String> {
        let section = self.sections().into_iter().nth(self.pages[0].1)?;
        Some(section.shown.label)
    }

    /// Stays in the section with this `label`, as others come and go with what they are about.
    fn follow_section(&mut self, label: &str) {
        let mut sections = self.sections().into_iter();
        if let Some(at) = sections.position(|section| section.shown.label == label) {
            self.pages[0].1 = at;
        }
    }

    /// Whether `page` is open, though others can be over it.
    fn is_open(&self, page: &Page) -> bool {
        self.pages.iter().any(|(open, _)| open == page)
    }

    /// What is to be looked for, for the page that is open.
    pub(crate) fn looking(&self) -> Option<Looking> {
        if *self.page() == Page::Network {
            return Some(Looking::Networks);
        }
        self.is_open(&Page::Bluetooth)
            .then_some(Looking::BluetoothDevices)
    }

    fn page(&self) -> &Page {
        &self.pages[self.pages.len() - 1].0
    }

    pub(crate) fn focused(&self) -> usize {
        self.pages[self.pages.len() - 1].1
    }

    /// Focuses `row`, or the last one if there are fewer.
    fn focus(&mut self, row: usize) {
        let last = self.rows().len().saturating_sub(1);
        if let Some((_, focused)) = self.pages.last_mut() {
            *focused = row.min(last);
        }
    }

    /// Keeps focus on a row after the rows changed.
    fn clamp(&mut self) {
        self.focus(self.focused());
    }

    fn rows(&self) -> Vec<Row> {
        self.rows_of(self.page())
    }

    fn rows_of(&self, page: &Page) -> Vec<Row> {
        match page {
            Page::Sections => self.sections(),
            Page::Interface => self.interface(),
            Page::Time => self.time_rows(),
            Page::Regions => self.regions(),
            Page::Zones(region) => self.zones(region),
            Page::Sound => self.sound(),
            Page::Soundtrack => self.soundtrack(),
            Page::Input => self.input(),
            Page::Keyboard => self.keyboard_rows(),
            Page::KeyLayouts => self.layout_rows(),
            Page::Variants(layout) => self.variant_rows(layout),
            Page::Mouse => self.mouse_rows(),
            Page::Gamepads => self.gamepads(),
            Page::Gamepad(id) => self.gamepad(*id),
            Page::Assign => self.controls(),
            Page::Display => self.display(),
            Page::Network => self.network(),
            Page::Wifi(id) => self.wifi_rows(id),
            Page::Address(id) => self.address_rows(id),
            Page::Bluetooth => self.bluetooth(),
            Page::BluetoothDevice(id) => self.device_rows(id),
            Page::Pairing => self.pairing_rows(),
            Page::Library => self.library(),
            Page::Utilities => self.utilities(),
            Page::RemoveBrowser => self.remove_browser(),
            Page::Hardware => self.hardware(),
            Page::GoBack => self.go_back(),
            Page::Online => self.online(),
            Page::Hidden => self.hidden_items(),
            Page::HiddenCollections => self.hidden_collection_rows(),
            Page::Kind(kind) => self.kind(*kind),
            Page::Themes(kind) => self.themes(*kind),
            Page::ThemeFields(kind) => self.theme_fields(*kind),
            Page::Folders(of) => self.folders(*of),
            Page::Browse(of) => self.browse(*of),
            Page::Music(place) => self.music_rows(*place),
            Page::Player => self.player_rows(),
            Page::Controls => self.consoles_with_games(),
            Page::Buttons(system) => self.button_rows(*system),
            Page::Emulators => self.emulators(),
            Page::Emulator(id) => self.emulator_rows(id),
            Page::Consoles(id) => self.consoles(id),
            Page::RemoveEmulator(id) => self.remove_emulator(id),
            Page::PlayedBy => self.played_by(),
            Page::RetroArch => self.retroarch(),
            Page::PcGames => self.pc_games(),
            Page::PcGame(program) => self.pc_game_rows(program),
            Page::Details => self.detail_rows(),
            Page::Detail(field) => self.detail_actions(*field),
            Page::Cores => self.core_rows(),
            Page::Languages(of) => self.language_rows(*of),
            Page::Matches => self.matching_rows(),
            Page::Match(service) => self.match_rows(*service),
            Page::Shelves => self.shelves(),
            Page::Shelf(index) => self.shelf(*index),
            Page::Collections => self.collection_rows(),
            Page::Contents => self.order_rows(),
            Page::DeleteCollection => self.delete_collection(),
            Page::DeleteCapture => self.delete_capture(),
            Page::Text(_) => Vec::new(),
            Page::Choices => self.choices(),
        }
    }

    /// The values to choose from for the row that has focus below the list of them.
    fn choices(&self) -> Vec<Row> {
        let (page, focused) = self.open_page();
        match self.rows_of(page).into_iter().nth(*focused) {
            Some(Row {
                action: Action::Choose(choices),
                ..
            }) => choices,
            _ => Vec::new(),
        }
    }

    fn sections(&self) -> Vec<Row> {
        if let Some(subject) = &self.subject {
            return self.menu_sections(subject);
        }
        if self.capture.is_some() {
            return self.capture_sections();
        }
        if let Some((_, which)) = &self.fixed {
            return self.fixed_sections(which);
        }
        if self.is_first_start {
            return self.first_start_sections();
        }
        let texts = self.texts();
        if self.naming.is_some() {
            return vec![Row::new(texts.collections.name, Action::Nothing)];
        }
        if self.is_apart {
            return vec![Row::new(texts.bios.bios, Action::Browse(Browse::Bios))];
        }
        let shared = [
            (
                texts.settings.interface,
                Page::Interface,
                ViewIcon::Interface,
            ),
            (texts.settings.display, Page::Display, ViewIcon::Display),
            (texts.settings.sound, Page::Sound, ViewIcon::Sound),
            (texts.settings.input, Page::Input, ViewIcon::Gamepads),
            (texts.network.network, Page::Network, ViewIcon::Network),
            (
                texts.network.bluetooth,
                Page::Bluetooth,
                ViewIcon::Bluetooth,
            ),
            (texts.settings.library, Page::Library, ViewIcon::Library),
            (
                texts.settings.utilities,
                Page::Utilities,
                ViewIcon::Utilities,
            ),
        ];
        let kinds = ContentKind::ALL.map(|kind| {
            let label = (texts.kinds)(kind);
            (label, Page::Kind(kind), ViewIcon::Kind(kind))
        });
        let shared = shared.into_iter().filter(|(_, page, _)| match page {
            Page::Display => !self.display().is_empty(),
            Page::Network => self.preferences.network.is_some(),
            Page::Bluetooth => self.preferences.bluetooth.is_some(),
            _ => true,
        });
        let sections = shared.chain(kinds);
        sections
            .map(|(label, page, icon)| Row::new(label, Action::Open(page)).icon(icon))
            .collect()
    }

    /// A row that opens a list of `all` to choose from, each by its `name`. It shows that of the
    /// one in use.
    fn choice<T: Copy + PartialEq>(
        &self,
        label: &str,
        all: &[T],
        used: T,
        name: impl Fn(T) -> String,
        choose: impl Fn(T) -> SettingsRequest,
    ) -> Row {
        let row =
            |&value: &T| Row::new(name(value), Action::Finish(choose(value))).chosen(value == used);
        Row::new(label, Action::Choose(all.iter().map(row).collect())).value(name(used))
    }

    /// A row that left and right step through, to `previous` and
    /// `next`.
    fn stepped<T: Copy>(
        &self,
        index: usize,
        label: &str,
        (previous, next): (T, T),
        choose: fn(T) -> SettingsRequest,
    ) -> Row {
        let step = |value| {
            Some(Step {
                request: choose(value),
                focus: index,
            })
        };
        let action = Action::Request(choose(next));
        Row {
            left: step(previous),
            right: step(next),
            ..Row::new(label, action)
        }
    }
}

/// Which of these is chosen, or the first.
fn chosen_of(rows: &[Row]) -> usize {
    let mut rows = rows.iter();
    let at = rows.position(|row| row.shown.control == ViewControl::Chosen);
    at.unwrap_or(0)
}

/// The values before and after `current` in `all`, wrapping.
pub(crate) fn around<T: Copy + PartialEq>(all: &[T], current: T) -> (T, T) {
    let at = all.iter().position(|other| *other == current).unwrap_or(0);
    let count = all.len();
    (all[(at + count - 1) % count], all[(at + 1) % count])
}

#[cfg(test)]
mod tests;
