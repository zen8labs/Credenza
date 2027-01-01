//! What can be set without the interface, by name (ADR-0069). It is the same that the settings
//! tab changes, in the same place: a value that is taken here is one that could be chosen there.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail, ensure};
use hub_core::{
    ACCENTS, ClockStyle, ContentKind, DELAYS, DateStyle, DisplayChoice, DisplayMode, FolderUse,
    GamepadStyle, IDLE_MINUTES, IdleShow, KeyLayout, KeyboardStyle, Language, MouseStyle, Music,
    MusicPlace, Output, RATES, RETROARCH, SCROLLS, SIZES, SPEEDS, Scope, Service, System,
    TimeStyle, TimeZone, Vibration, Volumes,
};
use hub_display::theme::look::default_theme;
use hub_display::theme::package::Themes;
use hub_display::theme::ui::slot;
use hub_store::PlayerSetting;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::dirs::Dirs;
use crate::graphics;
use crate::key_layouts;
use crate::programs;
use crate::setup::Setup;
use crate::storage::Storage;
use crate::system_sound::SystemSound;

/// What to do with the settings. Not to be logged: there can be a key in it.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(Debug))]
pub enum ConfigCommand {
    /// Say what everything is set to, for people or as JSON.
    List { json: bool },
    /// Say what this is set to.
    Get(String),
    /// Set this to a value, or for folders to several.
    Set(String, Vec<String>),
    /// Set this back to what is usual.
    Unset(String),
    /// Say what is not as usual, as JSON that [`Import`](Self::Import) takes.
    Export,
    /// Set everything in this JSON, or nothing if there is a mistake in it.
    Import(String),
}

/// One thing that can be set.
#[derive(Clone, PartialEq, Debug)]
pub enum Setting {
    Language,
    Fullscreen,
    Size,
    Accent,
    Clock,
    ShowsDate,
    Date,
    Zone,
    Sounds,
    MusicVolume,
    Output,
    Display,
    /// How each display shows something.
    DisplayModes,
    /// Which displays wait for the frames of games and videos.
    DisplayVariable,
    /// Which displays show films with HDR so.
    DisplayHdr,
    KeyLayout,
    KeyDelay,
    KeyRate,
    MouseSpeed,
    MouseAcceleration,
    MouseScroll,
    MouseNatural,
    MouseLeftHanded,
    Vibration,
    /// How loud the system is, and what it records from. It keeps that itself.
    SystemVolume,
    SystemMuted,
    Microphone,
    MicrophoneVolume,
    Background(MusicPlace),
    Online,
    Key(Service),
    Folders(FolderUse),
    Theme(ContentKind),
    /// After how long without anybody there photos show.
    Screensaver,
    /// How all content of a type is played, or that of one console.
    Player(ContentKind, Option<System>, PlayerSetting),
}

const ON: &str = "on";
const OFF: &str = "off";
/// Folders, when there are to be none.
const NONE: &str = "none";
/// What is up to the system.
const SYSTEM: &str = "system";
/// Why the sound of the system stays as it is.
const FIXED: &str = "it is not up to Credenza here";
/// The display that seems best.
const AUTOMATIC: &str = "automatic";
/// The music that comes with Hub.
const DEFAULT: &str = "default";

const CLOCKS: [(ClockStyle, &str); 3] = [
    (ClockStyle::Hours24, "24h"),
    (ClockStyle::Hours12, "12h"),
    (ClockStyle::Off, OFF),
];
const DATES: [(DateStyle, &str); 3] = [
    (DateStyle::Iso, "iso"),
    (DateStyle::DayFirst, "day-first"),
    (DateStyle::MonthFirst, "month-first"),
];
const VIBRATIONS: [(Vibration, &str); 4] = [
    (Vibration::Off, OFF),
    (Vibration::Light, "light"),
    (Vibration::Medium, "medium"),
    (Vibration::Strong, "strong"),
];

impl Setting {
    /// Everything there is, except what is only for the games of one console.
    fn all() -> Vec<Self> {
        let mut all = vec![
            Self::Language,
            Self::Fullscreen,
            Self::Size,
            Self::Accent,
            Self::Clock,
            Self::ShowsDate,
            Self::Date,
            Self::Zone,
            Self::Sounds,
            Self::MusicVolume,
            Self::Output,
            Self::SystemVolume,
            Self::SystemMuted,
            Self::Microphone,
            Self::MicrophoneVolume,
            Self::Display,
            Self::DisplayModes,
            Self::DisplayVariable,
            Self::DisplayHdr,
            Self::KeyLayout,
            Self::KeyDelay,
            Self::KeyRate,
            Self::MouseSpeed,
            Self::MouseAcceleration,
            Self::MouseScroll,
            Self::MouseNatural,
            Self::MouseLeftHanded,
            Self::Vibration,
        ];
        all.extend(MusicPlace::ALL.map(Self::Background));
        all.push(Self::Online);
        let services = Service::ALL.into_iter();
        all.extend(
            services
                .filter(|service| service.needs_key())
                .map(Self::Key),
        );
        all.extend(FolderUse::ALL.map(Self::Folders));
        all.extend(ContentKind::ALL.map(Self::Theme));
        all.push(Self::Screensaver);
        for kind in ContentKind::ALL {
            let player = PlayerSetting::all(kind, false);
            all.extend(player.map(|setting| Self::Player(kind, None, setting)));
        }
        all
    }

