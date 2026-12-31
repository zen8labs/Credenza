//! Settings: single values, by name.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::Arc;

use hub_core::{
    ClockStyle, ContentKind, DateStyle, DisplayChoice, DisplayMode, Driver, FolderUse,
    GamepadStyle, IdleShow, KeyLayout, KeyboardStyle, Language, Layout, MouseStyle, Music,
    MusicPlace, Output, PcGame, Query, Service, TimeStyle, TimeZone, Vibration, Volumes, Which,
};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::players::{name_in, value_in};
use crate::stored::{StoredLayout, StoredQuery, StoredWhich, kind_key, service_key};
use crate::{Store, StoreError};

const ONLINE: &str = "online";
const AWAITED_EMULATORS: &str = "emulators.awaited";
const PC_GAMES: &str = "games.pc";
const LANGUAGE: &str = "language";
const FULLSCREEN: &str = "fullscreen";
const SIZE: &str = "size";
const ACCENT: &str = "accent";
const OVERLAY_KEY: &str = "overlay.key";
const HAS_CODEC: &str = "video.openh264";
const HAD_FIRST_START: &str = "first-start.over";
const REFUSED_DRIVERS: &str = "drivers.refused";
const CLOCK: &str = "time.format";
const SHOWS_DATE: &str = "time.date";
const DATE: &str = "time.date-format";
const ZONE: &str = "time.zone";
const SOUND_VOLUME: &str = "volume.sounds";
const MUSIC_VOLUME: &str = "volume.music";
const OUTPUT: &str = "output";
const KEYBOARD: &str = "keyboard";
const DISPLAYS: &str = "displays";
const MOUSE: &str = "mouse";
const GAMEPADS: &str = "gamepads";
const LAYOUT: &str = "layout";
const IDLE_AFTER: &str = "idle.after";
const IDLE_PHOTOS: &str = "idle.photos";
const VIEWS: &str = "views";

const CLOCKS: [(ClockStyle, &str); 3] = [
    (ClockStyle::Hours24, "24h"),
    (ClockStyle::Hours12, "12h"),
    (ClockStyle::Off, "off"),
];

const DATES: [(DateStyle, &str); 3] = [
    (DateStyle::Iso, "iso"),
    (DateStyle::DayFirst, "day-first"),
    (DateStyle::MonthFirst, "month-first"),
];

const VIBRATIONS: [(Vibration, &str); 4] = [
    (Vibration::Off, "off"),
    (Vibration::Light, "light"),
    (Vibration::Medium, "medium"),
    (Vibration::Strong, "strong"),
];

/// The settings, as they are now. A change is made here at once and sent to the store.
///
/// What is not set is `None`, for whoever uses it to have a default. So is what cannot be
/// understood, which stays in the database until it is set anew.
pub struct Settings {
    /// Has keys to services in it, so it is never logged.
    values: HashMap<String, String>,
    store: Arc<Store>,
}

/// How a game for the PC is written.
#[derive(Serialize, Deserialize)]
struct StoredPcGame {
    program: PathBuf,
    #[serde(default)]
    arguments: String,
}

/// How a choice of music is written.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum StoredMusic {
    Off,
    Own(PathBuf),
}

/// How a device to play on is written.
#[derive(Serialize, Deserialize)]
struct StoredOutput {
    name: String,
    node: Option<String>,
    /// Older ones do not have it.
    #[serde(default)]
    port: Option<(String, String)>,
}

/// How the keyboard is written. What is not there is as usual, here and below.
#[derive(Serialize, Deserialize)]
#[serde(default)]
struct StoredKeyboard {
    layout: Option<String>,
    variant: String,
    delay: u32,
    rate: u32,
}

impl Default for StoredKeyboard {
    fn default() -> Self {
        KeyboardStyle::default().into()
    }
}

impl From<KeyboardStyle> for StoredKeyboard {
    fn from(style: KeyboardStyle) -> Self {
        let (layout, variant) = match style.layout {
            Some(KeyLayout { layout, variant }) => (Some(layout), variant),
            None => (None, String::new()),
        };
        Self {
            layout,
            variant,
            delay: style.delay,
            rate: style.rate,
        }
    }
}

