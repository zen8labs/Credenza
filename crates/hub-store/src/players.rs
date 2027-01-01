//! How players are set up.

mod named;

use std::collections::BTreeMap;

use hub_core::{
    Aspect, Assigned, ComicSettings, ContentKind, Filter, GameSettings, KeptItem, Mode,
    MusicSettings, PageBackground, PageFit, Players, ReadingDirection, ReplayGain, Scope, Shader,
    VideoSettings, VideoShape, can_be_assigned,
};
use hub_traits::{Control, Key};
use rusqlite::Transaction;

use crate::items::keep_item;
use crate::settings::NotText;
use crate::stored::StoredScope;
use crate::{Store, StoreError};

pub use named::PlayerSetting;

impl Store {
    /// How players are set up. What cannot be understood counts as not set.
    pub fn players(&self) -> Result<Players, StoreError> {
        let rows = self.read(|connection| {
            let mut rows = connection.prepare("SELECT scope, name, value FROM player_setting")?;
            let rows = rows.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?;
            rows.collect::<Result<Vec<(String, String, String)>, _>>()
        })?;
        let mut games: BTreeMap<Scope, GameSettings> = BTreeMap::new();
        let mut comics: BTreeMap<Scope, ComicSettings> = BTreeMap::new();
        let mut music: BTreeMap<Scope, MusicSettings> = BTreeMap::new();
        let mut videos: BTreeMap<Scope, VideoSettings> = BTreeMap::new();
        let mut photo_mode = None;
        for (scope, name, value) in rows {
            let Some(of) = StoredScope::read(&scope) else {
                tracing::warn!(scope, "the settings of a player are for something unknown");
                continue;
            };
            // The scope of an item does not tell what it is, but no name is used for two.
            let known = if COMIC_NAMES.contains(&&*name) {
                set_comic(comics.entry(of).or_default(), &name, &value)
            } else if MUSIC_NAMES.contains(&&*name) {
                set_music(music.entry(of).or_default(), &name, &value)
            } else if VIDEO_NAMES.contains(&&*name) {
                set_video(videos.entry(of).or_default(), &name, &value)
            } else if name == PHOTO_MODE {
                photo_mode = value_in(&MODES, &value);
                photo_mode.map(|_| ())
            } else {
                set(games.entry(of).or_default(), &name, &value)
            };
            if known.is_none() {
                tracing::warn!(name, value, "a setting of a player cannot be understood");
            }
        }
        let mut players = Players::new(games, comics, music, videos);
        players.photo_mode = photo_mode;
        Ok(players)
    }

    /// Stores everything set for the comics in each of `scopes`, which is for `item` if that
    /// is given.
    pub fn set_comics(&self, scopes: &[Scope], item: Option<KeptItem>, settings: &ComicSettings) {
        self.set_player(scopes, item, comic_rows(settings));
    }

    /// The same for music.
    pub fn set_music(&self, scopes: &[Scope], item: Option<KeptItem>, settings: &MusicSettings) {
        self.set_player(scopes, item, music_rows(settings));
    }

    /// The same for videos.
    pub fn set_videos(&self, scopes: &[Scope], item: Option<KeptItem>, settings: &VideoSettings) {
        self.set_player(scopes, item, video_rows(settings));
    }

    /// Stores how much of the screen photos have.
    pub fn set_photo_mode(&self, mode: Option<Mode>) {
        let scope = Scope::Kind(ContentKind::Photo);
        self.set_player(&[scope], None, photo_rows(mode));
    }

