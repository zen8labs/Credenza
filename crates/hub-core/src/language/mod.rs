//! The languages of the interface (ADR-0026).
//!
//! Each language is a file here that fills in [`Texts`]. To add one, copy `en.rs`,
//! translate it, and add it to [`Language`]; the compiler then points at everything that
//! is missing. Where a text has a number or a name in it, it is a function, so that each
//! language has its own word order and plurals.
//!
//! Only what Hub itself says is here. Names and descriptions of content are shown as they
//! are, logs are in English, and so are the technical details in messages about errors.

mod en;

use std::fmt::Display;

use hub_traits::{Control, Key};

use crate::bluetooth::BluetoothTrouble;
use crate::conditions::Status;
use crate::drivers::Driver;
use crate::drives::DriveNotice;
use crate::edits::Field;
use crate::filter::Filter;
use crate::hardware::{PartKind, PartState};
use crate::input::Vibration;
use crate::layout::ViewType;
use crate::library::ContentKind;
use crate::network::NetworkTrouble;
use crate::player::{
    Aspect, Mode, PageBackground, PageFit, ReadingDirection, ReplayGain, VideoShape,
};
use crate::query::{GroupKind, Sort};
use crate::system_update::UpdateState;
use crate::time::ClockStyle;

/// A language of the interface.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Language {
    /// English.
    #[default]
    English,
    /// English in brackets, to see in tests what changes with the language.
    #[cfg(test)]
    Bracketed,
}

impl Language {
    /// Every language, in the order to offer them.
    pub const ALL: &[Self] = &[
        Self::English,
        #[cfg(test)]
        Self::Bracketed,
    ];

    /// Its code where it is stored, as in BCP 47.
    pub fn code(self) -> &'static str {
        match self {
            Language::English => "en",
            #[cfg(test)]
            Language::Bracketed => "x-brackets",
        }
    }

    /// The language with this code.
    pub fn from_code(code: &str) -> Option<Self> {
        let mut all = Self::ALL.iter().copied();
        all.find(|language| language.code() == code)
    }

    /// Its name, in the language itself.
    pub fn name(self) -> &'static str {
        match self {
            Language::English => "English",
            #[cfg(test)]
            Language::Bracketed => "[English]",
        }
    }

    /// What Hub says in it.
    pub fn texts(self) -> &'static Texts {
        match self {
            Language::English => &en::TEXTS,
            #[cfg(test)]
            Language::Bracketed => &tests::BRACKETED,
        }
    }
}

/// Everything Hub says in one language.
#[derive(Debug)]
pub struct Texts {
    /// One item of a content type, on a card.
    pub kind: fn(ContentKind) -> &'static str,
    /// A content type, on a tab.
    pub kinds: fn(ContentKind) -> &'static str,
    /// The collection of everything of a type.
    pub all_of: fn(ContentKind) -> String,
    /// What that collection is, on its card.
    pub all: &'static str,
    /// What a group is, on its card.
    pub group: fn(GroupKind) -> &'static str,
    /// All groups of a sort.
    pub groups: fn(GroupKind) -> &'static str,
    /// An album in the name of a list, where it could be taken for an artist.
    pub album: fn(&str) -> String,
    /// An order.
    pub sort: fn(Sort) -> &'static str,
    /// A layout.
    pub view_type: fn(ViewType) -> &'static str,

    /// How many items a collection has.
    pub items: fn(usize) -> String,
    /// For how many players a game is, at most.
    pub players: fn(u32) -> String,
    /// A score in percent, shown out of ten.
    pub score: fn(u8) -> String,
    /// How many people have rated something.
    pub ratings: fn(u32) -> String,
    /// A season of a show.
    pub season: fn(u32) -> String,
    /// An episode of a show, when its season is not known.
    pub episode: fn(u32) -> String,
    /// An item the user marked.
    pub favorite: &'static str,

    /// What is in dates and times.
    pub dates: DateTexts,