/// How the choice of displays is written.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct StoredDisplays {
    chosen: Option<String>,
    modes: BTreeMap<String, StoredMode>,
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    variable: BTreeSet<String>,
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    hdr: BTreeSet<String>,
}

#[derive(Serialize, Deserialize)]
struct StoredMode {
    width: u32,
    height: u32,
    /// In thousandths of a hertz.
    refresh: u32,
}

/// How the mouse is written.
#[derive(Serialize, Deserialize)]
#[serde(default)]
struct StoredMouse {
    speed: i32,
    accelerates: bool,
    scroll: u32,
    natural: bool,
    left_handed: bool,
}

impl Default for StoredMouse {
    fn default() -> Self {
        MouseStyle::default().into()
    }
}

impl From<MouseStyle> for StoredMouse {
    fn from(style: MouseStyle) -> Self {
        Self {
            speed: style.speed,
            accelerates: style.accelerates,
            scroll: style.scroll,
            natural: style.natural,
            left_handed: style.left_handed,
        }
    }
}

/// How gamepads are written, apart from their buttons.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct StoredGamepads {
    vibration: Option<String>,
    dead_zones: BTreeMap<String, u32>,
}

/// The name of a file or folder is not text, as some systems allow.
#[derive(Debug, Error)]
#[error("the name of {} is not valid text", .0.display())]
pub struct NotText(pub(crate) PathBuf);

impl Settings {
    /// Reads what is in `store`.
    pub fn load(store: Arc<Store>) -> Result<Self, StoreError> {
        let values = store.settings()?;
        Ok(Self { values, store })
    }

    /// The name of the theme chosen for `kind`.
    pub fn theme(&self, kind: ContentKind) -> Option<&str> {
        self.values.get(&theme_name(kind)).map(String::as_str)
    }

    /// Chooses a theme for `kind`.
    pub fn set_theme(&mut self, kind: ContentKind, theme: &str) {
        self.put(&theme_name(kind), Some(theme.into()));
    }

    /// The folders chosen for `of`, which can be none at all.
    pub fn folders(&self, of: FolderUse) -> Option<Vec<PathBuf>> {
        self.json(folders_name(of))
    }

    /// Chooses the folders for `of`; `None` for the usual ones.
    pub fn set_folders(
        &mut self,
        of: FolderUse,
        folders: Option<&[PathBuf]>,
    ) -> Result<(), NotText> {
        let not_text = |folder: &&PathBuf| folder.to_str().is_none();
        if let Some(folder) = folders.unwrap_or_default().iter().find(not_text) {
            return Err(NotText(folder.clone()));
        }
        self.put_json(folders_name(of), folders);
        Ok(())
    }

    /// Whether to look metadata up online.
    pub fn online(&self) -> Option<bool> {
        self.json(ONLINE)
    }

    /// Turns online lookups on or off.
    pub fn set_online(&mut self, online: bool) {
        self.put_json(ONLINE, Some(online));
    }

    /// The emulators that are still to be installed by themselves, by their ids, in this order.
    /// `None` until Hub was used for the first time.
    pub fn awaited_emulators(&self) -> Option<Vec<String>> {
        self.json(AWAITED_EMULATORS)
    }

    /// Stores which are still to be installed by themselves.
    pub fn set_awaited_emulators(&mut self, ids: &[String]) {
        self.put_json(AWAITED_EMULATORS, Some(ids));
    }

    /// The games for the PC that the user added.
    pub fn pc_games(&self) -> Vec<PcGame> {
        let games: Vec<StoredPcGame> = self.json(PC_GAMES).unwrap_or_default();
        let games = games.into_iter().map(|game| PcGame {
            program: game.program,
            arguments: game.arguments,
        });
        games.collect()
    }

    /// Stores `games` in place of those there are.
    pub fn set_pc_games(&mut self, games: &[PcGame]) -> Result<(), NotText> {
        let mut programs = games.iter().map(|game| &game.program);
        if let Some(program) = programs.find(|program| program.to_str().is_none()) {
            return Err(NotText(program.clone()));
        }
        let games = games.iter().map(|game| StoredPcGame {
            program: game.program.clone(),
            arguments: game.arguments.clone(),
        });
        self.put_json(PC_GAMES, Some(games.collect::<Vec<_>>()));
        Ok(())
    }

