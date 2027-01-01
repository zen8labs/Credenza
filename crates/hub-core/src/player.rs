//! How players are set up: for a content type, a collection in it, or one item (ADR-0030).
//!
//! The closest level that says something counts, for each setting on its own. A setting no
//! level says anything about is left to the player.

use std::collections::BTreeMap;
use std::path::PathBuf;

use crate::controls::{Buttons, Handheld, Keys};
use crate::filter::Filter;
use crate::language::WatchingTexts;
use crate::library::{ContentKind, ItemId, LibraryItem};
use crate::names::Names;
use crate::query::Group;
use crate::system::System;

/// What settings are for.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Scope {
    /// Everything of a type.
    Kind(ContentKind),
    /// One collection, by the name its items give it.
    Group(Group),
    /// One item.
    Item(ItemId),
}

impl Scope {
    /// All that is for `system`.
    pub fn all_of(system: System) -> Self {
        Self::Group(Group::System(system.label().into()))
    }
}

/// The shape a game is shown in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Aspect {
    /// What the core says is right.
    Core,
    /// 4:3, as on a television of the time.
    Standard,
    /// 16:9.
    Wide,
    /// Pixels as wide as they are high.
    SquarePixels,
    /// Whatever fills the screen.
    Stretched,
}

/// How much of the screen something has (ADR-0090).
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Mode {
    /// All of it.
    #[default]
    Fullscreen,
    /// A part, with what Hub has around it.
    Decorated,
}

impl Mode {
    pub(crate) const ALL: [Self; 2] = [Self::Fullscreen, Self::Decorated];
}

impl Aspect {
    pub(crate) const ALL: [Self; 5] = [
        Self::Core,
        Self::Standard,
        Self::Wide,
        Self::SquarePixels,
        Self::Stretched,
    ];
}

/// What is done to the picture of a game. It is one choice, as two at once would spoil each other.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Shader {
    /// A filter of Hub, for whatever plays, or none at all.
    Filter(Filter),
    /// One of RetroArch, which only that can do: the preset in this file, relative to the directory of shaders if it is in there.
    Preset(PathBuf),
}

/// The most frames there are to choose from for [`GameSettings::run_ahead`].
pub const MOST_RUN_AHEAD: u8 = 4;

/// How many times as large as on the console 3D games can be drawn, each way.
pub const SCALES: [u8; 5] = [1, 2, 4, 6, 8];

/// How many samples there are to choose from for [`GameSettings::antialiasing`].
pub const SAMPLES: [u8; 3] = [0, 2, 4];

/// How many times as fast games can run when they are to run fast.
pub const FAST_FORWARD: [u8; 6] = [2, 3, 4, 6, 8, 10];

/// Settings for games. `None` means not set, which is not the same as off.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct GameSettings {
    /// The [`Emulator`](crate::Emulator) that plays, by its id, or
    /// [`RETROARCH`](crate::RETROARCH). Not for all games at once.
    pub emulator: Option<String>,
    /// What is pressed on gamepads. This and the next are for every emulator, but not for all
    /// games at once. So is what [`Graphics`] is about, for those that Hub knows. The rest is for
    /// RetroArch only.
    pub buttons: Option<Buttons>,
    /// What is pressed on the keyboard.
    pub keys: Option<Keys>,
    /// The libretro core, by its base name such as `snes9x`. Not for all games at once.
    pub core: Option<String>,
    /// The filter. For every emulator, and for all games at once too.
    pub shader: Option<Shader>,
    /// The shape of the picture.
    pub aspect: Option<Aspect>,
    /// How much of the screen it has. For every emulator, and for all games at once too.
    pub mode: Option<Mode>,
    /// The [`GraphicsCard`](crate::GraphicsCard) that draws, by its id. For every emulator, and for all games at
    /// once too. One that is not there is as good as none.
    pub card: Option<String>,
    /// Whether to enlarge by whole numbers only.
    pub integer_scale: Option<bool>,
    /// Whether to smooth the enlarged picture.
    pub smooth: Option<bool>,
    /// How many times as large as on the console 3D is drawn, each way.
    pub scale: Option<u8>,
    /// How many samples the edges of 3D are smoothed with; 0 for not at all.
    pub antialiasing: Option<u8>,
    /// Whether 3D is drawn for a wide screen that the console did not have. Not for all games at
    /// once, as many go wrong with it.
    pub widescreen: Option<bool>,
    /// Whether to save the state on leaving, and go on from there.
    pub resume: Option<bool>,
    /// Whether one can rewind.
    pub rewind: Option<bool>,
    /// How many times as fast it runs while that is asked for.
    pub fast_forward: Option<u8>,
    /// How many frames to run ahead, against lag; 0 for not at all.
    pub run_ahead: Option<u8>,
}

