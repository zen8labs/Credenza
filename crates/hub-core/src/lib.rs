//! `hub-core` — the pure frontend application core (ADR-0013).
//!
//! This is the domain and orchestration of the launcher frontend: the content
//! [`Library`] it browses, the navigation and view-state machine
//! ([`AppState`]), the view model it presents ([`View`]), and the orchestrator
//! ([`Hub`]) that drives it all through the platform ports. It depends **only**
//! on [`hub_traits`] — the ports — and knows nothing about Slint, `wgpu`,
//! SDL, `winit`, the OS or the process API. The dependency arrow
//! points here; concrete platform code lives in an adapter (`hub-desktop`) that
//! implements the ports and wires them into this core.
//!
//! Because the core holds no platform, every rule in it is testable with fake
//! ports and plain values — no window, no audio device, no child process.
//!
//! Hub renders no content (ADR-0014): activating an item is reported by
//! [`Hub::tick`] and handed to an external player by the adapter,
//! using launch plans from `hub-players`. The
//! library itself is built from disk by `hub-library` (ADR-0017).

#![forbid(unsafe_code)]

pub mod app;
mod asking;
mod bluetooth;
mod browser;
mod captures;
pub mod collections;
mod conditions;
mod controls;
pub mod cues;
pub mod decor;
mod display;
mod drivers;
mod drives;
mod edits;
mod emulator;
pub mod favorites;
mod filter;
mod genres;
mod hardware;
pub mod hidden;
pub mod hub;
mod idle;
mod input;
pub mod language;
pub mod layout;
pub mod library;
pub mod matches;
pub mod music;
mod names;
mod network;
mod output;
mod pc;
pub mod player;
mod playing;
mod progress;
pub mod query;
pub mod settings;
mod system;
mod system_update;
mod taken;
mod text;
mod time;
mod typing;
pub mod view;

pub use app::{AppState, Effect, Slides, Tab};
pub use asking::{BiosQuestion, BiosStage, Ending, Lack};
pub use bluetooth::{
    Bluetooth, BluetoothDevice, BluetoothKind, BluetoothRequest, BluetoothTrouble, PairingCode,
    PairingQuestion,
};
pub use browser::Browser;
pub use captures::Capture;
pub use collections::{CollectionChange, Collections, Contents, Member, Own, Playlist};
pub use conditions::{Conditions, Status};
pub use controls::{
    Assigned, Buttons, Device, Drawing, Handheld, Keys, Pressed, Spot, can_be_assigned,
};
pub use display::{Display, DisplayChoice, DisplayMode, DisplayRequest, Displays};
pub use drivers::{Driver, DriverRequest, Drivers};
pub use drives::{Drive, DriveNotice};
pub use edits::{Edit, Edits, Field, Target};
pub use emulator::{Emulator, GAME, Offer, RETROARCH, Upkeep};
pub use favorites::Favorites;
pub use filter::{Filter, Source};
pub use genres::Genre;
pub use hardware::{GraphicsCard, Part, PartKind, PartState};
pub use hidden::Hidden;
pub use hub::{Flow, Hub, TickOutcome};
pub use idle::{IDLE_MINUTES, IdleShow};
pub use input::{
    DEAD_ZONES, DELAYS, GamepadStyle, InputStyle, KeyLayout, KeyboardStyle, LayoutChoice,
    MouseStyle, RATES, SCROLLS, SPEEDS, Vibration,
};
pub use language::{Language, Texts};
pub use layout::{Layout, Places, Section, Selector, Shelf, ThemeViews, ViewType, Views, Which};
pub use library::{
    ContentKind, ItemDetails, ItemId, KeptItem, Library, LibraryItem, Metadata, Rating,
};
pub use matches::{Candidate, Entry, Match, Matches, Question, Service};
pub use music::{Adding, Music, MusicAction, MusicPlace, NowPlaying, Place, Soundtrack};
pub use network::{
    KeptNetwork, Link, Network, NetworkRequest, NetworkTrouble, OwnAddress, Wifi, WifiId,
    WifiNetwork, WifiSecurity,
};
pub use output::{Level, Microphone, Output, SystemSound};
pub use pc::PcGame;
pub use player::{
    Aspect, ComicSettings, Core, FAST_FORWARD, GameSettings, Graphics, Installed, LANGUAGES,
    MOST_RUN_AHEAD, Mode, MusicSettings, PageBackground, PageFit, Picture, Players,
    ReadingDirection, ReplayGain, SAMPLES, SCALES, Scope, Shader, VideoSettings, VideoShape,
    language_names, subtitle_delays, subtitle_sizes,
};
pub use progress::{Progress, Reached};
pub use query::{Collection, Group, GroupKind, Overview, Query, Sort, auto_collections};
pub use settings::{ACCENTS, DEFAULT_SIZE, SIZES, Volumes};
pub use settings::{
    FieldOption, Files, FolderUse, Folders, Listing, Looking, Preferences, Secret, SettingsRequest,
    ThemeChoice, ThemeField, Themes,
};
pub use system::{System, thumbnail_name};
pub use system_update::{SystemUpdate, UpdateRequest, UpdateState, UpdateStep};
pub use taken::{Dated, Taken};
pub use time::{ClockStyle, DateStyle, Moment, TimeStyle, TimeZone};
pub use view::{
    BINDING_CONTRACT_VERSION, Empty, View, ViewCell, ViewChoices, ViewControl, ViewDetail,
    ViewEntry, ViewIcon, ViewJump, ViewKey, ViewMenu, ViewPanel, ViewPanelRow, ViewPicture,
    ViewPlaying, ViewSettings, ViewSettingsRow, ViewShelf, ViewTab, ViewTyping, Zone,
};