    /// The user's key for `service`.
    pub fn key(&self, service: Service) -> Option<&str> {
        self.values.get(&key_name(service)).map(String::as_str)
    }

    /// Stores the user's key for `service`; `None` removes it.
    pub fn set_key(&mut self, service: Service, key: Option<&str>) {
        self.put(&key_name(service), key.map(String::from));
    }

    /// The language of the interface, unless this version of Hub does not have it.
    pub fn language(&self) -> Option<Language> {
        Language::from_code(self.values.get(LANGUAGE)?)
    }

    /// Chooses the language of the interface.
    pub fn set_language(&mut self, language: Language) {
        self.put(LANGUAGE, Some(language.code().into()));
    }

    /// Whether Hub fills the screen.
    pub fn fullscreen(&self) -> Option<bool> {
        self.json(FULLSCREEN)
    }

    /// Stores whether Hub fills the screen.
    pub fn set_fullscreen(&mut self, fullscreen: bool) {
        self.put_json(FULLSCREEN, Some(fullscreen));
    }

    /// How large the interface is, in percent.
    pub fn size(&self) -> Option<u32> {
        self.json(SIZE)
    }

    /// Stores how large the interface is, in percent.
    pub fn set_size(&mut self, size: u32) {
        self.put_json(SIZE, Some(size));
    }

    /// The color of what is on or chosen, in red, green and blue.
    pub fn accent(&self) -> Option<[u8; 3]> {
        self.json(ACCENT)
    }

    /// Stores the color of what is on or chosen.
    pub fn set_accent(&mut self, accent: [u8; 3]) {
        self.put_json(ACCENT, Some(accent));
    }

    /// How dates and times are shown.
    pub fn time(&self) -> TimeStyle {
        let text = |name| self.values.get(name).map(String::as_str);
        TimeStyle {
            clock: text(CLOCK)
                .and_then(|clock| value_in(&CLOCKS, clock))
                .unwrap_or_default(),
            shows_date: self.json(SHOWS_DATE).unwrap_or_default(),
            date: text(DATE)
                .and_then(|date| value_in(&DATES, date))
                .unwrap_or_default(),
            zone: text(ZONE).and_then(TimeZone::named),
        }
    }

    /// Stores how dates and times are shown.
    pub fn set_time(&mut self, time: TimeStyle) {
        let usual = TimeStyle::default();
        let clock = name_in(&CLOCKS, time.clock);
        self.put(CLOCK, clock.filter(|_| time.clock != usual.clock));
        self.put_json(SHOWS_DATE, time.shows_date.then_some(true));
        let date = name_in(&DATES, time.date);
        self.put(DATE, date.filter(|_| time.date != usual.date));
        self.put(ZONE, time.zone.map(|zone| zone.name().into()));
    }

    /// Whether Shift+Tab opens the overlay. The user allowed it then.
    pub fn overlay_key(&self) -> bool {
        self.json(OVERLAY_KEY).unwrap_or(false)
    }

    pub fn set_overlay_key(&mut self, on: bool) {
        self.put_json(OVERLAY_KEY, Some(on));
    }

    /// The photos that show while nobody uses Hub.
    pub fn idle(&self) -> IdleShow {
        let photos: Option<StoredWhich> = self.json(IDLE_PHOTOS);
        IdleShow {
            after: self.json(IDLE_AFTER),
            photos: photos.map_or_else(|| IdleShow::default().photos, Which::from),
        }
    }

    pub fn set_idle(&mut self, idle: &IdleShow) {
        self.put_json(IDLE_AFTER, idle.after);
        let is_usual = idle.photos == IdleShow::default().photos;
        let photos = (!is_usual).then(|| StoredWhich::from(&idle.photos));
        self.put_json(IDLE_PHOTOS, photos);
    }

    /// Whether the codec of Cisco is wanted where one is lacking.
    pub fn has_codec(&self) -> bool {
        self.json(HAS_CODEC).unwrap_or(true)
    }