impl GameSettings {
    /// The filter of Hub that it is shown with.
    pub fn filter(&self) -> Filter {
        match self.shader {
            Some(Shader::Filter(filter)) => filter,
            Some(Shader::Preset(_)) | None => Filter::Off,
        }
    }

    /// The shape that a game of `system` is to have. What a core says is only about that of a television,
    /// which is what a filter counts pixels by.
    pub fn aspect_on(&self, system: System) -> Aspect {
        let aspect = self.aspect.unwrap_or(Aspect::Core);
        let is_on_television = Handheld::of(system).is_none() && system.shape() == (4, 3);
        match aspect {
            Aspect::Core if is_on_television && self.filter() != Filter::Off => Aspect::Standard,
            aspect => aspect,
        }
    }

    /// What is set here, and else what is in `other`.
    #[must_use]
    fn or(self, other: &Self) -> Self {
        Self {
            mode: self.mode.or(other.mode),
            card: self.card.or_else(|| other.card.clone()),
            emulator: self.emulator.or_else(|| other.emulator.clone()),
            buttons: self.buttons.or_else(|| other.buttons.clone()),
            keys: self.keys.or_else(|| other.keys.clone()),
            core: self.core.or_else(|| other.core.clone()),
            shader: self.shader.or_else(|| other.shader.clone()),
            aspect: self.aspect.or(other.aspect),
            integer_scale: self.integer_scale.or(other.integer_scale),
            smooth: self.smooth.or(other.smooth),
            scale: self.scale.or(other.scale),
            antialiasing: self.antialiasing.or(other.antialiasing),
            widescreen: self.widescreen.or(other.widescreen),
            resume: self.resume.or(other.resume),
            rewind: self.rewind.or(other.rewind),
            fast_forward: self.fast_forward.or(other.fast_forward),
            run_ahead: self.run_ahead.or(other.run_ahead),
        }
    }
}

/// The way the pages of a comic follow each other.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ReadingDirection {
    /// As in most books.
    LeftToRight,
    /// As in manga.
    RightToLeft,
    /// One below the other, as in webtoons.
    Strip,
}

impl ReadingDirection {
    pub(crate) const ALL: [Self; 3] = [Self::LeftToRight, Self::RightToLeft, Self::Strip];
}

/// How large the pages of a comic are.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PageFit {
    /// As large as they are seen whole.
    Screen,
    /// As wide as the screen.
    Width,
}

impl PageFit {
    pub(crate) const ALL: [Self; 2] = [Self::Screen, Self::Width];
}

/// What is around the pages of a comic.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[allow(missing_docs)]
pub enum PageBackground {
    Black,
    Gray,
    White,
}

impl PageBackground {
    pub(crate) const ALL: [Self; 3] = [Self::Black, Self::Gray, Self::White];
}

/// Settings for the comic-reader. `None` means not set, which leaves it to the reader.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct ComicSettings {
    /// The way pages follow each other. For all comics, it is for those that do not say
    /// theirs.
    pub direction: Option<ReadingDirection>,
    /// Whether to show two pages side by side.
    pub two_pages: Option<bool>,
    /// Whether to show the first page by itself then.
    pub cover_alone: Option<bool>,
    /// How large pages are.
    pub fit: Option<PageFit>,
    /// Whether to show the halves of a wide page one after the other.
    pub split_wide: Option<bool>,
    /// Whether to cut off empty borders.
    pub crop: Option<bool>,
    /// What is around the pages.
    pub background: Option<PageBackground>,
    /// How much of the screen they have.
    pub mode: Option<Mode>,
}

