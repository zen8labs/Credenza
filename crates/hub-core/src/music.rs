//! Music: what the user chose for the background, and what that comes to on each tab; and what
//! the music-player plays (ADR-0014).

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::library::ContentKind;

/// The track that the music-player has.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct NowPlaying {
    /// What it is called.
    pub title: String,
    /// By whom it is. Empty if nobody knows.
    pub artist: String,
    /// Whether it is not paused.
    pub plays: bool,
    /// A picture of it.
    pub cover: Option<PathBuf>,
    /// How long it is.
    pub length: Option<Duration>,
    /// Where it was when somebody looked.
    pub place: Option<Place>,
}

impl NowPlaying {
    /// How much of it was played by `now`, from 0 to 1, if that is known.
    pub fn played(&self, now: Instant) -> Option<f32> {
        let length = self.length.filter(|length| !length.is_zero())?;
        let Place { at, since } = self.place?;
        let on = if self.plays {
            now.saturating_duration_since(since)
        } else {
            Duration::ZERO
        };
        Some((at + on).div_duration_f32(length).min(1.0))
    }
}

/// Where a track was at some time.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Place {
    /// How far into it.
    pub at: Duration,
    /// When that was.
    pub since: Instant,
}

/// What can be done about it while browsing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MusicAction {
    /// Showing the player.
    Open,
    /// Going to the track before, or to the start of this one.
    Previous,
    /// Pausing it, or going on.
    Toggle,
    /// Going to the next track.
    Next,
}

impl MusicAction {
    /// Every one of them, as they are on the screen from left to right.
    pub const ALL: [Self; 4] = [Self::Open, Self::Previous, Self::Toggle, Self::Next];
    /// The place of the one that is wanted most.
    pub(crate) const TOGGLE: usize = 2;
}

/// Where music goes that is added to what plays.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Adding {
    /// Right after the current track.
    Next,
    /// After everything else.
    Last,
}

/// What is chosen in one place.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub enum Music {
    /// What there is without a choice: for a type what is chosen for all of Hub, and for
    /// that the music of the theme.
    #[default]
    Default,
    /// None.
    Off,
    /// A file, or a folder of them.
    Own(PathBuf),
}

/// Where music can be chosen for. Not for the music tab, which is always silent: it is there
/// to choose other music.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MusicPlace {
    /// All of Hub.
    Everywhere,
    /// The games tab.
    Games,
    /// The video tab.
    Video,
    /// The comics tab.
    Comics,
    /// The photos tab.
    Photos,
}

impl MusicPlace {
    /// Every one of them.
    pub const ALL: [Self; 5] = [
        Self::Everywhere,
        Self::Games,
        Self::Video,
        Self::Comics,
        Self::Photos,
    ];

    /// The place for the tab of a content type, if it has music.
    pub fn of(kind: ContentKind) -> Option<Self> {
        match kind {
            ContentKind::Game => Some(Self::Games),
            ContentKind::Video => Some(Self::Video),
            ContentKind::Music => None,
            ContentKind::Comic => Some(Self::Comics),
            ContentKind::Photo => Some(Self::Photos),
        }
    }
}

/// The music chosen for each place.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct Soundtrack([Music; MusicPlace::ALL.len()]);

impl Soundtrack {
    /// What is chosen for `place`.
    pub fn of(&self, place: MusicPlace) -> &Music {
        &self.0[place as usize]
    }

    /// Chooses `music` for `place`.
    pub fn set(&mut self, place: MusicPlace, music: Music) {
        self.0[place as usize] = music;
    }

    /// The file or folder to play on the tab of a content type, or on another tab, where the
    /// theme that is showing has the music `theme`.
    pub fn on<'a>(&'a self, tab: Option<ContentKind>, theme: Option<&'a Path>) -> Option<&'a Path> {
        let place = match tab {
            Some(kind) => MusicPlace::of(kind)?,
            None => MusicPlace::Everywhere,
        };
        let own = match self.of(place) {
            Music::Default => self.of(MusicPlace::Everywhere),
            own => own,
        };
        match own {
            Music::Default => theme,
            Music::Off => None,
            Music::Own(path) => Some(path),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_track_goes_on_only_while_it_plays() {
        let since = Instant::now();
        let seconds = Duration::from_secs;
        let mut music = NowPlaying {
            plays: true,
            length: Some(seconds(100)),
            place: Some(Place {
                at: seconds(20),
                since,
            }),
            ..NowPlaying::default()
        };
        assert_eq!(music.played(since), Some(0.2));
        assert_eq!(music.played(since + seconds(30)), Some(0.5));
        assert_eq!(music.played(since + seconds(300)), Some(1.0));
        music.plays = false;
        assert_eq!(music.played(since + seconds(30)), Some(0.2));
        music.length = None;
        assert_eq!(music.played(since), None);
    }

    #[test]
    fn each_tab_plays_what_is_chosen_closest_to_it() {
        let own = |path: &str| Music::Own(path.into());
        // What is chosen for all of Hub and for games, and what is heard on the games tab,
        // the video tab and the home tab.
        let default = Music::Default;
        let cases = [
            ((default.clone(), default.clone()), [Some("t"); 3]),
            ((default.clone(), Music::Off), [None, Some("t"), Some("t")]),
            (
                (default.clone(), own("g")),
                [Some("g"), Some("t"), Some("t")],
            ),
            ((Music::Off, default.clone()), [None; 3]),
            ((Music::Off, Music::Off), [None; 3]),
            ((Music::Off, own("g")), [Some("g"), None, None]),
            ((own("a"), default), [Some("a"); 3]),
            ((own("a"), Music::Off), [None, Some("a"), Some("a")]),
            ((own("a"), own("g")), [Some("g"), Some("a"), Some("a")]),
        ];
        for ((everywhere, games), heard) in cases {
            let mut chosen = Soundtrack::default();
            chosen.set(MusicPlace::Everywhere, everywhere);
            chosen.set(MusicPlace::Games, games);
            let on = |tab| chosen.on(tab, Some(Path::new("t")));
            let tabs = [Some(ContentKind::Game), Some(ContentKind::Video), None];
            assert_eq!(
                tabs.map(on),
                heard.map(|path| path.map(Path::new)),
                "{chosen:?}"
            );
            assert_eq!(on(Some(ContentKind::Music)), None);
        }
        assert_eq!(Soundtrack::default().on(None, None), None);
    }
}