    pub fn set_codec(&mut self, on: bool) {
        self.put_json(HAS_CODEC, Some(on));
    }

    /// Whether the user was shown what can be set up at the first start.
    pub fn had_first_start(&self) -> bool {
        self.json(HAD_FIRST_START).unwrap_or(false)
    }

    pub fn end_first_start(&mut self) {
        self.put_json(HAD_FIRST_START, Some(true));
    }

    /// Whether the user does not want to be asked about any of these drivers.
    pub fn refuses(&self, drivers: &[Driver]) -> bool {
        let refused: Vec<String> = self.json(REFUSED_DRIVERS).unwrap_or_default();
        let mut ids = drivers.iter().map(|driver| driver.id());
        ids.all(|id| refused.iter().any(|refused| refused == id))
    }

    pub fn refuse(&mut self, drivers: &[Driver]) {
        let mut refused: Vec<String> = self.json(REFUSED_DRIVERS).unwrap_or_default();
        refused.extend(drivers.iter().map(|driver| driver.id().to_owned()));
        refused.sort_unstable();
        refused.dedup();
        self.put_json(REFUSED_DRIVERS, Some(refused));
    }

    /// How loud the sounds of the interface are, in percent.
    pub fn sound_volume(&self) -> Option<u32> {
        self.json(SOUND_VOLUME)
    }

    /// How loud background music is, in percent.
    pub fn music_volume(&self) -> Option<u32> {
        self.json(MUSIC_VOLUME)
    }

    /// Stores how loud Hub is.
    pub fn set_volumes(&mut self, volumes: Volumes) {
        self.put_json(SOUND_VOLUME, Some(volumes.sounds));
        self.put_json(MUSIC_VOLUME, Some(volumes.music));
    }

    /// What everything is played on, unless that is up to the system.
    pub fn output(&self) -> Option<Output> {
        let StoredOutput { name, node, port } = self.json(OUTPUT)?;
        Some(Output { name, node, port })
    }

    /// Stores what everything is played on.
    pub fn set_output(&mut self, output: Option<Output>) {
        let output = output.map(|Output { name, node, port }| StoredOutput { name, node, port });
        self.put_json(OUTPUT, output);
    }

    /// The background music chosen for `place`.
    pub fn music(&self, place: MusicPlace) -> Option<Music> {
        let stored: StoredMusic = self.json(music_name(place))?;
        Some(match stored {
            StoredMusic::Off => Music::Off,
            StoredMusic::Own(path) => Music::Own(path),
        })
    }

    /// Chooses the background music for `place`.
    pub fn set_music(&mut self, place: MusicPlace, music: &Music) -> Result<(), NotText> {
        let stored = match music {
            Music::Default => None,
            Music::Off => Some(StoredMusic::Off),
            Music::Own(path) if path.to_str().is_none() => return Err(NotText(path.clone())),
            Music::Own(path) => Some(StoredMusic::Own(path.clone())),
        };
        self.put_json(music_name(place), stored);
        Ok(())
    }

    /// How the keyboard is set up.
    pub fn keyboard(&self) -> KeyboardStyle {
        let stored: StoredKeyboard = self.json(KEYBOARD).unwrap_or_default();
        let StoredKeyboard {
            layout,
            variant,
            delay,
            rate,
        } = stored;
        KeyboardStyle {
            layout: layout.map(|layout| KeyLayout { layout, variant }),
            delay,
            rate,
        }
    }

    /// Stores how the keyboard is set up.
    pub fn set_keyboard(&mut self, style: KeyboardStyle) {
        let own = (style != KeyboardStyle::default()).then(|| StoredKeyboard::from(style));
        self.put_json(KEYBOARD, own);
    }

    /// What displays are chosen.
    pub fn displays(&self) -> DisplayChoice {
        let stored: StoredDisplays = self.json(DISPLAYS).unwrap_or_default();
        let modes = stored.modes.into_iter().map(|(id, stored)| {
            let mode = DisplayMode {
                width: stored.width,
                height: stored.height,
                refresh: stored.refresh,
            };
            (id, mode)
        });
        DisplayChoice {
            display: stored.chosen,
            modes: modes.collect(),
            variable: stored.variable,
            hdr: stored.hdr,
        }
    }