impl ComicSettings {
    /// What is set here, and else what is in `other`.
    #[must_use]
    fn or(self, other: Self) -> Self {
        Self {
            direction: self.direction.or(other.direction),
            two_pages: self.two_pages.or(other.two_pages),
            cover_alone: self.cover_alone.or(other.cover_alone),
            fit: self.fit.or(other.fit),
            split_wide: self.split_wide.or(other.split_wide),
            crop: self.crop.or(other.crop),
            background: self.background.or(other.background),
            mode: self.mode.or(other.mode),
        }
    }
}

/// Which loudness that music files name is evened out.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ReplayGain {
    /// None.
    Off,
    /// That of each track.
    Track,
    /// That of the album, so its quiet tracks stay quiet.
    Album,
}

impl ReplayGain {
    pub(crate) const ALL: [Self; 3] = [Self::Off, Self::Track, Self::Album];
}

/// How loud a track can be made, in percent of the others, with the usual 100 among them.
pub(crate) fn track_volumes() -> Vec<u8> {
    (10..=150).step_by(10).collect()
}

/// Settings for the music-player. `None` means not set, which leaves it to the player.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct MusicSettings {
    /// Which loudness is evened out.
    pub replay_gain: Option<ReplayGain>,
    /// Whether tracks follow each other without a gap.
    pub gapless: Option<bool>,
    /// How loud it is, in percent of the others. This and the rest are only for a track.
    pub volume: Option<u8>,
    /// Whether it is left out when shuffling.
    pub unshuffled: Option<bool>,
    /// Whether it goes on where it was left, as for a long recording.
    pub resume: Option<bool>,
    /// How much of the screen the cover has.
    pub mode: Option<Mode>,
}

impl MusicSettings {
    /// What is set here, and else what is in `other`.
    #[must_use]
    fn or(self, other: Self) -> Self {
        Self {
            replay_gain: self.replay_gain.or(other.replay_gain),
            gapless: self.gapless.or(other.gapless),
            volume: self.volume.or(other.volume),
            unshuffled: self.unshuffled.or(other.unshuffled),
            resume: self.resume.or(other.resume),
            mode: self.mode.or(other.mode),
        }
    }
}

/// The shape a video is shown in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum VideoShape {
    /// What the file says.
    File,
    /// 4:3.
    Standard,
    /// 16:9.
    Wide,
    /// 2.35:1, as in the cinema.
    Cinema,
}

impl VideoShape {
    pub(crate) const ALL: [Self; 4] = [Self::File, Self::Standard, Self::Wide, Self::Cinema];
}

/// The languages there are to choose from, as files name them.
pub const LANGUAGES: [&str; 19] = [
    "ar", "de", "en", "es", "fr", "hi", "id", "it", "ja", "ko", "nl", "pl", "pt", "ru", "sv", "th",
    "tr", "vi", "zh",
];

/// The names of languages in the words of `texts`, each after a code that files have for it: the
/// one of two letters, and those of three.
pub fn language_names(texts: &WatchingTexts) -> Vec<(&'static str, &'static str)> {
    let longer: [&[&str]; LANGUAGES.len()] = [
        &["ara"],
        &["deu", "ger"],
        &["eng"],
        &["spa"],
        &["fra", "fre"],
        &["hin"],
        &["ind"],
        &["ita"],
        &["jpn"],
        &["kor"],
        &["nld", "dut"],
        &["pol"],
        &["por"],
        &["rus"],
        &["swe"],
        &["tha"],
        &["tur"],
        &["vie"],
        &["zho", "chi"],
    ];
    let mut names = Vec::new();
    for (code, longer) in LANGUAGES.into_iter().zip(longer) {
        let name = (texts.language)(code);
        names.push((code, name));
        names.extend(longer.iter().map(|code| (*code, name)));
    }
    names
}

/// How large subtitles can be, in percent of what is usual, with that among them.
pub fn subtitle_sizes() -> Vec<u16> {
    vec![50, 60, 75, 90, 100, 110, 125, 150, 175, 200]
}

/// The tracks of a video there are to choose from.
pub(crate) const VIDEO_TRACKS: [u8; 9] = [1, 2, 3, 4, 5, 6, 7, 8, 9];

/// How many tenths of a second something can be late, or early.
const MOST_DELAY: i32 = 50;

/// How much later than the picture something can be, in milliseconds, from early to late with
/// none among them.
pub fn subtitle_delays() -> Vec<i32> {
    let delays = -MOST_DELAY..=MOST_DELAY;
    delays.map(|tenths| tenths * 100).collect()
}

