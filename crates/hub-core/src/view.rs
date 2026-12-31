//! The view model the platform renders — the [`Renderer::Frame`] type.
//!
//! The core computes a [`View`]: an immutable, platform-neutral description of
//! what the screen should show right now. The adapter (Slint on the desktop)
//! turns it into pixels; "UI is data" means the actual screens and skins are
//! `.slint` loaded at runtime (invariant #4), a detail wholly on the adapter's
//! side. Keeping the view model here, owned by the core, is what lets the core
//! decide *what* to show without knowing *how* it is drawn.
//!
//! [`Renderer::Frame`]: hub_traits::Renderer::Frame

use std::path::PathBuf;
use std::rc::Rc;

use crate::controls::{Drawing, Spot};
use crate::language::Language;
use crate::layout::ViewType;
use crate::library::ContentKind;
use crate::music::NowPlaying;
use crate::settings::Secret;

/// The version of the core/UI binding contract (ADR-0007, ADR-0016).
///
/// A rendered UI declares the contract version it was written against (the
/// `Contract.version` global in `.slint`); the adapter checks it equals this
/// value before using the UI and refuses — or, for a loaded theme package,
/// falls back to the built-in one — on a mismatch. That way a theme written
/// against an older view model fails loudly rather than binding silently to
/// properties that moved. Bump this whenever the set of bound properties or
/// their meaning changes in a backwards-incompatible way.
///
/// Version 2 added tabs, collections, the filter panel and empty states;
/// version 3 artwork, descriptive detail and the backdrop; version 4 split the
/// screen into a shell and the surfaces a theme supplies; version 5 made the top
/// bar and the backdrop surfaces too, and gave lists the cards near focus; version 6
/// took the top bar back, which is the same over every theme.
pub const BINDING_CONTRACT_VERSION: i32 = 7;

/// The part of the screen that navigation input currently acts on.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Zone {
    /// The tab bar.
    Tabs,
    /// The buttons for the music that plays, at the end of that.
    Music,
    /// The button for the search, after that and before the tab of the settings.
    Search,
    /// The grid of collections or items, or the rows of the settings tab.
    Grid,
    /// The filter panel, which is open exactly when it has focus.
    Panel,
    /// A question that has to be answered first.
    Dialog,
    /// What to search for. Typing on the settings tab is part of its grid instead.
    Typing,
}

/// Why the grid is empty, so the UI can say something useful.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Empty {
    /// The library is still being scanned.
    Scanning,
    /// The library has nothing of this type.
    NoContent,
    /// Nothing passes the filter.
    NoMatch,
    /// There is nothing to search for yet.
    NoQuery,
}

/// One card in the grid: a collection, or a library item.
///
/// A flattened, display-ready projection, with no identity leaking into the UI
/// layer. Artwork is named by file; loading it is the adapter's concern.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ViewEntry {
    /// Title to display.
    pub title: String,
    /// What the card is, e.g. `Artist` or `Game`.
    pub badge: &'static str,
    /// A secondary line: an item count, or where the item belongs.
    pub subtitle: String,
    /// The cover image, if there is one.
    pub cover: Option<PathBuf>,
    /// How much of it the user has gone through, in percent; nothing for what has no end, such
    /// as a game.
    pub progress: u8,
    /// Whether they are through with it.
    pub finished: bool,
    /// Whether it is a collection, and not a single item.
    pub is_collection: bool,
    /// Whether it is a favorite.
    pub favorite: bool,
    /// Whether it is a video among photos.
    pub is_clip: bool,
}

/// The focused card's detail, for the pane beside the grid.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ViewDetail {
    /// Title of the focused card.
    pub title: String,
    /// What the card is.
    pub badge: &'static str,
    /// The card's secondary line.
    pub subtitle: String,
    /// Year, genre, makers and players, as far as known; one line per sort.
    pub facts: String,
    /// A synopsis; empty when there is none.
    pub description: String,
    /// The service to credit for the metadata; empty when it is all local.
    pub credit: String,
    /// The cover image, if there is one.
    pub cover: Option<PathBuf>,
    /// The image to set behind the screen: a background, or else the cover.
    pub backdrop: Option<PathBuf>,
    /// The backing path of an item, for orientation; empty for a collection.
    pub location: String,
    /// What confirming the card does.
    pub action: &'static str,
}

/// One row of the filter panel.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ViewPanelRow {
    /// What the row sets, or the action it performs.
    pub label: String,
    /// The current value, stepped with left/right; empty for an action.
    pub value: String,
    /// Whether it is the value that is set, among those to choose from.
    pub chosen: bool,
}