    /// Stores what displays are chosen.
    pub fn set_displays(&mut self, choice: DisplayChoice) {
        let is_own = choice != DisplayChoice::default();
        let modes = choice.modes.into_iter().map(|(id, mode)| {
            let stored = StoredMode {
                width: mode.width,
                height: mode.height,
                refresh: mode.refresh,
            };
            (id, stored)
        });
        let own = StoredDisplays {
            chosen: choice.display,
            modes: modes.collect(),
            variable: choice.variable,
            hdr: choice.hdr,
        };
        self.put_json(DISPLAYS, is_own.then_some(own));
    }

    /// How the mouse is set up.
    pub fn mouse(&self) -> MouseStyle {
        let stored: StoredMouse = self.json(MOUSE).unwrap_or_default();
        MouseStyle {
            speed: stored.speed,
            accelerates: stored.accelerates,
            scroll: stored.scroll,
            natural: stored.natural,
            left_handed: stored.left_handed,
        }
    }

    /// Stores how the mouse is set up.
    pub fn set_mouse(&mut self, style: MouseStyle) {
        let own = (style != MouseStyle::default()).then(|| StoredMouse::from(style));
        self.put_json(MOUSE, own);
    }

    /// How gamepads are set up, apart from their buttons.
    pub fn gamepads(&self) -> GamepadStyle {
        let stored: StoredGamepads = self.json(GAMEPADS).unwrap_or_default();
        let vibration = stored.vibration.as_deref();
        GamepadStyle {
            vibration: vibration
                .and_then(|vibration| value_in(&VIBRATIONS, vibration))
                .unwrap_or_default(),
            dead_zones: stored.dead_zones,
        }
    }

    /// Stores how gamepads are set up.
    pub fn set_gamepads(&mut self, style: GamepadStyle) {
        let vibration = name_in(&VIBRATIONS, style.vibration);
        let vibration = vibration.filter(|_| style.vibration != Vibration::default());
        let own = (style != GamepadStyle::default()).then_some(StoredGamepads {
            vibration,
            dead_zones: style.dead_zones,
        });
        self.put_json(GAMEPADS, own);
    }

    /// How the screens are arranged.
    pub fn layout(&self) -> Option<Layout> {
        self.json::<StoredLayout>(LAYOUT).map(Layout::from)
    }

    /// Stores how the screens are arranged, but not what the themes suggest.
    pub fn set_layout(&mut self, layout: &Layout) {
        self.put_json(LAYOUT, Some(StoredLayout::from(layout)));
    }

    /// The saved views of a Hub that kept them by themselves, until they are forgotten.
    pub fn views(&self) -> Option<Vec<Query>> {
        self.values.get(VIEWS)?;
        let views: Option<Vec<StoredQuery>> = self.json(VIEWS);
        Some(views.into_iter().flatten().map(Query::from).collect())
    }

    /// Forgets them.
    pub fn forget_views(&mut self) {
        self.put(VIEWS, None);
    }

    fn json<T: DeserializeOwned>(&self, name: &str) -> Option<T> {
        let value = serde_json::from_str(self.values.get(name)?);
        value
            .inspect_err(|error| tracing::warn!(name, %error, "a setting cannot be understood"))
            .ok()
    }

    fn put_json(&mut self, name: &str, value: Option<impl Serialize>) {
        // Of these types, none can fail.
        match value.map(|value| serde_json::to_string(&value)).transpose() {
            Ok(value) => self.put(name, value),
            Err(error) => tracing::error!(name, %error, "a setting cannot be written"),
        }
    }

    fn put(&mut self, name: &str, value: Option<String>) {
        match &value {
            Some(value) => self.values.insert(name.into(), value.clone()),
            None => self.values.remove(name),
        };
        self.store.set(name, value);
    }
}

fn theme_name(kind: ContentKind) -> String {
    format!("theme.{}", kind_key(kind))
}