    fn set_player(
        &self,
        scopes: &[Scope],
        item: Option<KeptItem>,
        rows: Vec<(&'static str, String)>,
    ) {
        let scopes: Vec<_> = scopes.iter().map(StoredScope::text).collect();
        self.change(move |transaction| {
            if let Some(item) = &item {
                keep_item(transaction, item)?;
            }
            scopes
                .iter()
                .try_for_each(|scope| write(transaction, scope, &rows))
        });
    }

    /// Stores everything set for `scope`, which is for `item` if that is given.
    pub fn set_games(
        &self,
        scope: &Scope,
        item: Option<KeptItem>,
        settings: &GameSettings,
    ) -> Result<(), NotText> {
        if let Some(Shader::Preset(path)) = &settings.shader
            && path.to_str().is_none()
        {
            return Err(NotText(path.clone()));
        }
        let scope = StoredScope::text(scope);
        let rows = rows(settings);
        self.change(move |transaction| {
            if let Some(item) = &item {
                keep_item(transaction, item)?;
            }
            write(transaction, &scope, &rows)
        });
        Ok(())
    }
}

fn write(
    transaction: &Transaction<'_>,
    scope: &str,
    rows: &[(&str, String)],
) -> rusqlite::Result<()> {
    transaction.execute("DELETE FROM player_setting WHERE scope = ?1", [scope])?;
    for (name, value) in rows {
        transaction.execute(
            "INSERT INTO player_setting (scope, name, value) VALUES (?1, ?2, ?3)",
            (scope, name, value),
        )?;
    }
    Ok(())
}

const EMULATOR: &str = "emulator";
/// What is pressed for each place, as `south:east` for all of them.
const BUTTONS: &str = "buttons";
const KEYS: &str = "keys";
const CORE: &str = "core";
/// The path of a preset of RetroArch. Empty for no filter, before there was [`FILTER`].
const SHADER: &str = "shader";
/// One of [`FILTERS`]. Of this and the one before, only one is there.
const FILTER: &str = "filter";
const ASPECT: &str = "aspect";
const MODE: &str = "mode";
/// What it was called before, with one of [`PLACEMENTS`].
const PLACEMENT: &str = "placement";
const CARD: &str = "card";
const INTEGER_SCALE: &str = "integer-scale";
const SMOOTH: &str = "smooth";
const RESUME: &str = "resume";
const REWIND: &str = "rewind";
const SCALE: &str = "scale";
const ANTIALIASING: &str = "antialiasing";
const WIDESCREEN: &str = "widescreen";
const FAST_FORWARD: &str = "fast-forward";
const RUN_AHEAD: &str = "run-ahead";

const DIRECTION: &str = "direction";
const TWO_PAGES: &str = "two-pages";
const COVER_ALONE: &str = "cover-alone";
const FIT: &str = "fit";
const SPLIT_WIDE: &str = "split-wide";
const CROP: &str = "crop";
const BACKGROUND: &str = "background";
/// Not as for games, as names are told apart by themselves.
const COMIC_MODE: &str = "comic-mode";
const PHOTO_MODE: &str = "photo-mode";
const MUSIC_MODE: &str = "music-mode";
const VIDEO_MODE: &str = "video-mode";
const VIDEO_FILTER: &str = "video-filter";

const REPLAY_GAIN: &str = "replay-gain";
const GAPLESS: &str = "gapless";
const VOLUME: &str = "volume";
const UNSHUFFLED: &str = "unshuffled";
/// Not the one for games.
const RESUME_TRACK: &str = "resume-track";

const AUDIO_LANGUAGE: &str = "audio-language";
const SUBTITLE_LANGUAGE: &str = "subtitle-language";
const SUBTITLES: &str = "subtitles";
const SUBTITLE_SIZE: &str = "subtitle-size";
const SHAPE: &str = "shape";
const FILL: &str = "fill";
const DEINTERLACE: &str = "deinterlace";
const RESUME_VIDEO: &str = "resume-video";
const HARDWARE_DECODING: &str = "hardware-decoding";
const PASSTHROUGH: &str = "passthrough";
const VIDEO_TRACK: &str = "video-track";
const AUDIO_TRACK: &str = "audio-track";
const SUBTITLE_TRACK: &str = "subtitle-track";
const AUDIO_DELAY: &str = "audio-delay";
const SUBTITLE_DELAY: &str = "subtitle-delay";

/// Those for videos.
const VIDEO_NAMES: [&str; 17] = [
    AUDIO_LANGUAGE,
    SUBTITLE_LANGUAGE,
    SUBTITLES,
    SUBTITLE_SIZE,
    SHAPE,
    FILL,
    DEINTERLACE,
    RESUME_VIDEO,
    HARDWARE_DECODING,
    PASSTHROUGH,
    VIDEO_TRACK,
    AUDIO_TRACK,
    SUBTITLE_TRACK,
    AUDIO_DELAY,
    SUBTITLE_DELAY,
    VIDEO_MODE,
    VIDEO_FILTER,
];

const SHAPES: [(VideoShape, &str); 4] = [
    (VideoShape::File, "file"),
    (VideoShape::Standard, "4:3"),
    (VideoShape::Wide, "16:9"),
    (VideoShape::Cinema, "2.35:1"),
];

/// Those for music.
const MUSIC_NAMES: [&str; 6] = [
    REPLAY_GAIN,
    GAPLESS,
    VOLUME,
    UNSHUFFLED,
    RESUME_TRACK,
    MUSIC_MODE,
];

/// Those for comics; the rest are for games.
const COMIC_NAMES: [&str; 8] = [
    DIRECTION,
    TWO_PAGES,
    COVER_ALONE,
    FIT,
    SPLIT_WIDE,
    CROP,
    BACKGROUND,
    COMIC_MODE,
];

const DIRECTIONS: [(ReadingDirection, &str); 3] = [
    (ReadingDirection::LeftToRight, "ltr"),
    (ReadingDirection::RightToLeft, "rtl"),
    (ReadingDirection::Strip, "strip"),
];

const FITS: [(PageFit, &str); 2] = [(PageFit::Screen, "screen"), (PageFit::Width, "width")];

const BACKGROUNDS: [(PageBackground, &str); 3] = [
    (PageBackground::Black, "black"),
    (PageBackground::Gray, "gray"),
    (PageBackground::White, "white"),
];

const GAINS: [(ReplayGain, &str); 3] = [
    (ReplayGain::Off, "off"),
    (ReplayGain::Track, "track"),
    (ReplayGain::Album, "album"),
];

/// The name of `value` in `all`.
pub(crate) fn name_in<T: Copy + PartialEq>(all: &[(T, &str)], value: T) -> Option<String> {
    let found = all.iter().find(|(other, _)| *other == value);
    found.map(|(_, name)| name.to_string())
}

/// What is called `name` in `all`.
pub(crate) fn value_in<T: Copy>(all: &[(T, &str)], name: &str) -> Option<T> {
    let found = all.iter().find(|(_, other)| *other == name);
    found.map(|(value, _)| *value)
}

/// What is set for comics, by name.
fn comic_rows(settings: &ComicSettings) -> Vec<(&'static str, String)> {
    let ComicSettings {
        direction,
        two_pages,
        cover_alone,
        fit,
        split_wide,
        crop,
        background,
        mode,
    } = *settings;
    let direction = direction.and_then(|direction| name_in(&DIRECTIONS, direction));
    let background = background.and_then(|background| name_in(&BACKGROUNDS, background));
    let rows = [
        (DIRECTION, direction),
        (TWO_PAGES, two_pages.map(|on| on.to_string())),
        (COVER_ALONE, cover_alone.map(|on| on.to_string())),
        (FIT, fit.and_then(|fit| name_in(&FITS, fit))),
        (SPLIT_WIDE, split_wide.map(|on| on.to_string())),
        (CROP, crop.map(|on| on.to_string())),
        (BACKGROUND, background),
        (COMIC_MODE, mode.and_then(|mode| name_in(&MODES, mode))),
    ];
    let set = rows.into_iter();
    set.filter_map(|(name, value)| Some((name, value?)))
        .collect()
}

/// What is set for photos, by name.
fn photo_rows(mode: Option<Mode>) -> Vec<(&'static str, String)> {
    let mode = mode.and_then(|mode| name_in(&MODES, mode));
    mode.map(|mode| (PHOTO_MODE, mode)).into_iter().collect()
}

/// The same as [`set`] for comics.
fn set_comic(settings: &mut ComicSettings, name: &str, value: &str) -> Option<()> {
    let on = || value.parse().ok();
    match name {
        DIRECTION => settings.direction = Some(value_in(&DIRECTIONS, value)?),
        TWO_PAGES => settings.two_pages = Some(on()?),
        COVER_ALONE => settings.cover_alone = Some(on()?),
        FIT => settings.fit = Some(value_in(&FITS, value)?),
        SPLIT_WIDE => settings.split_wide = Some(on()?),
        CROP => settings.crop = Some(on()?),
        BACKGROUND => settings.background = Some(value_in(&BACKGROUNDS, value)?),
        COMIC_MODE => settings.mode = Some(value_in(&MODES, value)?),
        _ => return None,
    }
    Some(())
}

/// What is set for music, by name.
fn music_rows(settings: &MusicSettings) -> Vec<(&'static str, String)> {
    let MusicSettings {
        replay_gain,
        gapless,
        volume,
        unshuffled,
        resume,
        mode,
    } = settings;
    let rows = [
        (
            REPLAY_GAIN,
            replay_gain.and_then(|gain| name_in(&GAINS, gain)),
        ),
        (GAPLESS, gapless.map(|on| on.to_string())),
        (VOLUME, volume.map(|percent| percent.to_string())),
        (UNSHUFFLED, unshuffled.map(|on| on.to_string())),
        (RESUME_TRACK, resume.map(|on| on.to_string())),
        (MUSIC_MODE, mode.and_then(|mode| name_in(&MODES, mode))),
    ];
    let set = rows.into_iter();
    set.filter_map(|(name, value)| Some((name, value?)))
        .collect()
}

/// The same as [`set`] for music.
fn set_music(settings: &mut MusicSettings, name: &str, value: &str) -> Option<()> {
    let on = || value.parse().ok();
    match name {
        REPLAY_GAIN => settings.replay_gain = Some(value_in(&GAINS, value)?),
        GAPLESS => settings.gapless = Some(on()?),
        VOLUME => settings.volume = Some(value.parse().ok()?),
        UNSHUFFLED => settings.unshuffled = Some(on()?),
        RESUME_TRACK => settings.resume = Some(on()?),
        MUSIC_MODE => settings.mode = Some(value_in(&MODES, value)?),
        _ => return None,
    }
    Some(())
}

/// What is set for videos, by name.
fn video_rows(settings: &VideoSettings) -> Vec<(&'static str, String)> {
    let VideoSettings {
        audio_language,
        subtitle_language,
        subtitles,
        subtitle_size,
        shape,
        fill,
        deinterlace,
        resume,
        hardware_decoding,
        passthrough,
        video_track,
        audio_track,
        subtitle_track,
        audio_delay,
        subtitle_delay,
        mode,
        filter,
    } = settings;
    let switch = |on: &Option<bool>| on.map(|on| on.to_string());
    let rows = [
        (AUDIO_LANGUAGE, audio_language.clone()),
        (SUBTITLE_LANGUAGE, subtitle_language.clone()),
        (SUBTITLES, switch(subtitles)),
        (SUBTITLE_SIZE, subtitle_size.map(|size| size.to_string())),
        (SHAPE, shape.and_then(|shape| name_in(&SHAPES, shape))),
        (FILL, switch(fill)),
        (DEINTERLACE, switch(deinterlace)),
        (RESUME_VIDEO, switch(resume)),
        (HARDWARE_DECODING, switch(hardware_decoding)),
        (PASSTHROUGH, switch(passthrough)),
        (VIDEO_TRACK, video_track.map(|track| track.to_string())),
        (AUDIO_TRACK, audio_track.map(|track| track.to_string())),
        (
            SUBTITLE_TRACK,
            subtitle_track.map(|track| track.to_string()),
        ),
        (AUDIO_DELAY, audio_delay.map(|delay| delay.to_string())),
        (
            SUBTITLE_DELAY,
            subtitle_delay.map(|delay| delay.to_string()),
        ),
        (VIDEO_MODE, mode.and_then(|mode| name_in(&MODES, mode))),
        (
            VIDEO_FILTER,
            filter.and_then(|filter| name_in(&FILTERS, filter)),
        ),
    ];
    let set = rows.into_iter();
    set.filter_map(|(name, value)| Some((name, value?)))
        .collect()
}

/// The same as [`set`] for videos.
fn set_video(settings: &mut VideoSettings, name: &str, value: &str) -> Option<()> {
    let on = || value.parse().ok();
    match name {
        AUDIO_LANGUAGE => settings.audio_language = Some(value.into()),
        SUBTITLE_LANGUAGE => settings.subtitle_language = Some(value.into()),
        SUBTITLES => settings.subtitles = Some(on()?),
        SUBTITLE_SIZE => settings.subtitle_size = Some(value.parse().ok()?),
        SHAPE => settings.shape = Some(value_in(&SHAPES, value)?),
        FILL => settings.fill = Some(on()?),
        DEINTERLACE => settings.deinterlace = Some(on()?),
        RESUME_VIDEO => settings.resume = Some(on()?),
        HARDWARE_DECODING => settings.hardware_decoding = Some(on()?),
        PASSTHROUGH => settings.passthrough = Some(on()?),
        VIDEO_TRACK => settings.video_track = Some(value.parse().ok()?),
        AUDIO_TRACK => settings.audio_track = Some(value.parse().ok()?),
        SUBTITLE_TRACK => settings.subtitle_track = Some(value.parse().ok()?),
        AUDIO_DELAY => settings.audio_delay = Some(value.parse().ok()?),
        SUBTITLE_DELAY => settings.subtitle_delay = Some(value.parse().ok()?),
        VIDEO_MODE => settings.mode = Some(value_in(&MODES, value)?),
        VIDEO_FILTER => settings.filter = Some(value_in(&FILTERS, value)?),
        _ => return None,
    }
    Some(())
}

const MODES: [(Mode, &str); 2] = [
    (Mode::Fullscreen, "fullscreen"),
    (Mode::Decorated, "decorated"),
];

const FILTERS: [(Filter, &str); 5] = [
    (Filter::Off, "off"),
    (Filter::Crt, "crt"),
    (Filter::CurvedCrt, "curved-crt"),
    (Filter::Lcd, "lcd"),
    (Filter::Sharp, "sharp"),
];

const PLACEMENTS: [(Mode, &str); 3] = [
    (Mode::Fullscreen, "whole"),
    (Mode::Decorated, "center"),
    (Mode::Decorated, "left"),
];

const ASPECTS: [(Aspect, &str); 5] = [
    (Aspect::Core, "core"),
    (Aspect::Standard, "4:3"),
    (Aspect::Wide, "16:9"),
    (Aspect::SquarePixels, "square-pixels"),
    (Aspect::Stretched, "stretched"),
];

/// What is set, by name.
fn rows(settings: &GameSettings) -> Vec<(&'static str, String)> {
    let GameSettings {
        emulator,
        buttons,
        keys,
        core,
        shader,
        aspect,
        mode,
        card,
        integer_scale,
        smooth,
        scale,
        antialiasing,
        widescreen,
        resume,
        rewind,
        fast_forward,
        run_ahead,
    } = settings;
    let (filter, shader) = match shader {
        Some(Shader::Filter(filter)) => (name_in(&FILTERS, *filter), None),
        Some(Shader::Preset(path)) => (None, Some(path.to_string_lossy().into())),
        None => (None, None),
    };
    let aspect = aspect.and_then(|aspect| name_in(&ASPECTS, aspect));
    let rows = [
        (EMULATOR, emulator.clone()),
        (
            BUTTONS,
            buttons.as_ref().map(|all| assigned(all, control_name)),
        ),
        (KEYS, keys.as_ref().map(|all| assigned(all, key_name))),
        (CORE, core.clone()),
        (SHADER, shader),
        (FILTER, filter),
        (ASPECT, aspect),
        (MODE, mode.and_then(|mode| name_in(&MODES, mode))),
        (CARD, card.clone()),
        (INTEGER_SCALE, integer_scale.map(|on| on.to_string())),
        (SMOOTH, smooth.map(|on| on.to_string())),
        (SCALE, scale.map(|times| times.to_string())),
        (ANTIALIASING, antialiasing.map(|all| all.to_string())),
        (WIDESCREEN, widescreen.map(|on| on.to_string())),
        (RESUME, resume.map(|on| on.to_string())),
        (REWIND, rewind.map(|on| on.to_string())),
        (FAST_FORWARD, fast_forward.map(|times| times.to_string())),
        (RUN_AHEAD, run_ahead.map(|frames| frames.to_string())),
    ];
    let set = rows.into_iter();
    set.filter_map(|(name, value)| Some((name, value?)))
        .collect()
}

/// Sets what `name` stands for, or returns `None` if there is no such thing.
fn set(settings: &mut GameSettings, name: &str, value: &str) -> Option<()> {
    let on = || value.parse().ok();
    match name {
        EMULATOR => settings.emulator = Some(value.into()),
        BUTTONS => settings.buttons = Some(assigned_in(value, control_named)?),
        KEYS => settings.keys = Some(assigned_in(value, key_named)?),
        CORE => settings.core = Some(value.into()),
        SHADER if value.is_empty() => settings.shader = Some(Shader::Filter(Filter::Off)),
        SHADER => settings.shader = Some(Shader::Preset(value.into())),
        FILTER => settings.shader = Some(Shader::Filter(value_in(&FILTERS, value)?)),
        ASPECT => settings.aspect = Some(value_in(&ASPECTS, value)?),
        MODE => settings.mode = Some(value_in(&MODES, value)?),
        PLACEMENT => settings.mode = Some(value_in(&PLACEMENTS, value)?),
        CARD => settings.card = Some(value.into()),
        INTEGER_SCALE => settings.integer_scale = Some(on()?),
        SMOOTH => settings.smooth = Some(on()?),
        RESUME => settings.resume = Some(on()?),
        REWIND => settings.rewind = Some(on()?),
        SCALE => settings.scale = Some(value.parse().ok()?),
        ANTIALIASING => settings.antialiasing = Some(value.parse().ok()?),
        WIDESCREEN => settings.widescreen = Some(on()?),
        FAST_FORWARD => settings.fast_forward = Some(value.parse().ok()?),
        RUN_AHEAD => settings.run_ahead = Some(value.parse().ok()?),
        _ => return None,
    }
    Some(())
}

const CONTROLS: [(Control, &str); Control::ALL.len()] = [
    (Control::Up, "up"),
    (Control::Down, "down"),
    (Control::Left, "left"),
    (Control::Right, "right"),
    (Control::South, "south"),
    (Control::East, "east"),
    (Control::West, "west"),
    (Control::North, "north"),
    (Control::LeftShoulder, "left-shoulder"),
    (Control::RightShoulder, "right-shoulder"),
    (Control::LeftTrigger, "left-trigger"),
    (Control::RightTrigger, "right-trigger"),
    (Control::Start, "start"),
    (Control::Select, "select"),
    (Control::LeftStick, "left-stick"),
    (Control::RightStick, "right-stick"),
    (Control::LeftStickUp, "left-stick-up"),
    (Control::LeftStickDown, "left-stick-down"),
    (Control::LeftStickLeft, "left-stick-left"),
    (Control::LeftStickRight, "left-stick-right"),
    (Control::RightStickUp, "right-stick-up"),
    (Control::RightStickDown, "right-stick-down"),
    (Control::RightStickLeft, "right-stick-left"),
    (Control::RightStickRight, "right-stick-right"),
];

/// The keys that do not write anything.
const NAMED_KEYS: [(Key, &str); 18] = [
    (Key::Up, "up"),
    (Key::Down, "down"),
    (Key::Left, "left"),
    (Key::Right, "right"),
    (Key::Enter, "enter"),
    (Key::PageUp, "page-up"),
    (Key::PageDown, "page-down"),
    (Key::Home, "home"),
    (Key::End, "end"),
    (Key::Insert, "insert"),
    (Key::Delete, "delete"),
    (Key::Backspace, "backspace"),
    (Key::Tab, "tab"),
    (Key::Space, "space"),
    (Key::Shift, "shift"),
    (Key::RightShift, "right-shift"),
    (Key::Ctrl, "ctrl"),
    (Key::RightCtrl, "right-ctrl"),
];

fn control_name(control: Control) -> String {
    name_in(&CONTROLS, control).unwrap_or_default()
}

fn control_named(name: &str) -> Option<Control> {
    value_in(&CONTROLS, name)
}

/// A key that writes something is called that.
fn key_name(key: Key) -> String {
    match key {
        Key::Char(char) => char.into(),
        _ => name_in(&NAMED_KEYS, key).unwrap_or_default(),
    }
}

fn key_named(name: &str) -> Option<Key> {
    let mut chars = name.chars();
    let key = match (chars.next(), chars.next()) {
        (Some(char), None) => Key::Char(char),
        _ => value_in(&NAMED_KEYS, name)?,
    };
    can_be_assigned(key).then_some(key)
}

/// What is pressed for each place. No name has a space in it.
fn assigned<T: Copy + PartialEq>(all: &Assigned<T>, name: fn(T) -> String) -> String {
    let pairs = all.iter();
    let pairs = pairs.map(|(place, pressed)| format!("{}:{}", control_name(place), name(pressed)));
    pairs.collect::<Vec<_>>().join(" ")
}

fn assigned_in<T: Copy + PartialEq>(
    text: &str,
    named: fn(&str) -> Option<T>,
) -> Option<Assigned<T>> {
    Assigned::from_each(|place| {
        let mut pairs = text.split(' ').filter_map(|pair| pair.split_once(':'));
        let (_, pressed) = pairs.find(|(name, _)| control_named(name) == Some(place))?;
        named(pressed)
    })
}

#[cfg(test)]
mod tests {
    use hub_core::{Buttons, ContentKind, Group, ItemId, Keys, System};