/// Settings for mpv. `None` means not set, which leaves it to what mpv remembers of the video,
/// and else to its own configuration.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct VideoSettings {
    /// The language of the sound, such as `ja`.
    pub audio_language: Option<String>,
    /// The language of the subtitles.
    pub subtitle_language: Option<String>,
    /// Whether there are subtitles.
    pub subtitles: Option<bool>,
    /// How large they are, in percent of what is usual.
    pub subtitle_size: Option<u16>,
    /// The shape of the picture.
    pub shape: Option<VideoShape>,
    /// Whether to cut the picture off so that it fills the screen.
    pub fill: Option<bool>,
    /// Whether to put the two halves together that pictures made for old televisions have.
    pub deinterlace: Option<bool>,
    /// Whether to go on where a video was left. It is so unless this says otherwise.
    pub resume: Option<bool>,
    /// Whether the graphics card decodes, where it can. This and the next are only for all
    /// videos.
    pub hardware_decoding: Option<bool>,
    /// Whether to leave decoding the sound to what the computer is connected to.
    pub passthrough: Option<bool>,
    /// Which of the tracks to see, counted from 1. This and the rest are only for one video.
    pub video_track: Option<u8>,
    /// The same for the sound.
    pub audio_track: Option<u8>,
    /// The same for the subtitles, which it turns on.
    pub subtitle_track: Option<u8>,
    /// How much later than the picture the sound is, in milliseconds.
    pub audio_delay: Option<i32>,
    /// The same for the subtitles.
    pub subtitle_delay: Option<i32>,
    /// How much of the screen it has.
    pub mode: Option<Mode>,
    /// How its picture is to look.
    pub filter: Option<Filter>,
}

impl VideoSettings {
    /// What is set here, and else what is in `other`.
    #[must_use]
    fn or(self, other: Self) -> Self {
        Self {
            audio_language: self.audio_language.or(other.audio_language),
            subtitle_language: self.subtitle_language.or(other.subtitle_language),
            subtitles: self.subtitles.or(other.subtitles),
            subtitle_size: self.subtitle_size.or(other.subtitle_size),
            shape: self.shape.or(other.shape),
            fill: self.fill.or(other.fill),
            deinterlace: self.deinterlace.or(other.deinterlace),
            resume: self.resume.or(other.resume),
            hardware_decoding: self.hardware_decoding.or(other.hardware_decoding),
            passthrough: self.passthrough.or(other.passthrough),
            video_track: self.video_track.or(other.video_track),
            audio_track: self.audio_track.or(other.audio_track),
            subtitle_track: self.subtitle_track.or(other.subtitle_track),
            audio_delay: self.audio_delay.or(other.audio_delay),
            subtitle_delay: self.subtitle_delay.or(other.subtitle_delay),
            mode: self.mode.or(other.mode),
            filter: self.filter.or(other.filter),
        }
    }
}

/// A libretro core that is installed.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Core {
    /// Its base name, which it is chosen by.
    pub id: String,
    /// Its name.
    pub name: String,
    /// The consoles whose games it plays, as items name them; empty if that is not known.
    pub systems: Vec<String>,
    /// Those that Hub uses it for unless another is chosen.
    pub usual_for: Vec<String>,
    /// How it can draw 3D.
    pub graphics: Graphics,
}

/// How something that plays games can draw 3D otherwise than the console did.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Graphics {
    /// The most it can do of [`GameSettings::scale`]: 1 if it cannot draw larger.
    pub most_scale: u8,
    /// Whether it can do [`GameSettings::antialiasing`].
    pub antialiasing: bool,
    /// Whether it can do [`GameSettings::widescreen`].
    pub widescreen: bool,
}

/// How 3D is to be drawn. By default, it is as on the console.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Picture {
    /// How many times as large, each way.
    pub scale: u8,
    /// How many samples its edges are smoothed with; 0 for not at all.
    pub samples: u8,
    /// Whether it is for a wide screen that the console did not have.
    pub wide: bool,
}

impl Default for Picture {
    fn default() -> Self {
        Self {
            scale: 1,
            samples: 0,
            wide: false,
        }
    }
}