fn folders_name(of: FolderUse) -> &'static str {
    match of {
        FolderUse::Content(ContentKind::Game) => "folders.game",
        FolderUse::Content(ContentKind::Video) => "folders.video",
        FolderUse::Content(ContentKind::Music) => "folders.music",
        FolderUse::Content(ContentKind::Comic) => "folders.comic",
        FolderUse::Content(ContentKind::Photo) => "folders.photo",
        FolderUse::Playlists => "folders.playlists",
        FolderUse::Thumbnails => "folders.thumbnails",
    }
}

fn music_name(place: MusicPlace) -> &'static str {
    match place {
        MusicPlace::Everywhere => "music.general",
        MusicPlace::Games => "music.game",
        MusicPlace::Video => "music.video",
        MusicPlace::Comics => "music.comic",
        MusicPlace::Photos => "music.photo",
    }
}

fn key_name(service: Service) -> String {
    format!("key.{}", service_key(service))
}

#[cfg(test)]
pub(crate) mod tests {
    use hub_core::{Group, GroupKind, Places, Section, Selector, Shelf, ViewType};

    use super::*;

    /// The same settings, read again.
    fn again(settings: &Settings) -> Settings {
        Settings::load(settings.store.clone()).unwrap()
    }

    fn empty() -> Settings {
        Settings::load(Arc::new(Store::in_memory().unwrap())).unwrap()
    }

    #[test]
    fn games_for_the_pc_are_kept() {
        let mut settings = empty();
        assert!(settings.pc_games().is_empty());
        let games = ["/ü/ninja", "/b.sh"].map(|program| PcGame {
            program: program.into(),
            arguments: "--name \"a b\"".into(),
        });
        settings.set_pc_games(&games).unwrap();
        assert_eq!(again(&settings).pc_games(), games);
        settings.set_pc_games(&[]).unwrap();
        assert!(again(&settings).pc_games().is_empty());
    }

    #[test]
    fn displays_are_kept_also_those_that_are_gone() {
        let mut settings = empty();
        assert_eq!(settings.displays(), DisplayChoice::default());
        let mode = DisplayMode {
            width: 1920,
            height: 1080,
            refresh: 59_940,
        };
        let choice = DisplayChoice {
            display: Some("DEL-A0B1-7".into()),
            modes: [("DEL-A0B1-7".into(), mode), ("eDP-1".into(), mode)].into(),
            variable: ["DEL-A0B1-7".into()].into(),
            hdr: ["DEL-A0B1-7".into()].into(),
        };
        settings.set_displays(choice.clone());
        assert_eq!(again(&settings).displays(), choice);
        settings.set_displays(DisplayChoice::default());
        assert!(!settings.values.contains_key(DISPLAYS));
    }

    #[test]
    fn what_is_in_the_hands_of_the_user_is_kept() {
        let mut settings = empty();
        assert_eq!(settings.keyboard(), KeyboardStyle::default());
        assert_eq!(settings.mouse(), MouseStyle::default());
        assert_eq!(settings.gamepads(), GamepadStyle::default());
        let keyboard = KeyboardStyle {
            layout: Some(KeyLayout {
                layout: "de".into(),
                variant: "nodeadkeys".into(),
            }),
            delay: 300,
            ..KeyboardStyle::default()
        };
        let mouse = MouseStyle {
            speed: -3,
            natural: true,
            ..MouseStyle::default()
        };
        let gamepads = GamepadStyle {
            vibration: Vibration::Light,
            dead_zones: [("0300".to_string(), 15)].into(),
        };
        settings.set_keyboard(keyboard.clone());
        settings.set_mouse(mouse);
        settings.set_gamepads(gamepads.clone());
        let read = again(&settings);
        assert_eq!((read.keyboard(), read.mouse()), (keyboard, mouse));
        assert_eq!(read.gamepads(), gamepads);
        // What another version of Hub knows nothing of, it leaves out.
        settings.put(MOUSE, Some("{\"speed\":2}".into()));
        let faster = MouseStyle {
            speed: 2,
            ..MouseStyle::default()
        };
        assert_eq!(settings.mouse(), faster);
        // What is as usual is not written.
        settings.set_mouse(MouseStyle::default());
        assert!(!settings.values.contains_key(MOUSE));
    }