/// One shelf of the home tab.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ViewShelf {
    /// What is on it.
    pub title: String,
    /// The cards, shared as [`View::entries`] are.
    pub entries: Rc<Vec<ViewEntry>>,
    /// The card that has focus, or had it when focus left the shelf.
    pub focused: usize,
    /// Whether its covers are square.
    pub square_covers: bool,
}

/// The filter panel.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ViewPanel {
    /// What it is for: the filter, or one row of it that a value is chosen for.
    pub title: &'static str,
    /// The rows, top to bottom.
    pub rows: Vec<ViewPanelRow>,
    /// Index of the focused row.
    pub focused: usize,
}

/// The section of the list focus has just jumped to.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ViewJump {
    /// Its name: a letter, a year or a score.
    pub label: String,
    /// Another number for each jump, to tell one from the last.
    pub count: usize,
}

/// A text being entered.
///
/// The adapter lets it be typed on a real keyboard, telling
/// [`Hub::edit_text`](crate::Hub::edit_text) and
/// [`Hub::submit_text`](crate::Hub::submit_text). For a gamepad it shows the keys, which
/// the core moves through.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ViewTyping {
    /// The text so far. It can be a key to a service, so it is never logged.
    pub text: Secret,
    /// Whether to hide it on the screen as well.
    pub secret: bool,
    /// The keys, in rows.
    pub keys: Vec<Vec<ViewKey>>,
}

/// A key of the keyboard on the screen.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ViewKey {
    /// The column it begins in, of ten.
    pub start: usize,
    /// How many columns it takes.
    pub span: usize,
    /// What is on it.
    pub label: String,
    /// Whether it has focus.
    pub focused: bool,
}

/// A question over everything else.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ViewDialog {
    /// The question.
    pub title: String,
    /// The answers, left to right. There can be none, when there is only something to say.
    pub options: &'static [&'static str],
    /// Index of the focused one.
    pub focused: usize,
}

/// The pictures of what an external player has on the screen. The [`ViewDialog`] says the rest.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct ViewPlaying {
    pub cover: Option<PathBuf>,
    /// A picture for all of the screen. Can be the cover, for lack of a better one.
    pub backdrop: Option<PathBuf>,
}

/// A picture on all of the screen.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ViewPicture {
    pub path: PathBuf,
    /// Those that the user can go to from here, to have them ready.
    pub beside: Vec<PathBuf>,
}

/// What a tab or a row is, for a picture beside its name.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ViewIcon {
    Home,
    Kind(ContentKind),
    Captures,
    Settings,
    Interface,
    Time,
    Display,
    Sound,
    Network,
    /// A network without a cable: how well it is heard, from 1 to 4 or not at all, and whether it takes
    /// something to be let in.
    Wifi(u8, bool),
    Bluetooth,
    Gamepads,
    Keyboard,
    Library,
    Utilities,
    Play,
    StartOver,
    Slideshow,
    /// Being through with something.
    Finished,
    PlayNext,
    PlayLast,
    Collection,
    /// The tab of a type.
    Tab,
    /// What is in a collection.
    Contents,
    Player,
    Details,
    Matches,
    Favorite,
    Hide,
    /// Taking something out of a list.
    Remove,
    /// Deleting something for good.
    Delete,
    Folder,
    /// The folder above.
    Up,
}

/// A tab.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ViewTab {
    pub title: &'static str,
    pub icon: ViewIcon,
}

/// What a row of the settings is changed with, which says how to draw its value.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub enum ViewControl {
    /// Nothing: it opens a page or does something.
    #[default]
    None,
    /// Being on or off.
    Switch(bool),
    /// One of several levels from the least to the most: which one, and which is the last.
    Level { at: usize, last: usize },
    /// One of several values, of which it shows the one in use. Confirming opens a list of them.
    Choice,
    /// One of these colors, in red, green and blue, which can all be seen.
    Colors { all: Vec<[u8; 3]>, at: usize },
    /// Being chosen, among others of which only one is.
    Chosen,
}

/// One row of the settings tab.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct ViewSettingsRow {
    /// What it sets, opens or does.
    pub label: String,
    /// The current value; can be empty.
    pub value: String,
    /// What it is changed with.
    pub control: ViewControl,
    pub icon: Option<ViewIcon>,
    /// Whether it can be used now.
    pub enabled: bool,
    /// How the button of a console that this is for looks on its gamepad, if that is not its
    /// name.
    pub symbol: &'static str,
    /// Where that button is, if the gamepad is drawn.
    pub spot: Option<&'static Spot>,
    /// What is pressed for it on the keyboard and on a gamepad.
    pub cells: Vec<ViewCell>,
}

