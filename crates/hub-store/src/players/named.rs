//! What is set about players, one by one and by name, for whoever has no interface for it
//! (ADR-0069). What only makes sense for a single item is left out, and so is what has to be
//! chosen by looking or by pressing something: cores, shaders and buttons.

use hub_core::{
    FAST_FORWARD as SPEEDS, Filter, LANGUAGES, MOST_RUN_AHEAD, SAMPLES, SCALES, subtitle_sizes,
};

use super::*;

/// What there is for all content of a type: what it is called, and what it is stored as.
type Names = &'static [(&'static str, &'static str)];

const GAMES: Names = &[
    (SCALE, SCALE),
    (ANTIALIASING, ANTIALIASING),
    (ASPECT, ASPECT),
    (MODE, MODE),
    (FILTER, FILTER),
    (CARD, CARD),
    (INTEGER_SCALE, INTEGER_SCALE),
    (SMOOTH, SMOOTH),
    (RESUME, RESUME),
    (REWIND, REWIND),
    (SPEED, SPEED),
    (RUN_AHEAD, RUN_AHEAD),
];
/// What there is for the games of a console besides.
const CONSOLE: Names = &[(EMULATOR, EMULATOR), (WIDESCREEN, WIDESCREEN)];
const VIDEOS: Names = &[
    (AUDIO_LANGUAGE, AUDIO_LANGUAGE),
    (SUBTITLE_LANGUAGE, SUBTITLE_LANGUAGE),
    (SUBTITLES, SUBTITLES),
    (SUBTITLE_SIZE, SUBTITLE_SIZE),
    (SHAPE, SHAPE),
    (FILL, FILL),
    (DEINTERLACE, DEINTERLACE),
    ("resume", RESUME_VIDEO),
    (HARDWARE_DECODING, HARDWARE_DECODING),
    (PASSTHROUGH, PASSTHROUGH),
    (MODE, VIDEO_MODE),
    (FILTER, VIDEO_FILTER),
];
const MUSIC: Names = &[
    (REPLAY_GAIN, REPLAY_GAIN),
    (GAPLESS, GAPLESS),
    (MODE, MUSIC_MODE),
];
const COMICS: Names = &[
    (DIRECTION, DIRECTION),
    (TWO_PAGES, TWO_PAGES),
    (COVER_ALONE, COVER_ALONE),
    (FIT, FIT),
    (SPLIT_WIDE, SPLIT_WIDE),
    (CROP, CROP),
    (BACKGROUND, BACKGROUND),
    (MODE, COMIC_MODE),
];

const PHOTOS: Names = &[(MODE, PHOTO_MODE)];

/// The name, and not the values.
const SPEED: &str = super::FAST_FORWARD;

/// How something about players is called. Only one that there is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PlayerSetting {
    name: &'static str,
    stored: &'static str,
    kind: ContentKind,
}

impl PlayerSetting {
    /// Those for all content of `kind`, or for that of one console.
    pub fn all(kind: ContentKind, of_console: bool) -> impl Iterator<Item = Self> {
        let names = match kind {
            ContentKind::Game => GAMES,
            ContentKind::Video => VIDEOS,
            ContentKind::Music => MUSIC,
            ContentKind::Comic => COMICS,
            ContentKind::Photo => PHOTOS,
        };
        let more = if of_console { CONSOLE } else { &[] };
        let names = names.iter().chain(more);
        names.map(move |&(name, stored)| Self { name, stored, kind })
    }