    /// The first tab.
    pub home: &'static str,
    /// The last tab.
    pub settings_tab: &'static str,
    /// The shelf with what to go on with, of any type.
    pub go_on: &'static str,
    /// The shelf with the albums that were heard last.
    pub heard: &'static str,
    /// The shelf with the tracks that were heard most often.
    pub most_heard: &'static str,
    /// Starting something.
    pub start: StartTexts,
    /// About a comic that was read to its end.
    pub read: &'static str,
    /// The page a comic was left at, and how many it has.
    pub page_of: fn(u32, u32) -> String,
    /// Videos that were begun.
    pub watched: WatchedTexts,
    /// What the favorites are, on their card.
    pub collection: &'static str,
    /// The items the user marked.
    pub favorites: &'static str,
    /// The heading before anything is searched for.
    pub search: &'static str,
    /// A list of all content types.
    pub everything: &'static str,

    /// Whether to leave Hub.
    pub leave_question: &'static str,
    /// The answers: no, yes, and yes with the computer: that it starts again, or goes off.
    pub leave_options: [&'static str; 4],

    /// BIOS files.
    pub bios: BiosTexts,
    /// Pictures and videos of the screen.
    pub captures: CaptureTexts,
    /// While an external player has the screen.
    pub playing: PlayingTexts,
    /// The filter panel.
    pub filter: FilterTexts,
    /// The keyboard on the screen.
    pub keys: KeyTexts,
    /// The settings tab.
    pub settings: SettingsTexts,
    /// Its pages about networks and Bluetooth.
    pub network: NetworkTexts,
    /// The settings of players.
    pub overlay: OverlayTexts,
    pub player: PlayerTexts,
    /// Setting up mpv, and the menu that a gamepad opens in it.
    pub watching: WatchingTexts,
    /// Setting up the comic-reader, in its own words.
    pub reader: ReaderTexts,
    /// Setting up the music-player, in its own words.
    pub listening: ListeningTexts,
    /// The collections of the user.
    pub collections: CollectionTexts,
    /// Changing what is known about an item.
    pub details: DetailTexts,
    /// Saying which entry of an online service is meant.
    pub matching: MatchingTexts,
    /// What the `.slint` files show.
    pub ui: UiTexts,
    /// The boot screen.
    pub boot: BootTexts,
    /// What there is to say when Hub cannot start.
    pub trouble: TroubleTexts,
    /// What the user is told.
    pub messages: MessageTexts,
}

/// The filter panel.
#[derive(Clone, Copy, Debug)]
#[allow(missing_docs)]
pub struct FilterTexts {
    /// The heading of the panel.
    pub filter: &'static str,
    /// The row for the content type.
    pub kind: &'static str,
    /// The row for the group.
    pub group: &'static str,
    /// The row for the order.
    pub sort: &'static str,
    /// No filter.
    pub any: &'static str,
    /// Only favorites.
    pub only: &'static str,
    pub genre: &'static str,
    pub year: &'static str,
    pub players: &'static str,
    pub rating: &'static str,
    pub status: &'static str,
    /// Ten years, by the first of them.
    pub decade: fn(u32) -> String,
    /// How many can play at once: alone if it is one, and else at least that many.
    pub at_least_players: fn(u32) -> String,
    /// What people think of it at least, in percent.
    pub at_least_rating: fn(u8) -> String,
    /// How far the user is with something, for each type.
    pub is_status: fn(Option<ContentKind>, Status) -> &'static str,
    /// The row for what is found: whole works, or what is in them.
    pub show: &'static str,
    pub works: fn(Option<ContentKind>) -> &'static str,
    pub items: &'static str,
    /// Keeps the filter as a collection.
    pub save: &'static str,
    /// Keeps what was changed about a filter that was kept before.
    pub save_changes: &'static str,
}

/// The keys of the keyboard on the screen that are words.
#[derive(Clone, Copy, Debug)]
#[allow(missing_docs)]
pub struct KeyTexts {
    pub shift: &'static str,
    /// On the same key, once it brought these.
    pub symbols: &'static str,
    pub space: &'static str,
    pub delete: &'static str,
    pub done: &'static str,
}

/// The settings tab: rows and their values.
#[derive(Clone, Copy, Debug)]
#[allow(missing_docs)]
pub struct SettingsTexts {
    pub key_for: fn(&str) -> String,

    /// The page about how Hub itself looks.
    pub interface: &'static str,
    pub sound: &'static str,
    /// The page about where content comes from.
    pub library: &'static str,
    /// The page with programs beside the content.
    pub utilities: &'static str,