impl Graphics {
    /// That of something that draws as the console did, and nothing else.
    pub const PLAIN: Self = Self {
        most_scale: 1,
        antialiasing: false,
        widescreen: false,
    };

    /// What it can do for a game for `system`: some have a wide picture by themselves.
    #[must_use]
    pub fn on(self, system: System) -> Self {
        Self {
            widescreen: self.widescreen && !system.is_wide(),
            ..self
        }
    }

    /// How it draws a game as `settings` say, as far as it can.
    pub fn picture(self, settings: &GameSettings) -> Picture {
        let usual = Picture::default();
        let samples = settings.antialiasing.filter(|_| self.antialiasing);
        Picture {
            scale: settings.scale.unwrap_or(usual.scale).min(self.most_scale),
            samples: samples.unwrap_or(usual.samples),
            wide: self.widescreen && settings.widescreen.unwrap_or(usual.wide),
        }
    }
}

/// Something chosen that may not be installed any more.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Installed {
    /// A core, by its base name.
    Core(String),
    /// The preset of a shader.
    Shader(PathBuf),
}

/// The settings of all players.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct Players {
    games: BTreeMap<Scope, GameSettings>,
    comics: BTreeMap<Scope, ComicSettings>,
    music: BTreeMap<Scope, MusicSettings>,
    videos: BTreeMap<Scope, VideoSettings>,
    /// How much of the screen photos have. One looks at many of them in turn, so it is the same for
    /// all.
    pub photo_mode: Option<Mode>,
}

impl Players {
    /// Those in `games`, `comics`, `music` and `videos`.
    pub fn new(
        games: impl IntoIterator<Item = (Scope, GameSettings)>,
        comics: impl IntoIterator<Item = (Scope, ComicSettings)>,
        music: impl IntoIterator<Item = (Scope, MusicSettings)>,
        videos: impl IntoIterator<Item = (Scope, VideoSettings)>,
    ) -> Self {
        Self {
            games: games.into_iter().collect(),
            comics: comics.into_iter().collect(),
            music: music.into_iter().collect(),
            videos: videos.into_iter().collect(),
            photo_mode: None,
        }
    }

    /// What is set for the videos in `scope` itself.
    pub fn videos(&self, scope: &Scope) -> VideoSettings {
        self.videos.get(scope).cloned().unwrap_or_default()
    }

    /// Sets everything for the videos in `scope`.
    pub fn set_videos(&mut self, scope: Scope, settings: VideoSettings) {
        if settings == VideoSettings::default() {
            self.videos.remove(&scope);
        } else {
            self.videos.insert(scope, settings);
        }
    }

    /// What counts for videos in `scopes`, the closest first.
    pub(crate) fn videos_in(&self, scopes: &[Scope]) -> VideoSettings {
        let levels = scopes.iter().map(|scope| self.videos(scope));
        levels.fold(VideoSettings::default(), VideoSettings::or)
    }

    /// The mode for a video in `scopes`, the closest first.
    pub(crate) fn mode_of_video(&self, scopes: &[Scope]) -> Mode {
        self.videos_in(scopes).mode.unwrap_or_default()
    }

    /// The filter for a video in `scopes`, the closest first.
    pub(crate) fn filter_of_video(&self, scopes: &[Scope]) -> Filter {
        self.videos_in(scopes).filter.unwrap_or_default()
    }

    /// What is set for a video in `scopes`, the closest first, by something closer than all
    /// videos: that goes for whatever else is played after it.
    pub(crate) fn for_video(&self, scopes: &[Scope]) -> VideoSettings {
        self.videos_in(&close(scopes))
    }

    /// What is set for the music in `scope` itself.
    pub fn music(&self, scope: &Scope) -> MusicSettings {
        self.music.get(scope).cloned().unwrap_or_default()
    }

    /// Sets everything for the music in `scope`.
    pub fn set_music(&mut self, scope: Scope, settings: MusicSettings) {
        if settings == MusicSettings::default() {
            self.music.remove(&scope);
        } else {
            self.music.insert(scope, settings);
        }
    }

    /// What counts for music in `scopes`, the closest first.
    pub(crate) fn music_in(&self, scopes: &[Scope]) -> MusicSettings {
        let levels = scopes.iter().map(|scope| self.music(scope));
        levels.fold(MusicSettings::default(), MusicSettings::or)
    }