    /// Its name.
    pub fn name(self) -> &'static str {
        self.name
    }

    /// Whether it is the graphics card.
    pub fn is_card(self) -> bool {
        self.stored == CARD
    }

    /// Every value it can have; `None` for the id of an emulator or a graphics card, which can be any there is.
    pub fn values(self) -> Option<Vec<String>> {
        fn names<T>(all: &[(T, &str)]) -> Vec<String> {
            all.iter().map(|(_, name)| name.to_string()).collect()
        }
        fn numbers<T: ToString>(all: impl IntoIterator<Item = T>) -> Vec<String> {
            all.into_iter().map(|number| number.to_string()).collect()
        }
        Some(match self.stored {
            EMULATOR | CARD => return None,
            SCALE => numbers(SCALES),
            ANTIALIASING => numbers(SAMPLES),
            ASPECT => names(&ASPECTS),
            MODE | COMIC_MODE | MUSIC_MODE | VIDEO_MODE | PHOTO_MODE => names(&MODES),
            FILTER => names(&FILTERS),
            VIDEO_FILTER => {
                let mut filters = FILTERS.to_vec();
                filters.retain(|(filter, _)| Filter::PLAIN.contains(filter));
                names(&filters)
            }
            SPEED => numbers(SPEEDS),
            RUN_AHEAD => numbers(0..=MOST_RUN_AHEAD),
            AUDIO_LANGUAGE | SUBTITLE_LANGUAGE => numbers(LANGUAGES),
            SUBTITLE_SIZE => numbers(subtitle_sizes()),
            SHAPE => names(&SHAPES),
            REPLAY_GAIN => names(&GAINS),
            DIRECTION => names(&DIRECTIONS),
            FIT => names(&FITS),
            BACKGROUND => names(&BACKGROUNDS),
            _ => vec![ON.into(), OFF.into()],
        })
    }

    /// What it is set to for `scope`, if it is.
    pub fn of(self, players: &Players, scope: &Scope) -> Option<String> {
        let mut rows = self.rows(players, scope).into_iter();
        let (_, value) = rows.find(|(name, _)| *name == self.stored)?;
        Some(match value.as_str() {
            "true" => ON.into(),
            "false" => OFF.into(),
            _ => value,
        })
    }

    fn rows(self, players: &Players, scope: &Scope) -> Vec<(&'static str, String)> {
        match self.kind {
            ContentKind::Game => rows(&players.games(scope)),
            ContentKind::Video => video_rows(&players.videos(scope)),
            ContentKind::Music => music_rows(&players.music(scope)),
            ContentKind::Comic => comic_rows(&players.comics(scope)),
            ContentKind::Photo => photo_rows(players.photo_mode),
        }
    }

    /// Sets it to one of its values for `scope`, or to nothing, and stores that.
    pub fn set(
        self,
        store: &Store,
        players: &mut Players,
        scope: &Scope,
        value: Option<&str>,
    ) -> Result<(), NotText> {
        let mut rows = self.rows(players, scope);
        rows.retain(|(name, _)| *name != self.stored);
        if self.stored == FILTER && value.is_some() {
            // It takes the place of a preset.
            rows.retain(|(name, _)| *name != SHADER);
        }
        rows.extend(value.map(|value| {
            let value = match value {
                ON => "true",
                // Some have a choice of that name.
                OFF if ![REPLAY_GAIN, FILTER, VIDEO_FILTER].contains(&self.stored) => "false",
                value => value,
            };
            (self.stored, value.to_string())
        }));
        /// All of `rows` together.
        fn read<T: Default>(
            rows: &[(&str, String)],
            set: fn(&mut T, &str, &str) -> Option<()>,
        ) -> T {
            let mut settings = T::default();
            for (name, value) in rows {
                if set(&mut settings, name, value).is_none() {
                    tracing::warn!(name, value, "a setting of a player cannot be understood");
                }
            }
            settings
        }
        let scopes = std::slice::from_ref(scope);
        match self.kind {
            ContentKind::Game => {
                let settings = read(&rows, super::set);
                store.set_games(scope, None, &settings)?;
                players.set_games(scope.clone(), settings);
            }
            ContentKind::Video => {
                let settings = read(&rows, set_video);
                store.set_videos(scopes, None, &settings);
                players.set_videos(scope.clone(), settings);
            }
            ContentKind::Music => {
                let settings = read(&rows, set_music);
                store.set_music(scopes, None, &settings);
                players.set_music(scope.clone(), settings);
            }
            ContentKind::Comic => {
                let settings = read(&rows, set_comic);
                store.set_comics(scopes, None, &settings);
                players.set_comics(scope.clone(), settings);
            }
            ContentKind::Photo => {
                let mode = rows.first().and_then(|(_, mode)| value_in(&MODES, mode));
                store.set_photo_mode(mode);
                players.photo_mode = mode;
            }
        }
        Ok(())
    }
}

const ON: &str = "on";
const OFF: &str = "off";

#[cfg(test)]
mod tests {
    use hub_core::System;

    use super::*;

    #[test]
    fn every_value_of_everything_is_stored_and_read_again() {
        let store = Store::in_memory().unwrap();
        let mut players = Players::default();
        let scopes = ContentKind::ALL.map(|kind| (kind, Scope::Kind(kind), false));
        let console = Scope::all_of(System::PlayStation);
        for (kind, scope, of_console) in
            { scopes }
                .into_iter()
                .chain([(ContentKind::Game, console, true)])
        {
            for setting in PlayerSetting::all(kind, of_console) {
                assert_eq!(setting.of(&players, &scope), None, "{setting:?}");
                for value in setting.values().unwrap_or_else(|| vec!["pcsx2".into()]) {
                    let set = setting.set(&store, &mut players, &scope, Some(&value));
                    set.unwrap();
                    assert_eq!(setting.of(&players, &scope), Some(value), "{setting:?}");
                }
            }
        }
        // None got in the way of another.
        assert_eq!(store.players().unwrap(), players);
        let games = Scope::Kind(ContentKind::Game);
        let count = PlayerSetting::all(ContentKind::Game, false)
            .filter(|setting| setting.of(&players, &games).is_some());
        assert_eq!(count.count(), GAMES.len());

        let scale = PlayerSetting::all(ContentKind::Game, false).next().unwrap();
        scale.set(&store, &mut players, &games, None).unwrap();
        assert_eq!(scale.of(&players, &games), None);
        assert_eq!(store.players().unwrap(), players);
    }
}