    pub shelves: &'static str,
    /// How many shelves there are.
    pub shelf_count: fn(usize) -> String,
    /// Whether a shelf is shown.
    pub show_shelf: &'static str,
    pub shelf_title: &'static str,
    pub shown: &'static str,
    pub hidden: &'static str,

    /// After how long without anybody there photos show, and which.
    pub screensaver: &'static str,
    pub minutes: fn(u32) -> String,
    pub screensaver_photos: &'static str,
    /// How many photos this machine cannot show.
    pub photos_not_shown: &'static str,
    /// Leaves an item out everywhere.
    pub hide: &'static str,
    pub hidden_items: &'static str,
    pub hidden_collections: &'static str,
    pub show_again: &'static str,

    pub online: &'static str,
    pub on: &'static str,
    pub off: &'static str,

    /// The row that opens the browser.
    pub browser: &'static str,
    pub remove_browser: &'static str,
    /// Having the newest system on the machine, and how far that is.
    pub update_system: &'static str,
    pub update_state: fn(&UpdateState) -> String,
    /// Having the system from before the last update, and the choice to do it.
    pub go_back: &'static str,
    pub go_back_now: &'static str,
    /// The machine has done that by itself, as Hub did not run with the update.
    pub went_back: &'static str,
    /// What the machine is made of, how many of that Hub cannot use, what one is, and what is wrong with
    /// it, which can be nothing.
    pub hardware: &'static str,
    pub lacking: fn(usize) -> String,
    pub part: fn(PartKind) -> &'static str,
    pub part_state: fn(PartState) -> &'static str,
    /// Making videos of the screen, and whether a graphics card here can.
    pub recording: &'static str,
    pub records: fn(bool) -> &'static str,
    /// The row about drivers that are missing, and what it says with so many megabytes to download.
    pub drivers: &'static str,
    pub drivers_missing: fn(u32) -> String,
    /// What the row says if Secure Boot is in the way of the one for NVIDIA.
    pub drivers_locked_out: &'static str,
    /// Whether to install these, with so many megabytes to download: what they are for, who makes them, and
    /// under which license.
    pub drivers_question: fn(&[Driver], u32) -> String,
    /// Not to, and to do it.
    pub drivers_options: [&'static str; 2],
    /// They are installed, and work from the next start of the computer on.
    pub drivers_ready: &'static str,
    /// Later, and now.
    pub drivers_ready_options: [&'static str; 2],
    /// What has a drive with this name ready to be taken out, while that goes on, and what came of it.
    pub take_out: fn(&str) -> String,
    pub drive_leaving: &'static str,
    pub drive_notice: fn(&DriveNotice) -> String,
    /// Removes it without what it keeps about the user, and with that.
    pub keep_browsing: &'static str,
    pub delete_browsing: &'static str,
    /// The row that opens the program for files.
    pub files: &'static str,
    pub rescan: &'static str,
    pub scanning: &'static str,

    pub language: &'static str,

    pub fullscreen: &'static str,
    /// Opening the overlay over a player with that key.
    pub overlay_key: &'static str,
    /// How large the interface is.
    pub size: &'static str,
    /// The color of what is on or chosen.
    pub accent: &'static str,
    /// The page about dates and times.
    pub date_time: &'static str,
    /// What starts Hub anew.
    pub restart: &'static str,
    pub clock: &'static str,
    pub clock_style: fn(ClockStyle) -> &'static str,
    /// Whether the date is in the bar at the top.
    pub date: &'static str,
    pub date_style: &'static str,
    pub time_zone: &'static str,
    /// What is set up at the first start is called this, and what ends it.
    pub first_start: &'static str,
    pub first_start_over: &'static str,
    /// It is the one of the system.
    pub system_zone: &'static str,
    /// The page about displays, and the one to show on.
    pub display: &'static str,
    /// It is the one that seems best.
    pub best_display: &'static str,
    /// The one that is part of the machine.
    pub built_in_display: &'static str,
    pub resolution: &'static str,
    pub refresh_rate: &'static str,
    /// Whether the display waits for the frames of games and videos.
    pub variable_refresh_rate: &'static str,
    /// Whether films with a high dynamic range are shown so.
    pub hdr: &'static str,
    /// So many thousandths of a hertz.
    pub hertz: fn(u32) -> String,
    /// Whether to go on with a display that is tried out.
    pub keep_display_question: &'static str,
    /// The answers: no, and yes.
    pub keep_display_options: [&'static str; 2],
    /// What all sound is played on, and that it is what the system says.
    pub output: &'static str,
    pub system_output: &'static str,
    /// How loud that is, and that it is silent.
    pub system_volume: &'static str,
    pub mute: &'static str,
    pub microphone: &'static str,
    pub microphone_volume: &'static str,
    /// How loud the sounds of the interface are.
    pub sound_volume: &'static str,
    /// How loud background music is.
    pub music_volume: &'static str,

    /// The setting for background music.
    pub music: &'static str,
    /// The background music where a type has none of its own.
    pub everywhere: &'static str,
    /// The music there is without a choice.
    pub default_music: &'static str,
    /// Looks for other music.
    pub choose_music: &'static str,
    pub use_this_folder: &'static str,

    /// The keyboard, the mouse and gamepads.
    pub input: &'static str,
    pub keyboard: &'static str,
    /// Where the letters are on it.
    pub key_layout: &'static str,
    /// That one is up to the system.
    pub system_layout: &'static str,
    /// How long a key is held before it repeats.
    pub key_delay: &'static str,
    /// How often it does from then on.
    pub key_rate: &'static str,
    pub per_second: fn(u32) -> String,
    pub mouse: &'static str,
    pub mouse_speed: &'static str,
    pub mouse_acceleration: &'static str,
    pub scroll_speed: &'static str,
    pub natural_scrolling: &'static str,
    pub left_handed: &'static str,

    pub gamepads: &'static str,
    pub no_gamepad: &'static str,
    /// How strongly they shake.
    pub vibration: &'static str,
    pub vibrates: fn(Vibration) -> &'static str,
    /// How far a stick is moved without anything coming of it.
    pub dead_zone: &'static str,
    pub battery: &'static str,
    /// The user said what its buttons are.
    pub assigned: &'static str,
    /// Nobody knows what its buttons are.
    pub not_recognized: &'static str,
    pub assign_buttons: &'static str,
    pub reset_buttons: &'static str,
    pub control: fn(Control) -> &'static str,
    pub key: fn(Key) -> String,
    /// What is pressed for the buttons of each console.
    pub controls: &'static str,
    /// The button that is asked for now.
    pub press: &'static str,
    /// A button that the gamepad has, and one that it lacks.
    pub has_button: &'static str,
    pub lacks_button: &'static str,

    pub theme: &'static str,
    /// Changing what the theme lets users change.
    pub theme_fields: &'static str,
    /// Taking back the values the theme has by itself.
    pub reset_theme: &'static str,
    /// The font of the system.
    pub system_font: &'static str,

    pub layout: &'static str,

    pub folders: &'static str,
    /// The folders of RetroArch's playlists.
    pub playlists: &'static str,
    /// The folders of its thumbnails.
    pub thumbnails: &'static str,
    /// How many folders there are.
    pub folder_count: fn(usize) -> String,
    pub remove: &'static str,
    pub add_folder: &'static str,
    pub add_this_folder: &'static str,
    pub default_folders: &'static str,
    pub already_added: &'static str,
    pub parent_folder: &'static str,

    pub key_set: &'static str,
    /// Something without a value.
    pub not_set: &'static str,
}

/// What there is to do while something that is played waits.
#[derive(Clone, Copy, Debug)]
#[allow(missing_docs)]
pub struct OverlayTexts {
    /// What the key is for, as the desktop shows it.
    pub key_purpose: &'static str,
    pub go_on: &'static str,
    pub browser: &'static str,
    pub leave: &'static str,
}

/// How players are set up.
#[derive(Clone, Copy, Debug)]
#[allow(missing_docs)]
pub struct PlayerTexts {
    pub player: &'static str,
    pub core: &'static str,
    /// What is done to the picture.
    pub filter: &'static str,
    pub filter_name: fn(Filter) -> &'static str,
    pub aspect_ratio: &'static str,
    pub aspect: fn(Aspect) -> &'static str,
    /// How much of the screen something has.
    pub mode: &'static str,
    pub mode_name: fn(Mode) -> &'static str,
    /// What games are drawn by.
    pub graphics_card: &'static str,
    pub integer_scale: &'static str,
    pub smooth: &'static str,
    /// How large 3D is drawn.
    pub scale: &'static str,
    /// Smoothing the edges of 3D.
    pub antialiasing: &'static str,
    /// Drawing 3D for a wide screen that the console did not have.
    pub widescreen: &'static str,
    /// So many times as much.
    pub times: fn(u8) -> String,
    /// Saving the state on leaving a game, and going on from there.
    pub resume: &'static str,
    pub rewind: &'static str,
    pub fast_forward: &'static str,
    pub run_ahead: &'static str,
    /// How many frames to run ahead, or not at all.
    pub frames: fn(u8) -> String,
    /// A core or shader that was chosen and is gone.
    pub not_installed: fn(&str) -> String,
    /// What games are played with.
    pub emulators: &'static str,
    /// The setting for which of them plays something.
    pub emulator: &'static str,
    pub add_emulator: &'static str,
    /// The programs that are games.
    pub pc_games: &'static str,
    pub add_pc_game: &'static str,
    /// Starts one without a game.
    pub open_emulator: &'static str,
    /// An emulator that can be installed, and how far that is.
    pub not_there: &'static str,
    pub installing: fn(u8) -> String,
    /// The setting for whether it plays a console.
    pub plays: fn(&str) -> String,
    /// Installs the newest version, beside the one there is.
    pub update: &'static str,
    /// What happens to what it saved when it is removed.
    pub keep_saves: &'static str,
    pub delete_saves: &'static str,
    /// What an emulator plays.
    pub consoles: &'static str,
    pub console_count: fn(usize) -> String,
    pub name: &'static str,
    pub program: &'static str,
    pub arguments: &'static str,
    pub script_before: &'static str,
    pub script_started: &'static str,
    pub script_ended: &'static str,
    /// The emulator that comes with Hub.
    pub built_in: &'static str,
}

/// BIOS files that emulators need. The questions are about these consoles, of which there is at
/// least one.
#[derive(Clone, Copy, Debug)]
pub struct BiosTexts {
    /// Choosing the folder they are in.
    pub bios: &'static str,
    /// An emulator does not have what it needs.
    pub missing: &'static str,
    /// Hub is looking for them, or downloads them.
    pub looking: fn(&[&str]) -> String,
    /// It has not found them, and does not know where they are.
    pub needed: fn(&[&str]) -> String,
    /// They are not in the folder that was chosen.
    pub not_there: fn(&[&str]) -> String,
    /// What there is to do meanwhile.
    pub looking_options: [&'static str; 1],
    /// Choosing a folder, or not.
    pub options: [&'static str; 2],
}

/// How far videos were watched.
#[derive(Clone, Copy, Debug)]
pub struct WatchedTexts {
    /// About a video that was watched to its end.
    pub watched: &'static str,
    /// Where a video was left, and how long it is, in seconds.
    pub left_at: fn(u32, u32) -> String,
    /// So many seconds.
    pub duration: fn(u32) -> String,
    /// So many seconds that are still to come.
    pub left: fn(u32) -> String,
}

/// Watching videos in mpv: the menu a gamepad opens there, and setting it up.
#[derive(Clone, Copy, Debug)]
#[allow(missing_docs)]
pub struct WatchingTexts {
    pub video: &'static str,
    pub subtitles: &'static str,
    pub audio: &'static str,
    pub episodes: &'static str,
    /// Having no subtitles.
    pub off: &'static str,
    pub player: &'static str,
    pub audio_language: &'static str,
    pub subtitle_language: &'static str,
    /// The name of a language, given what files call it.
    pub language: fn(&str) -> &str,
    pub subtitle_size: &'static str,
    pub shape: &'static str,
    pub shapes: fn(VideoShape) -> &'static str,
    /// Cutting the picture off where it does not fit the screen.
    pub fill: &'static str,
    pub deinterlace: &'static str,
    /// Going on where a video was left.
    pub resume: &'static str,
    pub hardware_decoding: &'static str,
    /// Leaving the decoding of the sound to a receiver.
    pub passthrough: &'static str,
    pub video_track: &'static str,
    pub audio_track: &'static str,
    pub subtitle_track: &'static str,
    pub audio_delay: &'static str,
    pub subtitle_delay: &'static str,
    /// How much later something is, in milliseconds.
    pub delay: fn(i32) -> String,
}

/// Setting up the comic-reader.
#[derive(Clone, Copy, Debug)]
#[allow(missing_docs)]
pub struct ReaderTexts {
    pub reader: &'static str,
    pub direction: &'static str,
    pub way: fn(ReadingDirection) -> &'static str,
    pub two_pages: &'static str,
    /// Showing the first page by itself, where there are two side by side.
    pub cover_alone: &'static str,
    pub fit: &'static str,
    pub size: fn(PageFit) -> &'static str,
    pub split_wide: &'static str,
    pub crop: &'static str,
    pub background: &'static str,
    pub color: fn(PageBackground) -> &'static str,
}

/// The collections of the user, and where those of any sort are.
#[derive(Clone, Copy, Debug)]
#[allow(missing_docs)]
pub struct CollectionTexts {
    /// What to call one.
    pub name: &'static str,
    /// Chooses a collection to add something to.
    pub add: &'static str,
    /// Makes one for it.
    pub new: &'static str,
    /// It is in it already.
    pub added: &'static str,
    /// What is in a collection, to put it in order.
    pub contents: &'static str,
    pub remove: &'static str,
    pub delete: &'static str,
    /// Does not delete it after all.
    pub keep: &'static str,
    /// There is another collection with that name.
    pub taken: &'static str,
    /// Whether it is on the tab of its type.
    pub in_tab: &'static str,
    /// Where it is on the home tab.
    pub on_home: &'static str,
    /// Not at all.
    pub off: &'static str,
    /// As one card.
    pub card: &'static str,
    /// With a shelf for what is in it.
    pub shelf: &'static str,
}

/// Setting up the music-player.
#[derive(Clone, Copy, Debug)]
#[allow(missing_docs)]
pub struct ListeningTexts {
    /// Adds music after the current track.
    pub next: &'static str,
    /// Adds music after everything else.
    pub last: &'static str,
    /// It was just added.
    pub added: &'static str,
    pub player: &'static str,
    /// Evening out the loudness that the files name.
    pub replay_gain: &'static str,
    pub gain: fn(ReplayGain) -> &'static str,
    /// Tracks following each other without a gap.
    pub gapless: &'static str,
    /// How loud a track is, compared to the others.
    pub volume: &'static str,
    /// Leaving a track out when shuffling.
    pub unshuffled: &'static str,
    /// Going on where a track was left.
    pub resume: &'static str,
}

/// Changing what is known about an item.
#[derive(Clone, Copy, Debug)]
#[allow(missing_docs)]
pub struct DetailTexts {
    pub details: &'static str,
    pub field: fn(Field) -> &'static str,
    pub change: &'static str,
    pub choose_image: &'static str,
    /// There is an image, which is from the user.
    pub own_image: &'static str,
    /// There is one, which is not.
    pub found_image: &'static str,
    pub leave_empty: &'static str,
    /// Goes back to what the files and services say.
    pub as_found: &'static str,
    /// This cannot be empty.
    pub needed: &'static str,
    /// This is not a number, as it has to be.
    pub no_number: &'static str,
}

/// Saying which entry of an online service an item or a collection is.
#[derive(Clone, Copy, Debug)]
#[allow(missing_docs)]
pub struct MatchingTexts {
    pub matches: &'static str,
    /// It is left to Hub.
    pub automatic: &'static str,
    /// It is none that the service has.
    pub nothing: &'static str,
    /// Comes before the name that is looked for.
    pub search_for: &'static str,
    pub searching: &'static str,
    pub not_found: &'static str,
}

/// What starting something is called, and saying that the user is through with it.
#[derive(Clone, Copy, Debug)]
#[allow(missing_docs)]
pub struct StartTexts {
    pub play: &'static str,
    /// Going on where it was left.
    pub resume: &'static str,
    /// The same as [`play`](Self::play), for what would go on.
    pub play_anew: &'static str,
    /// The same for a game.
    pub start_over: &'static str,
    /// For photos.
    pub look: &'static str,
    pub slideshow: &'static str,
    pub read: &'static str,
    pub read_on: &'static str,
    pub read_anew: &'static str,
    /// For videos, and comics below.
    pub watched: &'static str,
    pub not_watched: &'static str,
    pub read_all: &'static str,
    pub not_read: &'static str,
}

/// What the `.slint` files show, by the names of the `Texts` global in `texts.slint`.
#[derive(Clone, Copy, Debug)]
#[allow(missing_docs)]
pub struct UiTexts {
    pub nothing_to_show: &'static str,
    pub open: &'static str,
    pub play: &'static str,
    /// Comes right before the name of a service.
    pub credit: &'static str,
}

/// What Hub is doing while the boot screen is up.
#[derive(Clone, Copy, Debug)]
#[allow(missing_docs)]
pub struct BootTexts {
    pub themes: &'static str,
    /// Scanning; the content type whose turn it is, if any yet.
    pub scan: fn(Option<ContentKind>) -> &'static str,
    pub details: &'static str,
    pub artwork: &'static str,
}

/// What the user is told and asked when Hub cannot start.
#[derive(Clone, Copy, Debug)]
#[allow(missing_docs)]
pub struct TroubleTexts {
    /// Another Hub has the database.
    pub in_use: &'static str,
    /// The database is from a newer Hub.
    pub newer: &'static str,
    /// The database is damaged. What there is to do is listed below.
    pub damaged: &'static str,
    /// Anything else, with the error.
    pub unusable: fn(&dyn Display) -> String,
    /// Going back to a copy; when it was made.
    pub go_back: fn(&str) -> String,
    pub start_empty: &'static str,
    pub quit: &'static str,
}

/// What is in dates and times.
#[derive(Clone, Copy, Debug)]
pub struct DateTexts {
    /// The months, short.
    pub months: [&'static str; 12],
    /// The days of the week from Monday on, short.
    pub weekdays: [&'static str; 7],
    /// What comes after the time in the first and in the second half of a day.
    pub halves: [&'static str; 2],
}

/// What the user is told. Files, folders, themes and errors are given by name.
#[derive(Clone, Copy, Debug)]
#[allow(missing_docs)]
pub struct MessageTexts {
    pub scanning: &'static str,
    pub no_content: &'static str,
    pub no_match: &'static str,
    pub cannot_scan: fn(&dyn Display) -> String,
    /// A change that counts only until Hub is closed, and why.
    pub not_kept: fn(&dyn Display) -> String,
    pub nothing_changed: fn(&dyn Display) -> String,
    /// Why the computer neither starts again nor goes off.
    pub computer_stays: fn(&dyn Display) -> String,
    /// The folder, and the error.
    pub cannot_open: fn(&dyn Display, &dyn Display) -> String,
    /// A core or shader that was chosen for a game that starts, and is gone.
    pub not_used: fn(&str) -> String,
    /// An emulator that could not be installed, and why.
    pub not_installed: fn(&str, &dyn Display) -> String,
    /// An emulator that needs no update.
    pub is_newest: fn(&str) -> String,
    /// An image that was chosen, and what is wrong with it.
    pub no_image: fn(&dyn Display, &dyn Display) -> String,
    pub themes_not_reloaded: &'static str,
    pub theme_unusable: fn(&str) -> String,
    pub theme_problem: fn(&dyn Display) -> String,
    /// The player that is not installed.
    pub no_player: fn(&dyn Display) -> String,
    /// The console that nothing here can play games for.
    pub no_emulator: fn(&str) -> String,
    /// What Hub plays games with is not there, or not all of it.
    pub incomplete: &'static str,
    /// The item that could not be played, and why.
    pub not_started: fn(&str, &dyn Display) -> String,
    /// The item that was not started, as the script before that failed.
    pub script_failed: fn(&str) -> String,
    /// The video that nothing here can decode.
    pub no_picture: fn(&str) -> String,
    /// Why the machine does not begin to update itself.
    pub no_update: fn(&dyn Display) -> String,
    /// The item whose player ended with an error.
    pub ended_badly: fn(&str) -> String,
    /// Why there is no picture or video of the screen.
    pub not_captured: fn(&dyn Display) -> String,
    /// The desktop does not let Hub hear the key for the overlay.
    pub no_overlay_key: &'static str,
    /// The environment variable that sets the theme.
    pub theme_locked: fn(&str) -> String,
}

/// Networks and what is connected by Bluetooth.
#[derive(Clone, Copy, Debug)]
#[allow(missing_docs)]
pub struct NetworkTexts {
    pub network: &'static str,
    pub bluetooth: &'static str,
    /// The network that a cable leads to.
    pub cable: &'static str,
    pub wifi: &'static str,
    pub connected: &'static str,
    pub connecting: &'static str,
    pub not_connected: &'static str,
    pub out_of_reach: &'static str,
    /// Why it cannot be turned on: a switch on the machine itself is off.
    pub blocked: &'static str,
    /// Why a network cannot be connected to: it takes more than a password.
    pub other_security: &'static str,
    /// Connecting to a network that does not say its name.
    pub hidden: &'static str,
    /// That its name is being typed, and then the password for the one with this name.
    pub name: &'static str,
    pub password_for: fn(&str) -> String,
    pub connect: &'static str,
    pub disconnect: &'static str,
    pub password: &'static str,
    /// Connecting to a network whenever it is in reach.
    pub joins_itself: &'static str,
    pub address: &'static str,
    /// The address being the one that the network gives.
    pub automatic: &'static str,
    pub gateway: &'static str,
    pub dns: &'static str,
    pub apply: &'static str,
    /// Why it cannot be applied.
    pub needs_address: &'static str,
    /// What is wrong with what was typed.
    pub wrong_address: &'static str,
    pub forget: &'static str,
    /// Opening the page that a network wants to be seen first.
    pub sign_in: &'static str,
    pub sign_in_question: &'static str,
    /// The answers: no, and yes.
    pub sign_in_options: [&'static str; 2],
    /// Why it cannot be opened.
    pub no_browser: &'static str,
    pub pair: &'static str,
    pub cancel: &'static str,
    /// The device that should show this code.
    pub compare_code: fn(&str, &str) -> String,
    /// The device on which this code is to be typed.
    pub type_code: fn(&str, &str) -> String,
    pub trouble: fn(&NetworkTrouble) -> String,
    pub bluetooth_trouble: fn(&BluetoothTrouble) -> String,
}

/// Pictures and videos of the screen.
#[derive(Debug)]
pub struct CaptureTexts {
    /// The tab with them.
    pub captures: &'static str,
    pub picture: &'static str,
    pub video: &'static str,
    pub keep: &'static str,
    pub delete: &'static str,
}

/// While an external player has the screen. Each text is given the title of the item.
#[derive(Debug)]
pub struct PlayingTexts {
    /// What can be done while something plays: to stop it.
    pub playing_options: [&'static str; 1],
    pub stop_question: fn(&str) -> String,
    /// The answers: no, and yes.
    pub stop_options: [&'static str; 2],
    pub stopping: fn(&str) -> String,
}

/// `number` with `separator` between thousands.
fn thousands(number: u32, separator: char) -> String {
    let digits = number.to_string();
    let mut text = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            text.push(separator);
        }
        text.push(digit);
    }
    text
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(super) static BRACKETED: Texts = Texts {
        home: "[Home]",
        favorites: "[Favorites]",
        all_of: |kind| format!("[All {}]", (en::TEXTS.kinds)(kind)),
        items: |count| format!("[{count}]"),
        ..en::TEXTS
    };

    #[test]
    fn languages_are_found_by_their_code() {
        for &language in Language::ALL {
            assert_eq!(Language::from_code(language.code()), Some(language));
        }
        assert_eq!(Language::from_code("tlh"), None);
    }

    #[test]
    fn numbers_read_as_in_english() {
        let texts = Language::English.texts();
        assert_eq!((texts.items)(1), "1 item");
        assert_eq!((texts.items)(0), "0 items");
        assert_eq!((texts.players)(4), "1–4 players");
        assert_eq!((texts.ratings)(1_234_567), "1,234,567 ratings");
        assert_eq!((texts.score)(84), "8.4/10");
    }
}