    /// The mode for a track in `scopes`, the closest first.
    pub(crate) fn mode_of_track(&self, scopes: &[Scope]) -> Mode {
        self.music_in(scopes).mode.unwrap_or_default()
    }

    /// What is set for a track in `scopes`, the closest first, by something closer than all
    /// music: that goes for whatever else is in the queue.
    pub(crate) fn for_track(&self, scopes: &[Scope]) -> MusicSettings {
        self.music_in(&close(scopes))
    }

    /// What is set for the comics in `scope` itself.
    pub fn comics(&self, scope: &Scope) -> ComicSettings {
        self.comics.get(scope).copied().unwrap_or_default()
    }

    /// Sets everything for the comics in `scope`.
    pub fn set_comics(&mut self, scope: Scope, settings: ComicSettings) {
        if settings == ComicSettings::default() {
            self.comics.remove(&scope);
        } else {
            self.comics.insert(scope, settings);
        }
    }

    /// What counts for comics in `scopes`, the closest first.
    pub(crate) fn comics_in(&self, scopes: &[Scope]) -> ComicSettings {
        let levels = scopes.iter().map(|scope| self.comics(scope));
        levels.fold(ComicSettings::default(), ComicSettings::or)
    }

    /// What counts for a comic in `scopes`, the closest first; and the direction it has if it
    /// does not say its own, which only something closer than all comics outranks.
    pub(crate) fn for_comic(&self, scopes: &[Scope]) -> (ComicSettings, Option<ReadingDirection>) {
        let counts = ComicSettings {
            direction: self.comics_in(&close(scopes)).direction,
            ..self.comics_in(scopes)
        };
        let all = self.comics(&Scope::Kind(ContentKind::Comic));
        (counts, all.direction)
    }

    /// What is set for `scope` itself.
    pub fn games(&self, scope: &Scope) -> GameSettings {
        self.games.get(scope).cloned().unwrap_or_default()
    }

    /// Sets everything for `scope`.
    pub fn set_games(&mut self, scope: Scope, settings: GameSettings) {
        if settings == GameSettings::default() {
            self.games.remove(&scope);
        } else {
            self.games.insert(scope, settings);
        }
    }

    /// Everything chosen on any level that has to be installed.
    pub fn chosen(&self) -> Vec<Installed> {
        let cores = self.games.values().filter_map(|settings| {
            let core = settings.core.clone();
            core.map(Installed::Core)
        });
        let shaders = self.games.values().filter_map(|settings| {
            let Some(Shader::Preset(path)) = &settings.shader else {
                return None;
            };
            Some(Installed::Shader(path.clone()))
        });
        cores.chain(shaders).collect()
    }

    /// Has the emulator with this id play nothing any more.
    pub fn forget_emulator(&mut self, id: &str) {
        self.games.retain(|_, settings| {
            settings.emulator.take_if(|emulator| emulator == id);
            *settings != GameSettings::default()
        });
    }

    /// What counts in `scopes`, the closest first. Where what a level has chosen is not
    /// `usable`, the next one is asked; those are returned as well.
    pub(crate) fn games_in(
        &self,
        scopes: &[Scope],
        usable: impl Fn(&Installed) -> bool,
    ) -> (GameSettings, Vec<Installed>) {
        let mut counts = GameSettings::default();
        let mut gone = Vec::new();
        for scope in scopes {
            let mut level = self.games(scope);
            // Only what would count is of interest.
            let core = level.core.take_if(|_| counts.core.is_none());
            level.core = core.filter(|core| {
                let core = Installed::Core(core.clone());
                let is_usable = usable(&core);
                if !is_usable {
                    gone.push(core);
                }
                is_usable
            });
            let shader = level.shader.take_if(|_| counts.shader.is_none());
            level.shader = shader.filter(|shader| {
                let Shader::Preset(path) = shader else {
                    return true;
                };
                let shader = Installed::Shader(path.clone());
                let is_usable = usable(&shader);
                if !is_usable {
                    gone.push(shader);
                }
                is_usable
            });
            counts = counts.or(&level);
        }
        (counts, gone)
    }