    #[test]
    fn what_is_set_is_read_again() {
        let mut settings = empty();
        let games = FolderUse::Content(ContentKind::Game);
        assert!(settings.layout().is_none() && settings.folders(games).is_none());
        settings.set_theme(ContentKind::Music, "vinyl");
        settings.set_folders(games, Some(&["/ü b".into()])).unwrap();
        settings
            .set_folders(FolderUse::Playlists, Some(&[]))
            .unwrap();
        assert_eq!(settings.awaited_emulators(), None);
        settings.set_awaited_emulators(&[]);
        settings.set_online(true);
        settings.set_key(Service::Rawg, Some("k"));
        settings.set_language(Language::English);
        settings.set_fullscreen(false);
        settings.set_size(90);
        settings.set_accent([95, 208, 197]);
        assert!(!settings.overlay_key());
        settings.set_overlay_key(true);
        assert!(settings.overlay_key());
        assert_eq!(settings.idle(), IdleShow::default());
        let idle = IdleShow {
            after: Some(10),
            photos: Which::One(Group::Photos("2024/Kyoto".into())),
        };
        settings.set_idle(&idle);
        assert_eq!(settings.idle(), idle);
        assert!(settings.has_codec() && !settings.had_first_start());
        settings.set_codec(false);
        settings.end_first_start();
        settings.refuse(&[Driver::IntelVideo]);
        let time = TimeStyle {
            clock: ClockStyle::Hours12,
            shows_date: true,
            date: DateStyle::MonthFirst,
            zone: TimeZone::named("Asia/Ho_Chi_Minh"),
        };
        assert_eq!(settings.time(), TimeStyle::default());
        settings.set_time(time);
        settings.set_volumes(Volumes {
            sounds: 70,
            music: 0,
        });

        let read = again(&settings);
        assert_eq!(read.theme(ContentKind::Music), Some("vinyl"));
        assert_eq!(read.theme(ContentKind::Game), None);
        assert_eq!(read.folders(games), Some(vec!["/ü b".into()]));
        assert_eq!(read.folders(FolderUse::Playlists), Some(vec![]));
        assert_eq!(read.online(), Some(true));
        assert_eq!(read.awaited_emulators(), Some(vec![]));
        assert_eq!(read.key(Service::Rawg), Some("k"));
        assert_eq!(read.language(), Some(Language::English));
        assert_eq!((read.fullscreen(), read.size()), (Some(false), Some(90)));
        assert_eq!(read.accent(), Some([95, 208, 197]));
        assert!(read.had_first_start() && !read.has_codec());
        assert!(read.refuses(&[Driver::IntelVideo]));
        // Another card was put in.
        assert!(!read.refuses(&Driver::ALL));
        assert_eq!(read.time(), time);
        let volumes = (read.sound_volume(), read.music_volume());
        assert_eq!(volumes, (Some(70), Some(0)));

        settings.set_folders(games, None).unwrap();
        settings.set_key(Service::Rawg, None);
        let read = again(&settings);
        assert_eq!((read.folders(games), read.key(Service::Rawg)), (None, None));
    }

    #[test]
    fn what_cannot_be_understood_is_as_if_not_set() {
        let mut settings = empty();
        settings.put(LAYOUT, Some("{\"home\":7}".into()));
        settings.put(LANGUAGE, Some("tlh".into()));
        settings.put(SIZE, Some("large".into()));
        settings.put(ZONE, Some("Mars/Olympus_Mons".into()));
        let read = again(&settings);
        assert!(read.layout().is_none() && read.language().is_none() && read.size().is_none());
        assert_eq!(read.time(), TimeStyle::default());
    }