/// The values to choose from for a row of the settings, as a list that is open at it.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct ViewChoices {
    /// The values, top to bottom.
    pub rows: Vec<ViewSettingsRow>,
    /// Index of the focused one.
    pub focused: usize,
}

/// What a button of a console has on one device.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct ViewCell {
    pub value: String,
    /// Whether it can be used now.
    pub enabled: bool,
}

/// What a menu is about.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ViewMenu {
    /// The item, collection or console.
    pub title: String,
    /// What the open page of the menu is called; empty on the first.
    pub page: String,
    /// Whether it is about the focused card, whose cover goes with it.
    pub of_card: bool,
}

/// The settings tab: its sections, and beside them a page of the current one.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct ViewSettings {
    /// The sections, top to bottom.
    pub sections: Vec<ViewSettingsRow>,
    /// Index of the current section.
    pub section: usize,
    /// Whether focus is on the sections. The page is then a preview of what
    /// opening the current one shows.
    pub in_sections: bool,
    /// What tells the page from others. Not for people.
    pub page: String,
    /// The rows of the page, top to bottom.
    pub rows: Vec<ViewSettingsRow>,
    /// Index of the focused row; none is while focus is on the sections.
    pub focused: usize,
    /// What there is to choose from for that row, or for the current section, while that is open.
    /// Focus is on it then.
    pub choices: Option<ViewChoices>,
    /// Index of the cell with focus, if the row has any.
    pub column: usize,
    /// The gamepad whose buttons the rows are, if it is drawn.
    pub drawing: Option<&'static Drawing>,
    /// Whether the user is to press something for the row in focus.
    pub hearing: bool,
    /// What came of the last action, or else the folder being browsed.
    pub note: String,
}

/// An immutable description of one frame to present.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct View {
    /// The language of the texts here, and for those of the adapter.
    pub language: Language,
    /// The tabs, left to right. The last one is that of the settings.
    pub tabs: Vec<ViewTab>,
    /// Index into `tabs` of the active one.
    pub active_tab: usize,
    /// Where focus is.
    pub zone: Zone,
    /// The music that goes on meanwhile.
    pub now_playing: Option<NowPlaying>,
    /// Which of [`MusicAction::ALL`](crate::MusicAction::ALL) has focus in its zone.
    pub music_focused: usize,
    /// Whether a video of the screen is being made.
    pub recording: bool,
    /// What the grid is showing, e.g. `Music · Queen`.
    pub heading: String,
    /// The shelves, when the home tab is showing. `entries` and `focused` are
    /// then those of the focused one.
    pub shelves: Vec<ViewShelf>,
    /// Index into `shelves` of the focused one.
    pub focused_shelf: usize,
    /// How the cards are laid out, when there are no shelves.
    pub view_type: ViewType,
    /// The cards, in browse order. Shared rather than copied, and replaced
    /// only when the list changes, so an adapter can compare pointers to tell
    /// a focus move from new content.
    pub entries: Rc<Vec<ViewEntry>>,
    /// The content type whose page this is, in its theme. `None` for a page that is Hub's own:
    /// Home, the settings, a menu or a search.
    pub theme: Option<ContentKind>,
    /// Whether covers are square, as album art is, rather than upright.
    pub square_covers: bool,
    /// Whether they are as wide as a screen, and all there is to see of the cards.
    pub wide_covers: bool,
    /// The picture on all of the screen, over the cards.
    pub picture: Option<ViewPicture>,
    /// Index into `entries` of the focused card. Always valid when `entries`
    /// is non-empty, and zero otherwise.
    pub focused: usize,
    /// How many cards are in a row: 1 in a list, and all of them in a shelf or
    /// carousel. The core and the UI share this one value so navigation and
    /// layout agree. Always at least 1.
    pub columns: usize,
    /// Detail of the focused card, or `None` when there is no card.
    pub detail: Option<ViewDetail>,
    /// The settings, when their tab is showing, without any cards; or what is in a menu.
    pub settings: Option<ViewSettings>,
    /// The menu of an item or a collection, if those are its settings. It is over the page,
    /// which stays as it was.
    pub menu: Option<ViewMenu>,
    /// The filter panel, when open.
    pub panel: Option<ViewPanel>,
    /// The text being entered: what to search for, or what the settings ask for.
    pub typing: Option<ViewTyping>,
    /// The section jumped to, until the next input.
    pub jump: Option<ViewJump>,
    /// The question being asked, if any.
    pub dialog: Option<ViewDialog>,
    /// What an external player has on the screen, over everything else.
    pub playing: Option<ViewPlaying>,
    /// Why there are no cards, when there are none.
    pub empty: Option<Empty>,
}