    /// What counts for `game`, and what of that is chosen but not `usable`.
    pub fn for_game(
        &self,
        game: &LibraryItem,
        usable: impl Fn(&Installed) -> bool,
    ) -> (GameSettings, Vec<Installed>) {
        // Consoles keep their names.
        self.games_in(&scopes_of(game, &Names::default()), usable)
    }
}

/// Those of `scopes` that are not for everything of a type.
fn close(scopes: &[Scope]) -> Vec<Scope> {
    let is_close = |scope: &&Scope| !matches!(scope, Scope::Kind(_));
    scopes.iter().filter(is_close).cloned().collect()
}

/// Every scope `item` is in, the closest first. Its collections may be called something else
/// by `names`.
pub(crate) fn scopes_of(item: &LibraryItem, names: &Names) -> Vec<Scope> {
    // The last is the closest: an album rather than an artist.
    let groups = Group::of(item).into_iter().rev();
    // A track is played the same from everywhere.
    let groups = groups.filter(|group| !group.is_list());
    let groups = groups.map(|group| Scope::Group(names.origins(&group).swap_remove(0)));
    let scopes = std::iter::once(Scope::Item(item.id)).chain(groups);
    scopes.chain([Scope::Kind(item.kind())]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::ItemDetails;

    fn game(system: &str, name: &str) -> LibraryItem {
        let details = ItemDetails::Game {
            system: system.into(),
            region: None,
        };
        LibraryItem::new(name, format!("/{system}/{name}"), None, details)
    }

    fn core(name: &str) -> GameSettings {
        GameSettings {
            core: Some(name.into()),
            ..GameSettings::default()
        }
    }

    #[test]
    fn a_filter_has_a_game_be_as_wide_as_on_a_television() {
        let on = |shader, aspect, system| {
            let settings = GameSettings {
                shader,
                aspect,
                ..GameSettings::default()
            };
            settings.aspect_on(system)
        };
        let crt = Some(Shader::Filter(Filter::Crt));
        assert_eq!(on(None, None, System::Nes), Aspect::Core);
        assert_eq!(on(crt.clone(), None, System::Nes), Aspect::Standard);
        assert_eq!(on(crt.clone(), None, System::GameBoy), Aspect::Core);
        assert_eq!(
            on(crt, Some(Aspect::SquarePixels), System::Nes),
            Aspect::SquarePixels
        );
        let preset = Some(Shader::Preset("crt.slangp".into()));
        assert_eq!(on(preset, None, System::Nes), Aspect::Core);
    }

    #[test]
    fn the_closest_level_counts_for_each_setting() {
        let zelda = game("SNES", "Zelda");
        let all = GameSettings {
            aspect: Some(Aspect::Standard),
            smooth: Some(true),
            rewind: Some(true),
            ..GameSettings::default()
        };
        let console = GameSettings {
            smooth: Some(false),
            aspect: Some(Aspect::Core),
            ..core("snes9x")
        };
        let own = GameSettings {
            aspect: Some(Aspect::Wide),
            ..GameSettings::default()
        };
        let snes = Scope::Group(Group::System("SNES".into()));
        let players = Players::new(
            [
                (Scope::Item(zelda.id), own),
                (Scope::Kind(ContentKind::Game), all.clone()),
                (snes, console),
            ],
            [],
            [],
            [],
        );
        let counts = |game| players.for_game(&game, |_| true).0;
        let expected = GameSettings {
            aspect: Some(Aspect::Wide),
            smooth: Some(false),
            rewind: Some(true),
            ..core("snes9x")
        };
        assert_eq!(counts(zelda), expected);
        assert_eq!(counts(game("SNES", "Mario")).aspect, Some(Aspect::Core));
        assert_eq!(counts(game("NES", "Mario")), all);
        let nothing = Players::default().for_game(&game("NES", "Mario"), |_| true);
        assert_eq!(nothing, (GameSettings::default(), vec![]));
    }

    #[test]
    fn what_is_gone_gives_way_to_the_next_level() {
        let zelda = game("SNES", "Zelda");
        let snes = Scope::Group(Group::System("SNES".into()));
        let own = GameSettings {
            shader: Some(Shader::Preset("crt.slangp".into())),
            ..core("bsnes")
        };
        let all = GameSettings {
            shader: Some(Shader::Filter(Filter::Off)),
            ..GameSettings::default()
        };
        let players = Players::new(
            [
                (Scope::Item(zelda.id), own),
                (snes, core("snes9x")),
                (Scope::Kind(ContentKind::Game), all),
            ],
            [],
            [],
            [],
        );
        let installed = Installed::Core("snes9x".into());
        let (counts, gone) = players.for_game(&zelda, |chosen| *chosen == installed);
        assert_eq!(counts.core.as_deref(), Some("snes9x"));
        assert_eq!(counts.shader, Some(Shader::Filter(Filter::Off)));
        let shader = Installed::Shader("crt.slangp".into());
        assert_eq!(gone, [Installed::Core("bsnes".into()), shader]);
    }

    #[test]
    fn the_direction_of_all_comics_is_for_those_that_do_not_say_theirs() {
        use ReadingDirection::{RightToLeft, Strip};
        let direction = |direction| ComicSettings {
            direction: Some(direction),
            ..ComicSettings::default()
        };
        let all = Scope::Kind(ContentKind::Comic);
        let series = Scope::Group(Group::Series("S".into()));
        let item = Scope::Item(ItemId::new(1));
        let all_comics = ComicSettings {
            crop: Some(true),
            ..direction(RightToLeft)
        };
        let mut players = Players::new([], [(all.clone(), all_comics)], [], []);
        let scopes = [item, series.clone(), all];
        let (counts, usual) = players.for_comic(&scopes);
        assert_eq!((counts.direction, counts.crop), (None, Some(true)));
        assert_eq!(usual, Some(RightToLeft));
        assert_eq!(players.comics_in(&scopes).direction, Some(RightToLeft));

        players.set_comics(series.clone(), direction(Strip));
        assert_eq!(players.for_comic(&scopes).0.direction, Some(Strip));
        players.set_comics(series, ComicSettings::default());
        assert_eq!(players.for_comic(&scopes).0.direction, None);
    }

    #[test]
    fn settings_put_back_to_not_set_are_forgotten() {
        let mut players = Players::default();
        let scope = Scope::Kind(ContentKind::Game);
        players.set_games(scope.clone(), core("x"));
        assert_ne!(players, Players::default());
        players.set_games(scope, GameSettings::default());
        assert_eq!(players, Players::default());
    }

    #[test]
    fn a_track_is_told_only_what_is_not_for_all_music() {
        let details = ItemDetails::Music {
            artist: Some("Q".into()),
            album_artist: None,
            album: Some("L".into()),
            disc: None,
            track: None,
        };
        let track = LibraryItem::new("t", "/m/t", None, details);
        let scopes = scopes_of(&track, &Names::default());
        let gain = |gain| MusicSettings {
            replay_gain: Some(gain),
            ..MusicSettings::default()
        };
        let mut players = Players::default();
        players.set_music(Scope::Kind(ContentKind::Music), gain(ReplayGain::Album));
        assert_eq!(players.for_track(&scopes), MusicSettings::default());
        assert_eq!(players.music_in(&scopes), gain(ReplayGain::Album));
        // An artist, an album, and the track itself.
        for (scope, set) in scopes
            .iter()
            .rev()
            .skip(1)
            .zip([ReplayGain::Off, ReplayGain::Track])
        {
            players.set_music(scope.clone(), gain(set));
            assert_eq!(players.for_track(&scopes), gain(set));
        }
        let quiet = MusicSettings {
            volume: Some(50),
            ..MusicSettings::default()
        };
        players.set_music(Scope::Item(track.id), quiet.clone());
        let expected = MusicSettings {
            volume: Some(50),
            ..gain(ReplayGain::Track)
        };
        assert_eq!(players.for_track(&scopes), expected);
        players.set_music(Scope::Item(track.id), MusicSettings::default());
        assert_eq!(players.for_track(&scopes), gain(ReplayGain::Track));
    }

    #[test]
    fn languages_are_known_by_every_code_files_have() {
        let texts = &crate::language::Language::default().texts().watching;
        let names = language_names(texts);
        let name = |code| names.iter().find(|(known, _)| *known == code).unwrap().1;
        for (codes, expected) in [
            (["vi", "vie"], "Vietnamese"),
            (["zh", "chi"], "Chinese"),
            (["de", "ger"], "German"),
            (["nl", "nld"], "Dutch"),
        ] {
            assert_eq!(codes.map(name), [expected; 2]);
        }
    }
}