    #[test]
    fn every_choice_of_music_round_trips() {
        let mut settings = empty();
        let choices = [
            Music::Own("/ü b".into()),
            Music::Off,
            Music::Default,
            Music::Own("/c.ogg".into()),
            Music::Own("/d".into()),
        ];
        for (place, music) in MusicPlace::ALL.into_iter().zip(&choices) {
            settings.set_music(place, music).unwrap();
        }
        let read = again(&settings);
        let read = MusicPlace::ALL.map(|place| read.music(place).unwrap_or_default());
        assert_eq!(read, choices);
        let games = MusicPlace::Everywhere;
        settings.set_music(games, &Music::Default).unwrap();
        assert_eq!(again(&settings).music(games), None);
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_without_a_name_in_text_is_refused() {
        use std::os::unix::ffi::OsStringExt;
        let mut settings = empty();
        let odd = PathBuf::from(std::ffi::OsString::from_vec(vec![b'/', 0xff]));
        let refused = settings.set_folders(FolderUse::Playlists, Some(&[odd]));
        assert!(refused.is_err());
        assert_eq!(settings.folders(FolderUse::Playlists), None);
    }

    pub(crate) fn groups() -> Vec<Group> {
        let album = |artist: Option<&str>| Group::Album {
            artist: artist.map(String::from),
            album: "Hits".into(),
        };
        vec![
            Group::System("Super Nintendo".into()),
            Group::Movies,
            Group::Show("Firefly".into()),
            Group::Artist("Beyoncé \"B\"".into()),
            album(None),
            album(Some("Queen")),
            Group::Series("Saga".into()),
            Group::Playlist {
                name: "Đêm".into(),
                file: "/music/Đêm.m3u".into(),
            },
            Group::Own("Đêm".into()),
        ]
    }

    #[test]
    fn two_shelves_of_an_older_hub_are_one() {
        let home = |shelves: &str| {
            let mut settings = empty();
            let layout =
                format!(r#"{{"home":[{shelves}],"tabs":[],"collections":[],"everything":null}}"#);
            settings.put_json(
                LAYOUT,
                serde_json::from_str::<serde_json::Value>(&layout).ok(),
            );
            let shelves = again(&settings).layout().unwrap().home.into_iter();
            let shelves = shelves.map(|shelf| (shelf.section, shelf.title, shelf.hidden));
            shelves.collect::<Vec<_>>()
        };
        let before = r#"{"show":"favorites","title":null},
            {"show":"reading","title":null,"hidden":true},
            {"show":"heard","title":null},
            {"show":"watching","title":"Tonight"}"#;
        let expected = [
            (Section::Favorites, None, false),
            (Section::Continue, Some("Tonight".into()), false),
            (Section::Heard, None, false),
        ];
        assert_eq!(home(before), expected);
        let hidden = r#"{"show":"watching","title":null,"hidden":true},
            {"show":"reading","title":null,"hidden":true}"#;
        assert_eq!(home(hidden), [(Section::Continue, None, true)]);
    }

    #[test]
    fn every_kind_of_layout_round_trips() {
        let selectors = groups().into_iter().map(Selector::One);
        let selectors = selectors.chain([Selector::All(GroupKind::Album)]);
        let selectors: Vec<_> = selectors.collect();
        let shelf = |section| Shelf {
            title: None,
            section,
            hidden: false,
        };
        let mut home: Vec<_> = selectors
            .iter()
            .cloned()
            .map(|selector| shelf(Section::Groups(selector)))
            .chain(
                [
                    Section::Favorites,
                    Section::Continue,
                    Section::Heard,
                    Section::MostHeard,
                ]
                .map(shelf),
            )
            .collect();
        home[2].title = Some("Keep watching".into());
        home[3].hidden = true;
        let views = ViewType::ALL.into_iter().cycle();
        let which = groups().into_iter().map(Which::One);
        let which = which.chain([ContentKind::Game].map(Which::All));
        let which = which.chain([ContentKind::Comic].map(Which::Favorites));
        let places = which.zip([true, false].into_iter().cycle());
        let places = places.map(|(which, tab)| (which, Places { tab, home: !tab }));
        let places = places.collect();
        let layout = Layout {
            home,
            tabs: ContentKind::ALL.into_iter().zip(ViewType::ALL).collect(),
            collections: selectors.into_iter().zip(views).collect(),
            places,
            everything: Some(ViewType::List),
            themes: Default::default(),
        };
        let mut settings = empty();
        settings.set_layout(&layout);
        assert_eq!(again(&settings).layout(), Some(layout));
        settings.set_layout(&Layout::default());
        assert_eq!(again(&settings).layout(), Some(Layout::default()));
    }
}