    /// What there is for the games of `system`.
    fn of_console(system: System) -> impl Iterator<Item = Self> {
        let player = PlayerSetting::all(ContentKind::Game, true);
        player.map(move |setting| Self::Player(ContentKind::Game, Some(system), setting))
    }

    /// What it is called.
    pub fn name(&self) -> String {
        match self {
            Self::Language => "language".into(),
            Self::Fullscreen => "fullscreen".into(),
            Self::Size => "size".into(),
            Self::Accent => "accent".into(),
            Self::Clock => "time.format".into(),
            Self::ShowsDate => "time.date".into(),
            Self::Date => "time.date-format".into(),
            Self::Zone => "time.zone".into(),
            Self::Sounds => "volume.sounds".into(),
            Self::MusicVolume => "volume.music".into(),
            Self::Output => "output".into(),
            Self::SystemVolume => "sound.volume".into(),
            Self::SystemMuted => "sound.mute".into(),
            Self::Microphone => "sound.microphone".into(),
            Self::MicrophoneVolume => "sound.microphone-volume".into(),
            Self::Display => "display".into(),
            Self::DisplayModes => "display.modes".into(),
            Self::DisplayVariable => "display.variable".into(),
            Self::DisplayHdr => "display.hdr".into(),
            Self::KeyLayout => "keyboard.layout".into(),
            Self::KeyDelay => "keyboard.delay".into(),
            Self::KeyRate => "keyboard.rate".into(),
            Self::MouseSpeed => "mouse.speed".into(),
            Self::MouseAcceleration => "mouse.acceleration".into(),
            Self::MouseScroll => "mouse.scroll".into(),
            Self::MouseNatural => "mouse.natural".into(),
            Self::MouseLeftHanded => "mouse.left-handed".into(),
            Self::Vibration => "gamepads.vibration".into(),
            Self::Background(place) => {
                let place = match place {
                    MusicPlace::Everywhere => "everywhere",
                    MusicPlace::Games => "games",
                    MusicPlace::Video => "video",
                    MusicPlace::Comics => "comics",
                    MusicPlace::Photos => "photos",
                };
                format!("background-music.{place}")
            }
            Self::Online => "online".into(),
            Self::Key(service) => {
                let service = service.name().to_lowercase().replace(' ', "");
                format!("key.{service}")
            }
            Self::Folders(of) => {
                let of = match of {
                    FolderUse::Content(kind) => slot(*kind),
                    FolderUse::Playlists => "playlists",
                    FolderUse::Thumbnails => "thumbnails",
                };
                format!("folders.{of}")
            }
            Self::Theme(kind) => format!("theme.{}", slot(*kind)),
            Self::Screensaver => "photos.screensaver".into(),
            Self::Player(kind, None, setting) => format!("{}.{}", slot(*kind), setting.name()),
            Self::Player(kind, Some(system), setting) => {
                let system = system.short_name();
                format!("{}.{system}.{}", slot(*kind), setting.name())
            }
        }
    }

    /// The one with this name.
    pub fn named(name: &str) -> Result<Self> {
        let consoles = System::ALL.into_iter().flat_map(Self::of_console);
        let mut all = Self::all().into_iter().chain(consoles);
        let found = all.find(|setting| setting.name() == name);
        found.with_context(|| {
            format!("there is no setting {name:?}; \"config list\" names all there are")
        })
    }

    /// Whether its values are files or folders.
    pub fn is_path(&self) -> bool {
        matches!(self, Self::Folders(_) | Self::Background(_))
    }

    /// Whether it is kept by the system, and not by Hub.
    pub fn is_of_system(&self) -> bool {
        use Setting::{Microphone, MicrophoneVolume, SystemMuted, SystemVolume};
        matches!(
            self,
            SystemVolume | SystemMuted | Microphone | MicrophoneVolume
        )
    }

    /// Whether nobody is to see its value.
    pub fn is_secret(&self) -> bool {
        matches!(self, Self::Key(_))
    }

    fn scope(&self) -> Option<Scope> {
        match self {
            Self::Player(kind, None, _) => Some(Scope::Kind(*kind)),
            Self::Player(_, Some(system), _) => Some(Scope::all_of(*system)),
            _ => None,
        }
    }
}

/// `path` as it is from anywhere, unless it is a word for something else.
pub fn absolute(path: &str) -> Result<String> {
    if [NONE, OFF, DEFAULT].contains(&path) {
        return Ok(path.into());
    }
    let absolute = std::path::absolute(path).with_context(|| format!("{path:?} is no path"))?;
    let absolute = absolute.to_str().map(String::from);
    absolute.with_context(|| format!("the folder {path:?} is in is not valid text"))
}

/// What came of a command.
#[derive(Default)]
pub struct Done {
    /// What to print.
    pub text: String,
    /// What was set, whether or not it is another value now.
    pub set: Vec<Setting>,
}

/// The settings in `storage`, of the Hub that has its folders in `dirs`.
pub struct Config<'a> {
    pub storage: &'a Storage,
    pub dirs: &'a Dirs,
    pub sound: &'a SystemSound,
}

/// Stores a value that was found to be right.
type Change<'a> = Box<dyn FnOnce(&Storage) -> Result<()> + 'a>;