    use super::*;

    #[test]
    fn a_place_on_the_screen_from_before_is_a_mode() {
        for (before, mode) in [
            ("whole", Mode::Fullscreen),
            ("center", Mode::Decorated),
            ("left", Mode::Decorated),
        ] {
            let mut settings = GameSettings::default();
            assert_eq!(set(&mut settings, "placement", before), Some(()));
            assert_eq!(settings.mode, Some(mode));
            assert_eq!(rows(&settings).len(), 1);
            assert_eq!(rows(&settings)[0].0, "mode");
        }
    }

    #[test]
    fn settings_of_every_level_are_read_again() {
        let store = Store::in_memory().unwrap();
        let everything = GameSettings {
            emulator: Some("1".into()),
            buttons: Some(Buttons::default().with(Control::South, Control::LeftStickUp)),
            keys: Some(
                Keys::usual(System::Nintendo64)
                    .with(Control::South, Key::Char(','))
                    .with(Control::Start, Key::Space),
            ),
            core: Some("snes9x".into()),
            shader: Some(Shader::Preset("crt/ü.slangp".into())),
            aspect: Some(Aspect::Wide),
            mode: Some(Mode::Decorated),
            card: Some("0000:01:00.0".into()),
            integer_scale: Some(false),
            smooth: Some(true),
            scale: Some(3),
            antialiasing: Some(4),
            widescreen: Some(true),
            resume: Some(true),
            rewind: Some(false),
            fast_forward: Some(6),
            run_ahead: Some(2),
        };
        let off = GameSettings {
            shader: Some(Shader::Filter(Filter::CurvedCrt)),
            ..GameSettings::default()
        };
        let id = ItemId::new(u64::MAX - 1);
        let item = KeptItem {
            id,
            kind: ContentKind::Game,
            path: "/a.sfc".into(),
            title: "A".into(),
        };
        let all = [
            (Scope::Kind(ContentKind::Game), off, None),
            (
                Scope::Group(Group::System("SNES".into())),
                everything.clone(),
                None,
            ),
            (Scope::Item(id), everything, Some(item)),
        ];
        let mut players = Players::default();
        for (scope, settings, item) in all {
            store.set_games(&scope, item, &settings).unwrap();
            players.set_games(scope, settings);
        }
        assert_eq!(store.players().unwrap(), players);

        let scope = Scope::Item(id);
        let nothing = GameSettings::default();
        store.set_games(&scope, None, &nothing).unwrap();
        players.set_games(scope, nothing);
        assert_eq!(store.players().unwrap(), players);
    }

