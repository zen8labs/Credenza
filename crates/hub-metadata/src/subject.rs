//! What to look up: the things a library's files are about.

use std::collections::BTreeMap;

use hub_core::{ItemDetails, ItemId, Library, LibraryItem, Match, Matches, Service};

/// Something a service can be asked about.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Subject {
    /// What there is to know about a game besides its artwork. It comes from
    /// another place, without the tight limit artwork has, so it is a subject of
    /// its own, and the first in order.
    GameFacts {
        system: String,
        file: String,
        title: String,
    },
    /// The artwork of a game, by console and file name (without extension).
    Game {
        system: String,
        file: String,
        title: String,
    },
    /// What people think of a game, which again comes from another place.
    GameRating { title: String, year: Option<u32> },
    /// An album.
    Album { artist: String, title: String },
    /// A TV show.
    Show { name: String },
    /// A movie.
    Movie { title: String, year: Option<u32> },
    /// A comic series, with the year of its earliest issue in the library.
    Series { name: String, year: Option<u32> },
}

impl Subject {
    /// Who to ask about it.
    pub fn service(&self) -> Service {
        match self {
            Subject::GameFacts { .. } | Subject::Game { .. } => Service::Libretro,
            Subject::GameRating { .. } => Service::Rawg,
            Subject::Album { .. } => Service::MusicBrainz,
            Subject::Show { .. } => Service::TvMaze,
            Subject::Movie { .. } => Service::Tmdb,
            Subject::Series { .. } => Service::ComicVine,
        }
    }

    /// The facts to look up about `item`, if it is a game that lacks some.
    fn facts_of(item: &LibraryItem) -> Option<Self> {
        let ItemDetails::Game { system, .. } = &item.details else {
            return None;
        };
        let known = &item.metadata;
        let complete = known.year.is_some() && known.genre.is_some() && known.developer.is_some();
        (!complete).then(|| Subject::GameFacts {
            system: system.clone(),
            file: file_stem(item),
            title: item.title.clone(),
        })
    }

    /// The rating to look up of `item`, if it is a game without one.
    fn rating_of(item: &LibraryItem) -> Option<Self> {
        let is_game = matches!(item.details, ItemDetails::Game { .. });
        (is_game && item.metadata.rating.is_none()).then(|| Subject::GameRating {
            title: item.title.clone(),
            year: item.metadata.year,
        })
    }

    /// What `item` is about, if it lacks something a service could supply.
    fn of(item: &LibraryItem) -> Option<Self> {
        let known = &item.metadata;
        let described = known.cover.is_some() && known.description.is_some();
        let about_series = known.cover.is_some() && known.series_description.is_some();
        match &item.details {
            ItemDetails::Game { system, .. } => {
                (known.cover.is_none() || known.background.is_none()).then(|| Subject::Game {
                    system: system.clone(),
                    file: file_stem(item),
                    title: item.title.clone(),
                })
            }
            ItemDetails::Music {
                artist,
                album_artist,
                album,
                ..
            } => {
                let artist = album_artist.as_ref().or(artist.as_ref())?.clone();
                let title = album.clone()?;
                let complete = known.cover.is_some()
                    && known.year.is_some()
                    && known.genre.is_some()
                    && known.series_rating.is_some();
                (!complete).then_some(Subject::Album { artist, title })
            }
            ItemDetails::Video {
                show: Some(name), ..
            } => {
                let complete = described
                    && about_series
                    && known.genre.is_some()
                    && known.series_rating.is_some();
                (!complete).then(|| Subject::Show { name: name.clone() })
            }
            ItemDetails::Video { show: None, .. } => {
                let complete = described
                    && known.genre.is_some()
                    && known.year.is_some()
                    && known.background.is_some()
                    && known.rating.is_some();
                (!complete).then(|| Subject::Movie {
                    title: item.title.clone(),
                    year: known.year,
                })
            }
            // Of what the user has photos of, nobody else is to know.
            ItemDetails::Photo { .. } => None,
            ItemDetails::Comic { series, .. } => {
                let name = series.clone()?;
                (!described && !about_series).then_some(Subject::Series { name, year: None })
            }
        }
    }
}

fn file_stem(item: &LibraryItem) -> String {
    let stem = item.source.file_stem().unwrap_or_default();
    stem.to_string_lossy().into_owned()
}

/// Something to ask a service about.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Lookup {
    pub subject: Subject,
    /// The id of the entry it is, if the user said so.
    pub entry: Option<String>,
    /// The items it is for.
    pub items: Vec<ItemId>,
}

impl Lookup {
    /// Identifies the answer.
    pub fn key(&self) -> String {
        match &self.entry {
            Some(entry) => format!("{:?} = {entry}", self.subject),
            None => format!("{:?}", self.subject),
        }
    }
}

/// What there is to ask about the things in `library` that lack something, going by the
/// `matches` the user chose.
pub fn lookups(library: &Library, matches: &Matches) -> Vec<Lookup> {
    // With the year of the earliest item.
    type About = (Vec<ItemId>, Option<u32>);
    let mut found: BTreeMap<(Subject, Option<String>), About> = BTreeMap::new();
    for item in library.items() {
        let wanted = [
            Subject::facts_of(item),
            Subject::rating_of(item),
            Subject::of(item),
        ];
        for subject in wanted.into_iter().flatten() {
            let entry = match matches.for_item(item, subject.service()) {
                Some(Match::Nothing) => continue,
                Some(Match::Entry(entry)) => Some(entry.id.clone()),
                None => None,
            };
            let (items, earliest) = found.entry((subject, entry)).or_default();
            items.push(item.id);
            let year = item.metadata.year;
            *earliest = [*earliest, year].into_iter().flatten().min();
        }
    }
    let lookups = found.into_iter();
    let lookups = lookups.map(|((mut subject, entry), (items, earliest))| {
        if let Subject::Series { year, .. } = &mut subject {
            *year = earliest;
        }
        Lookup {
            subject,
            entry,
            items,
        }
    });
    lookups.collect()
}