impl Config<'_> {
    /// Does what `command` says. What was set is stored, but not in effect yet.
    pub fn run(&self, command: &ConfigCommand) -> Result<Done> {
        match command {
            ConfigCommand::List { json } => {
                let all = self.list().into_iter();
                let all = all.map(|setting| (setting.name(), self.value(&setting)));
                let text = match json {
                    true => pretty(all)?,
                    false => all.map(|(name, value)| lines(&name, &value)).collect(),
                };
                Ok(Done::saying(text))
            }
            ConfigCommand::Get(name) => {
                let value = self.value(&Setting::named(name)?);
                let mut text = String::new();
                for value in texts(&value) {
                    text += &value;
                    text.push('\n');
                }
                Ok(Done::saying(text))
            }
            ConfigCommand::Set(name, values) => {
                let setting = Setting::named(name)?;
                ensure!(!values.is_empty(), "{name} needs a value");
                self.set([(setting, Some(values.clone()))])
            }
            ConfigCommand::Unset(name) => self.set([(Setting::named(name)?, None)]),
            ConfigCommand::Export => {
                let storage = Storage::in_memory()?;
                let usual = Config {
                    storage: &storage,
                    dirs: self.dirs,
                    sound: self.sound,
                };
                let own = self.list().into_iter().filter(|setting| {
                    let is_ours = !setting.is_secret() && !setting.is_of_system();
                    is_ours && self.value(setting) != usual.value(setting)
                });
                let own = own.map(|setting| (setting.name(), self.value(&setting)));
                Ok(Done::saying(pretty(own)?))
            }
            ConfigCommand::Import(text) => {
                let all: BTreeMap<String, Value> =
                    serde_json::from_str(text).context("this is not what was exported")?;
                let all = all.iter().map(|(name, value)| {
                    let setting = Setting::named(name)?;
                    ensure!(!setting.is_secret(), "{name} is not taken from a file");
                    let values = (!value.is_null()).then(|| texts(value).collect());
                    Ok((setting, values))
                });
                self.set(all.collect::<Result<Vec<_>>>()?)
            }
        }
    }

    /// Everything there is, with what is set for single consoles.
    fn list(&self) -> Vec<Setting> {
        let consoles = System::ALL.into_iter().flat_map(Setting::of_console);
        let consoles = consoles.filter(|setting| !self.value(setting).is_null());
        Setting::all().into_iter().chain(consoles).collect()
    }

    /// What `setting` is set to, or what is usual. That can be nothing.
    fn value(&self, setting: &Setting) -> Value {
        let settings = self.storage.settings.borrow();
        let setup = Setup::new(&settings, &self.dirs.default_roots);
        let sound = self.sound.shown(setup.output.as_ref());
        let switch = |on| Value::from(if on { ON } else { OFF });
        let number = |number: u32| Value::from(number.to_string());
        let path = |path: &Path| Value::from(path.to_string_lossy());
        match setting {
            Setting::Language => setup.language.code().into(),
            Setting::Fullscreen => switch(setup.display.fullscreen),
            Setting::Size => number(setup.display.size),
            Setting::Accent => hex(setup.accent).into(),
            Setting::Clock => name_of(&CLOCKS, setup.time.clock).into(),
            Setting::ShowsDate => switch(setup.time.shows_date),
            Setting::Date => name_of(&DATES, setup.time.date).into(),
            Setting::Zone => setup.time.zone.map_or(SYSTEM, TimeZone::name).into(),
            Setting::Sounds => number(setup.volumes.sounds),
            Setting::MusicVolume => number(setup.volumes.music),
            Setting::Output => {
                let output = setup.output.map(|output| output.name);
                output.unwrap_or_else(|| SYSTEM.into()).into()
            }
            Setting::SystemVolume => sound.level.map(|level| level.volume.to_string()).into(),
            Setting::SystemMuted => {
                let is_muted = sound.level.map(|level| switch(level.is_muted));
                is_muted.unwrap_or_default()
            }
            Setting::Microphone => {
                let microphone = sound.microphone.and_then(|microphone| {
                    let mut all = microphone.all.into_iter();
                    let used = all.find(|(_, node)| *node == microphone.chosen);
                    used.map(|(name, _)| name)
                });
                microphone.into()
            }
            Setting::MicrophoneVolume => {
                let volume = sound.microphone.map(|microphone| microphone.volume);
                volume.map(|volume| volume.to_string()).into()
            }
            Setting::Display => {
                let display = setup.displays.display;
                display.unwrap_or_else(|| AUTOMATIC.into()).into()
            }
            Setting::DisplayModes => {
                let modes = setup.displays.modes.iter();
                Value::Array(
                    modes
                        .map(|(id, mode)| mode_text(id, *mode).into())
                        .collect(),
                )
            }
            Setting::DisplayVariable => ids(setup.displays.variable),
            Setting::DisplayHdr => ids(setup.displays.hdr),
            Setting::KeyLayout => {
                let layout = setup.keyboard.layout.as_ref().map(key_layouts::text);
                layout.unwrap_or_else(|| SYSTEM.into()).into()
            }
            Setting::KeyDelay => number(setup.keyboard.delay),
            Setting::KeyRate => number(setup.keyboard.rate),
            Setting::MouseSpeed => setup.mouse.speed.to_string().into(),
            Setting::MouseAcceleration => switch(setup.mouse.accelerates),
            Setting::MouseScroll => number(setup.mouse.scroll),
            Setting::MouseNatural => switch(setup.mouse.natural),
            Setting::MouseLeftHanded => switch(setup.mouse.left_handed),
            Setting::Vibration => name_of(&VIBRATIONS, setup.gamepads.vibration).into(),
            Setting::Background(place) => match settings.music(*place).unwrap_or_default() {
                Music::Default => DEFAULT.into(),
                Music::Off => OFF.into(),
                Music::Own(file) => path(&file),
            },
            Setting::Online => switch(setup.lookups.online),
            // Only that there is one.
            Setting::Key(service) => settings.key(*service).map(|_| "set").into(),
            Setting::Folders(of) => {
                let mut folders = setup.folders.iter();
                let folders = folders.find(|folders| folders.of == *of);
                let paths = folders.map(|folders| &*folders.paths).unwrap_or_default();
                Value::Array(paths.iter().map(|folder| path(folder)).collect())
            }
            Setting::Theme(kind) => {
                let theme = settings.theme(*kind);
                theme.unwrap_or_else(|| default_theme(*kind)).into()
            }
            Setting::Screensaver => {
                let after = settings.idle().after;
                after.map_or_else(|| OFF.into(), number)
            }
            Setting::Player(_, _, player) => {
                let players = self.storage.players.borrow();
                let scope = setting.scope();
                scope.and_then(|scope| player.of(&players, &scope)).into()
            }
        }
    }

    /// Sets all of `wanted` if all of it is right, each to what is usual if there is no value.
    fn set(
        &self,
        wanted: impl IntoIterator<Item = (Setting, Option<Vec<String>>)>,
    ) -> Result<Done> {
        let mut changes = Vec::new();
        for (setting, values) in wanted {
            let change = self.change(&setting, values.as_deref());
            changes.push((
                change.with_context(|| format!("{} stays as it is", setting.name()))?,
                setting,
            ));
        }
        let mut done = Done::default();
        for (change, setting) in changes {
            change(self.storage)?;
            done.set.push(setting);
        }
        Ok(done)
    }

    /// What sets `setting` to `values`, if it can have those.
    fn change(&self, setting: &Setting, values: Option<&[String]>) -> Result<Change<'_>> {
        if let Setting::Folders(of) = *setting {
            let folders = values.map(folders).transpose()?;
            return Ok(Box::new(move |storage| {
                let mut settings = storage.settings.borrow_mut();
                Ok(settings.set_folders(of, folders.as_deref())?)
            }));
        }
        if *setting == Setting::DisplayModes {
            let modes = values.map(modes_of).transpose()?.unwrap_or_default();
            return Ok(displays(move |choice| DisplayChoice { modes, ..choice }));
        }
        if matches!(setting, Setting::DisplayVariable | Setting::DisplayHdr) {
            let ids = match values {
                None => BTreeSet::new(),
                Some([none]) if none == NONE => BTreeSet::new(),
                Some(ids) => ids.iter().cloned().collect(),
            };
            ensure!(!ids.contains(""), "a display has a name");
            return Ok(match setting {
                Setting::DisplayHdr => displays(move |choice| DisplayChoice { hdr: ids, ..choice }),
                _ => displays(move |choice| DisplayChoice {
                    variable: ids,
                    ..choice
                }),
            });
        }
        let value = match values {
            None => None,
            Some([value]) => Some(value.as_str()),
            Some(_) => bail!("it has one value"),
        };
        Ok(match *setting {
            Setting::Folders(_)
            | Setting::DisplayModes
            | Setting::DisplayVariable
            | Setting::DisplayHdr => {
                unreachable!("seen to above")
            }
            Setting::Language => {
                let codes = Language::ALL.iter().map(|language| language.code());
                let language = value.map_or(Ok(Language::default()), |value| {
                    Language::from_code(value).ok_or_else(|| wrong(value, codes))
                })?;
                change(move |storage| storage.settings.borrow_mut().set_language(language))
            }
            Setting::Fullscreen => {
                let on = switch(value.unwrap_or(ON))?;
                change(move |storage| storage.settings.borrow_mut().set_fullscreen(on))
            }
            Setting::Size => {
                let size = match value {
                    None => hub_core::DEFAULT_SIZE,
                    Some(value) => one_of(value, SIZES.map(|size| (size, size.to_string())))?,
                };
                change(move |storage| storage.settings.borrow_mut().set_size(size))
            }
            Setting::Accent => {
                let accent = match value {
                    None => ACCENTS[0],
                    Some(value) => one_of(value, ACCENTS.map(|accent| (accent, hex(accent))))?,
                };
                change(move |storage| storage.settings.borrow_mut().set_accent(accent))
            }
            Setting::Clock => {
                let clock = value.map(|value| one_of(value, CLOCKS)).transpose()?;
                let clock = clock.unwrap_or_default();
                time(move |time| TimeStyle { clock, ..time })
            }
            Setting::ShowsDate => {
                let shows_date = switch(value.unwrap_or(OFF))?;
                time(move |time| TimeStyle { shows_date, ..time })
            }
            Setting::Date => {
                let date = value.map(|value| one_of(value, DATES)).transpose()?;
                let date = date.unwrap_or_default();
                time(move |time| TimeStyle { date, ..time })
            }
            Setting::Zone => {
                let zone = value.filter(|value| *value != SYSTEM).map(|value| {
                    TimeZone::named(value).with_context(|| {
                        format!(
                            "there is no time zone {value:?}; there are {SYSTEM}, and names \
                             such as Asia/Ho_Chi_Minh"
                        )
                    })
                });
                let zone = zone.transpose()?;
                time(move |time| TimeStyle { zone, ..time })
            }
            Setting::Sounds => {
                let sounds = value.map_or(Ok(Volumes::default().sounds), percent)?;
                volumes(move |volumes| Volumes { sounds, ..volumes })
            }
            Setting::MusicVolume => {
                let music = value.map_or(Ok(Volumes::default().music), percent)?;
                volumes(move |volumes| Volumes { music, ..volumes })
            }
            Setting::Output => {
                // Which one that is, Hub finds out when it runs.
                let output = value.filter(|value| *value != SYSTEM).map(|name| Output {
                    name: name.into(),
                    node: None,
                    port: None,
                });
                change(move |storage| storage.settings.borrow_mut().set_output(output))
            }
            Setting::SystemVolume
            | Setting::SystemMuted
            | Setting::Microphone
            | Setting::MicrophoneVolume => {
                let value = value.context("the system keeps it, and has no usual value for it")?;
                self.change_system(setting, value)?
            }
            Setting::Display => {
                // It can be one that is not connected now.
                let display = value.filter(|value| *value != AUTOMATIC).map(String::from);
                displays(move |choice| DisplayChoice { display, ..choice })
            }
            Setting::KeyLayout => {
                let layout = value.filter(|value| *value != SYSTEM);
                let layout = layout.map(known_layout).transpose()?;
                keyboard(move |keyboard| KeyboardStyle { layout, ..keyboard })
            }
            Setting::KeyDelay => {
                let delay = value.map(|value| number_of(value, DELAYS)).transpose()?;
                let delay = delay.unwrap_or(KeyboardStyle::default().delay);
                keyboard(move |keyboard| KeyboardStyle { delay, ..keyboard })
            }
            Setting::KeyRate => {
                let rate = value.map(|value| number_of(value, RATES)).transpose()?;
                let rate = rate.unwrap_or(KeyboardStyle::default().rate);
                keyboard(move |keyboard| KeyboardStyle { rate, ..keyboard })
            }
            Setting::MouseSpeed => {
                let speed = value.map(|value| number_of(value, SPEEDS)).transpose()?;
                let speed = speed.unwrap_or_default();
                mouse(move |mouse| MouseStyle { speed, ..mouse })
            }
            Setting::MouseAcceleration => {
                let accelerates = switch(value.unwrap_or(ON))?;
                mouse(move |mouse| MouseStyle {
                    accelerates,
                    ..mouse
                })
            }
            Setting::MouseScroll => {
                let scroll = value.map(|value| number_of(value, SCROLLS)).transpose()?;
                let scroll = scroll.unwrap_or(MouseStyle::default().scroll);
                mouse(move |mouse| MouseStyle { scroll, ..mouse })
            }
            Setting::MouseNatural => {
                let natural = switch(value.unwrap_or(OFF))?;
                mouse(move |mouse| MouseStyle { natural, ..mouse })
            }
            Setting::MouseLeftHanded => {
                let left_handed = switch(value.unwrap_or(OFF))?;
                mouse(move |mouse| MouseStyle {
                    left_handed,
                    ..mouse
                })
            }
            Setting::Vibration => {
                let vibration = value.map(|value| one_of(value, VIBRATIONS)).transpose()?;
                let vibration = vibration.unwrap_or_default();
                change(move |storage| {
                    let mut settings = storage.settings.borrow_mut();
                    let dead_zones = settings.gamepads().dead_zones;
                    settings.set_gamepads(GamepadStyle {
                        vibration,
                        dead_zones,
                    });
                })
            }
            Setting::Background(place) => {
                let music = match value {
                    None | Some(DEFAULT) => Music::Default,
                    Some(OFF) => Music::Off,
                    Some(path) => Music::Own(whole(path)?),
                };
                Box::new(move |storage: &Storage| {
                    Ok(storage.settings.borrow_mut().set_music(place, &music)?)
                })
            }
            Setting::Online => {
                let on = switch(value.unwrap_or(OFF))?;
                change(move |storage| storage.settings.borrow_mut().set_online(on))
            }
            Setting::Key(service) => {
                let key = value.map(str::trim).filter(|key| !key.is_empty());
                ensure!(value.is_none() || key.is_some(), "the key is empty");
                let key = key.map(String::from);
                change(move |storage| {
                    let mut settings = storage.settings.borrow_mut();
                    settings.set_key(service, key.as_deref());
                })
            }
            Setting::Theme(kind) => {
                let theme = value.unwrap_or_else(|| default_theme(kind)).to_string();
                self.check_theme(kind, &theme)?;
                change(move |storage| storage.settings.borrow_mut().set_theme(kind, &theme))
            }
            Setting::Screensaver => {
                let after = value.filter(|value| *value != OFF);
                let after = after.map(|value| number_of(value, IDLE_MINUTES));
                let after = after.transpose()?;
                change(move |storage| {
                    let mut settings = storage.settings.borrow_mut();
                    let photos = settings.idle().photos;
                    settings.set_idle(&IdleShow { after, photos });
                })
            }
            Setting::Player(_, _, player) => {
                if let Some(value) = value {
                    let there = || match player.is_card() {
                        true => graphics_cards(),
                        false => self.emulators(),
                    };
                    let values = player.values().unwrap_or_else(there);
                    ensure!(values.iter().any(|one| one == value), wrong(value, values));
                }
                let value = value.map(String::from);
                let scope = setting.scope().context("it is for nothing")?;
                Box::new(move |storage: &Storage| {
                    let mut players = storage.players.borrow_mut();
                    Ok(player.set(&storage.store, &mut players, &scope, value.as_deref())?)
                })
            }
        })
    }

    /// What changes the sound of the system, if it can be changed.
    fn change_system(&self, setting: &Setting, value: &str) -> Result<Change<'_>> {
        let sound = self.sound;
        let shown = sound.shown(self.storage.settings.borrow().output().as_ref());
        Ok(match setting {
            Setting::SystemVolume => {
                let percent = percent(value)?;
                shown.level.context(FIXED)?;
                Box::new(move |storage| {
                    let output = storage.settings.borrow().output();
                    sound.set_volume(output.as_ref(), percent);
                    Ok(())
                })
            }
            Setting::SystemMuted => {
                let on = switch(value)?;
                shown.level.context(FIXED)?;
                Box::new(move |storage| {
                    let output = storage.settings.borrow().output();
                    sound.set_muted(output.as_ref(), on);
                    Ok(())
                })
            }
            Setting::Microphone => {
                let all = shown.microphone.context(FIXED)?.all;
                let names = all.iter().map(|(name, _)| name.clone());
                let found = all.iter().find(|(name, _)| name == value);
                let (_, node) = found.ok_or_else(|| wrong(value, names))?.clone();
                Box::new(move |_| {
                    sound.record_from(&node);
                    Ok(())
                })
            }
            _ => {
                let percent = percent(value)?;
                shown.microphone.context(FIXED)?;
                Box::new(move |_| {
                    sound.set_record_volume(percent);
                    Ok(())
                })
            }
        })
    }

    fn check_theme(&self, kind: ContentKind, theme: &str) -> Result<()> {
        let Dirs {
            themes, unpacked, ..
        } = self.dirs;
        let themes = Themes::installed(themes.clone(), &programs::ui_folder(), unpacked.clone());
        let is_for = |name: &String| themes.about(name).is_ok_and(|about| about.is_for(kind));
        let names: Vec<_> = themes.names().into_iter().filter(is_for).collect();
        ensure!(names.iter().any(|name| name == theme), wrong(theme, names));
        Ok(())
    }

    /// The ids of what games can be played with.
    fn emulators(&self) -> Vec<String> {
        let emulators = self.storage.emulators.borrow();
        let own = emulators.iter().map(|emulator| emulator.id.clone());
        std::iter::once(RETROARCH.into()).chain(own).collect()
    }
}