    #[test]
    fn comics_are_apart_from_games() {
        let store = Store::in_memory().unwrap();
        let everything = ComicSettings {
            direction: Some(ReadingDirection::RightToLeft),
            two_pages: Some(true),
            cover_alone: Some(false),
            fit: Some(PageFit::Width),
            split_wide: Some(true),
            crop: Some(false),
            background: Some(PageBackground::Gray),
            mode: Some(Mode::Decorated),
        };
        let id = ItemId::new(7);
        let item = KeptItem {
            id,
            kind: ContentKind::Comic,
            path: "/a.cbz".into(),
            title: "A".into(),
        };
        let series = ["S", "T"].map(|name| Scope::Group(Group::Series(name.into())));
        store.set_comics(&series, None, &everything);
        store.set_comics(&[Scope::Item(id)], Some(item), &everything);
        let mut players = Players::default();
        for scope in series.iter().cloned().chain([Scope::Item(id)]) {
            players.set_comics(scope, everything);
        }
        assert_eq!(store.players().unwrap(), players);

        store.set_comics(&series[..1], None, &ComicSettings::default());
        players.set_comics(series[0].clone(), ComicSettings::default());
        assert_eq!(store.players().unwrap(), players);
    }

    #[test]
    fn music_is_apart_from_both() {
        let store = Store::in_memory().unwrap();
        let everything = MusicSettings {
            replay_gain: Some(ReplayGain::Track),
            gapless: Some(false),
            volume: Some(80),
            unshuffled: Some(true),
            resume: Some(true),
            mode: Some(Mode::Decorated),
        };
        let kind = Scope::Kind(ContentKind::Music);
        store.set_music(std::slice::from_ref(&kind), None, &everything);
        let mut players = Players::default();
        players.set_music(kind.clone(), everything);
        assert_eq!(store.players().unwrap(), players);
        let nothing = MusicSettings::default();
        store.set_music(&[kind], None, &nothing);
        assert_eq!(store.players().unwrap(), Players::default());
    }