impl Done {
    fn saying(text: String) -> Self {
        Self {
            text,
            set: Vec::new(),
        }
    }
}

/// The ids of what games can be drawn by.
fn graphics_cards() -> Vec<String> {
    let cards = graphics::cards(Path::new("/")).into_iter();
    cards.map(|card| card.shown.id).collect()
}

/// A change that cannot fail.
fn change(then: impl FnOnce(&Storage) + 'static) -> Change<'static> {
    Box::new(move |storage| {
        then(storage);
        Ok(())
    })
}

/// A change of how dates and times are shown, from how they are by then.
fn time(then: impl FnOnce(TimeStyle) -> TimeStyle + 'static) -> Change<'static> {
    change(move |storage| {
        let mut settings = storage.settings.borrow_mut();
        let time = then(settings.time());
        settings.set_time(time);
    })
}

/// The same for how loud it is.
fn volumes(then: impl FnOnce(Volumes) -> Volumes + 'static) -> Change<'static> {
    change(move |storage| {
        let mut settings = storage.settings.borrow_mut();
        let usual = Volumes::default();
        let volumes = then(Volumes {
            sounds: settings.sound_volume().unwrap_or(usual.sounds),
            music: settings.music_volume().unwrap_or(usual.music),
        });
        settings.set_volumes(volumes);
    })
}

/// The same for the keyboard.
fn keyboard(then: impl FnOnce(KeyboardStyle) -> KeyboardStyle + 'static) -> Change<'static> {
    change(move |storage| {
        let mut settings = storage.settings.borrow_mut();
        let keyboard = then(settings.keyboard());
        settings.set_keyboard(keyboard);
    })
}

/// The displays with these `ids`.
fn ids(ids: BTreeSet<String>) -> Value {
    Value::Array(ids.into_iter().map(Value::from).collect())
}

/// The same for what to show on.
fn displays(then: impl FnOnce(DisplayChoice) -> DisplayChoice + 'static) -> Change<'static> {
    change(move |storage| {
        let mut settings = storage.settings.borrow_mut();
        let choice = then(settings.displays());
        settings.set_displays(choice);
    })
}

/// How the display with this `id` shows something, such as `DEL-A0B1-7=1920x1080@59.94`.
fn mode_text(id: &str, mode: DisplayMode) -> String {
    let DisplayMode {
        width,
        height,
        refresh,
    } = mode;
    let hertz = f64::from(refresh) / 1000.0;
    format!("{id}={width}x{height}@{hertz}")
}

/// What was written so.
fn modes_of(texts: &[String]) -> Result<BTreeMap<String, DisplayMode>> {
    if matches!(texts, [none] if none == NONE) {
        return Ok(BTreeMap::new());
    }
    let read = |text: &String| {
        let (id, mode) = text.rsplit_once('=')?;
        let (size, hertz) = mode.split_once('@')?;
        let (width, height) = size.split_once('x')?;
        let hertz: f64 = hertz.parse().ok()?;
        let mode = DisplayMode {
            width: width.parse().ok()?,
            height: height.parse().ok()?,
            // What does not fit is no rate of any display either.
            refresh: (hertz * 1000.0).round() as u32,
        };
        (!id.is_empty()).then(|| (id.to_owned(), mode))
    };
    let modes = texts.iter().map(|text| {
        read(text).with_context(|| {
            format!("it cannot be {text:?}, but such as DEL-A0B1-7=1920x1080@59.94, or {NONE}")
        })
    });
    modes.collect()
}

/// The same for the mouse.
fn mouse(then: impl FnOnce(MouseStyle) -> MouseStyle + 'static) -> Change<'static> {
    change(move |storage| {
        let mut settings = storage.settings.borrow_mut();
        let mouse = then(settings.mouse());
        settings.set_mouse(mouse);
    })
}

/// The layout that is written so, if there is one.
fn known_layout(value: &str) -> Result<KeyLayout> {
    let layout = key_layouts::from_text(value);
    let all = key_layouts::all();
    ensure!(
        // Without the list nobody knows better.
        all.is_empty() || all.iter().any(|one| one.layout == layout),
        "there is no layout {value:?}; there are {SYSTEM}, and names such as us, de and de+nodeadkeys"
    );
    Ok(layout)
}

/// What to say when something cannot be `value`, but only one of `right`.
fn wrong(value: &str, right: impl IntoIterator<Item = impl AsRef<str>>) -> anyhow::Error {
    let right: Vec<_> = right.into_iter().collect();
    let right: Vec<_> = right.iter().map(AsRef::as_ref).collect();
    anyhow!("it cannot be {value:?}; there are: {}", right.join(", "))
}

/// The one of `all` that is called `value`.
fn one_of<T, N: AsRef<str>>(value: &str, all: impl IntoIterator<Item = (T, N)>) -> Result<T> {
    let mut names = Vec::new();
    for (one, name) in all {
        if name.as_ref() == value {
            return Ok(one);
        }
        names.push(name);
    }
    Err(wrong(value, names))
}

/// The one of `all` that is `value`.
fn number_of<T: Copy + ToString, const N: usize>(value: &str, all: [T; N]) -> Result<T> {
    one_of(value, all.map(|one| (one, one.to_string())))
}

fn switch(value: &str) -> Result<bool> {
    one_of(value, [(true, ON), (false, OFF)])
}

fn percent(value: &str) -> Result<u32> {
    let percent = value.parse().ok().filter(|percent| *percent <= 100);
    percent.with_context(|| format!("it cannot be {value:?}, but a number from 0 to 100"))
}

/// The path of something Hub is to find wherever it is started.
fn whole(path: &str) -> Result<PathBuf> {
    let path = PathBuf::from(path);
    ensure!(path.is_absolute(), "{} is not a whole path", path.display());
    Ok(path)
}

fn folders(values: &[String]) -> Result<Vec<PathBuf>> {
    match values {
        [none] if none == NONE => Ok(Vec::new()),
        values => values.iter().map(|value| whole(value)).collect(),
    }
}

fn hex([red, green, blue]: [u8; 3]) -> String {
    format!("#{red:02x}{green:02x}{blue:02x}")
}

fn name_of<T: PartialEq>(all: &[(T, &'static str)], value: T) -> Option<&'static str> {
    let found = all.iter().find(|(other, _)| *other == value);
    found.map(|(_, name)| *name)
}

fn pretty(all: impl Iterator<Item = (String, Value)>) -> Result<String> {
    // In the order it comes in, which is that of the settings tab.
    let all: Vec<_> = all.collect();
    let mut text = String::from("{");
    for (at, (name, value)) in all.iter().enumerate() {
        text += if at == 0 { "\n" } else { ",\n" };
        text += &format!("  {}: {value}", Value::from(name.as_str()));
    }
    text += "\n}\n";
    Ok(text)
}

/// A value as it is typed, which for folders is several. Whoever writes JSON may use its own
/// words for a switch and a number.
fn texts(value: &Value) -> Box<dyn Iterator<Item = String> + '_> {
    match value {
        Value::Null => Box::new(std::iter::empty()),
        Value::Array(all) if all.is_empty() => Box::new(std::iter::once(NONE.into())),
        Value::Array(all) => Box::new(all.iter().flat_map(texts)),
        Value::Bool(on) => Box::new(std::iter::once(if *on { ON } else { OFF }.into())),
        Value::String(text) => Box::new(std::iter::once(text.clone())),
        other => Box::new(std::iter::once(other.to_string())),
    }
}

/// A setting for people to read, on a line for each value.
fn lines(name: &str, value: &Value) -> String {
    let mut values: Vec<_> = texts(value).collect();
    if values.is_empty() {
        values.push("-".into());
    }
    let lines = values.iter().map(|value| format!("{name:<30} {value}\n"));
    lines.collect()
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use hub_core::Library;

    use super::*;

    fn dirs() -> Dirs {
        let nowhere = Path::new("/nowhere");
        Dirs::for_sample(nowhere, nowhere.join("themes"), Library::new())
    }

    fn run(storage: &Storage, command: &ConfigCommand) -> Result<String> {
        let dirs = dirs();
        let config = Config {
            storage,
            dirs: &dirs,
            sound: &SystemSound::none(),
        };
        config.run(command).map(|done| done.text)
    }

    fn set(storage: &Storage, name: &str, values: &[&str]) -> Result<String> {
        let values = values.iter().map(|value| value.to_string()).collect();
        run(storage, &ConfigCommand::Set(name.into(), values))
    }

    fn get(storage: &Storage, name: &str) -> String {
        run(storage, &ConfigCommand::Get(name.into())).unwrap()
    }

    fn export(storage: &Storage) -> String {
        run(storage, &ConfigCommand::Export).unwrap()
    }

    #[test]
    fn everything_has_a_name_of_its_own() {
        let consoles = System::ALL.into_iter().flat_map(Setting::of_console);
        let all: Vec<_> = Setting::all().into_iter().chain(consoles).collect();
        let names: HashSet<_> = all.iter().map(Setting::name).collect();
        assert_eq!(names.len(), all.len());
        for setting in all {
            let name = setting.name();
            assert!(!name.contains(' '), "{name}");
            assert_eq!(Setting::named(&name).unwrap(), setting);
        }
    }

    #[test]
    fn what_is_set_is_said_and_can_be_unset() {
        let storage = Storage::in_memory().unwrap();
        let all = [
            ("fullscreen", "off", "on"),
            ("size", "90", "100"),
            ("accent", "#5fd0c5", "#7da2ff"),
            ("time.format", "12h", "24h"),
            ("time.date", "on", "off"),
            ("time.date-format", "day-first", "iso"),
            ("time.zone", "Asia/Ho_Chi_Minh", "system"),
            ("volume.sounds", "0", "50"),
            ("volume.music", "100", "30"),
            ("output", "TV", "system"),
            ("display", "DEL-A0B1-7", "automatic"),
            ("display.modes", "a=b=1920x1080@59.94", "none"),
            ("display.variable", "DEL-A0B1-7", "none"),
            ("display.hdr", "DEL-A0B1-7", "none"),
            ("background-music.video", "off", "default"),
            ("background-music.games", "/ü b.ogg", "default"),
            ("online", "on", "off"),
            ("folders.music", "/ü b", "none"),
        ];
        for (name, value, usual) in all {
            assert_eq!(get(&storage, name), format!("{usual}\n"), "{name}");
            set(&storage, name, &[value]).unwrap();
        }
        for (name, value, usual) in all {
            assert_eq!(get(&storage, name), format!("{value}\n"), "{name}");
            run(&storage, &ConfigCommand::Unset(name.into())).unwrap();
            assert_eq!(get(&storage, name), format!("{usual}\n"), "{name}");
        }
        assert_eq!(export(&storage), "{\n}\n");
    }

    #[test]
    fn a_wrong_value_changes_nothing() {
        let storage = Storage::in_memory().unwrap();
        for (name, value) in [
            ("language", "tlh"),
            ("fullscreen", "yes"),
            ("size", "85"),
            ("accent", "red"),
            ("time.format", "13h"),
            ("display.modes", "eDP-1=1920x1080"),
            ("display.variable", ""),
            ("display.hdr", ""),
            ("time.zone", "Mars/Olympus_Mons"),
            ("volume.music", "101"),
            ("folders.games", "roms"),
            ("theme.games", "none"),
            ("games.scale", "3"),
            ("games.card", "the fast one"),
            ("games.playstation-2.emulator", "pcsx2"),
            ("key.tmdb", " "),
        ] {
            assert!(set(&storage, name, &[value]).is_err(), "{name}");
        }
        assert!(set(&storage, "size", &["90", "100"]).is_err());
        assert_eq!(export(&storage), "{\n}\n");
        let error = set(&storage, "time.format", &["13h"]).unwrap_err();
        assert!(format!("{error:#}").contains("24h, 12h, off"));
    }

    #[test]
    fn what_is_exported_can_be_imported_elsewhere() {
        let storage = Storage::in_memory().unwrap();
        set(&storage, "time.zone", &["Asia/Ho_Chi_Minh"]).unwrap();
        set(&storage, "folders.games", &["/a", "/b"]).unwrap();
        set(&storage, "folders.comics", &["/c"]).unwrap();
        set(&storage, "games.playstation.scale", &["4"]).unwrap();
        set(&storage, "video.subtitles", &["off"]).unwrap();
        set(&storage, "key.tmdb", &["secret"]).unwrap();
        let exported = export(&storage);
        assert!(!exported.contains("secret") && !exported.contains("key."));
        let other = Storage::in_memory().unwrap();
        run(&other, &ConfigCommand::Import(exported.clone())).unwrap();
        assert_eq!(export(&other), exported);
        let players = other.players.borrow();
        let scope = Scope::all_of(System::PlayStation);
        assert_eq!(players.games(&scope).scale, Some(4));
    }

    #[test]
    fn a_file_with_a_mistake_changes_nothing() {
        let storage = Storage::in_memory().unwrap();
        for text in [
            "",
            "[]",
            r#"{"size": 90, "colour": "red"}"#,
            r#"{"size": 90, "time.format": "13h"}"#,
            r#"{"size": 90, "key.tmdb": "k"}"#,
        ] {
            let import = ConfigCommand::Import(text.into());
            assert!(run(&storage, &import).is_err(), "{text}");
        }
        assert_eq!(export(&storage), "{\n}\n");
        let own_words = r#"{"size": 90, "fullscreen": false, "folders.games": []}"#;
        run(&storage, &ConfigCommand::Import(own_words.into())).unwrap();
        assert_eq!(get(&storage, "fullscreen"), "off\n");
        assert_eq!(get(&storage, "size"), "90\n");
    }

    #[test]
    fn a_key_is_never_said() {
        let storage = Storage::in_memory().unwrap();
        assert_eq!(get(&storage, "key.rawg"), "");
        set(&storage, "key.rawg", &["secret"]).unwrap();
        assert_eq!(get(&storage, "key.rawg"), "set\n");
        for json in [true, false] {
            let all = run(&storage, &ConfigCommand::List { json }).unwrap();
            assert!(all.contains("key.rawg") && !all.contains("secret"));
        }
    }
}