    #[test]
    fn videos_are_apart_from_the_rest() {
        let store = Store::in_memory().unwrap();
        let everything = VideoSettings {
            audio_language: Some("ja".into()),
            subtitle_language: Some("vi".into()),
            subtitles: Some(true),
            subtitle_size: Some(125),
            shape: Some(VideoShape::Cinema),
            fill: Some(false),
            deinterlace: Some(true),
            resume: Some(false),
            hardware_decoding: Some(true),
            passthrough: Some(false),
            video_track: Some(4),
            audio_track: Some(2),
            subtitle_track: Some(3),
            audio_delay: Some(-100),
            subtitle_delay: Some(2500),
            mode: Some(Mode::Decorated),
            filter: Some(Filter::Crt),
        };
        let kind = Scope::Kind(ContentKind::Video);
        store.set_videos(std::slice::from_ref(&kind), None, &everything);
        let mut players = Players::default();
        players.set_videos(kind.clone(), everything);
        assert_eq!(store.players().unwrap(), players);
        let nothing = VideoSettings::default();
        store.set_videos(&[kind], None, &nothing);
        assert_eq!(store.players().unwrap(), Players::default());

        // No name is used for two types, or one would be taken for the other.
        let mut names = [&VIDEO_NAMES[..], &MUSIC_NAMES, &COMIC_NAMES].concat();
        names.extend([
            EMULATOR,
            CORE,
            SHADER,
            FILTER,
            ASPECT,
            CARD,
            INTEGER_SCALE,
            SMOOTH,
            RESUME,
            REWIND,
            SCALE,
            FAST_FORWARD,
            RUN_AHEAD,
        ]);
        let count = names.len();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), count);
    }

    #[test]
    fn what_a_newer_hub_wrote_is_left_out() {
        let store = Store::in_memory().unwrap();
        store.change(|transaction| {
            transaction.execute_batch(
                r#"INSERT INTO player_setting VALUES
                    ('{"kind":"game"}', 'smooth', 'true'),
                    ('{"kind":"game"}', 'aspect', '21:9'),
                    ('{"kind":"game"}', 'overlay', 'x'),
                    ('{"mood":"dark"}', 'smooth', 'true')"#,
            )
        });
        let games = store.players().unwrap();
        let expected = GameSettings {
            smooth: Some(true),
            ..GameSettings::default()
        };
        assert_eq!(games.games(&Scope::Kind(ContentKind::Game)), expected);
    }
}
