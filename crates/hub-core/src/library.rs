//! The content library model: what the frontend browses (ADR-0007, ADR-0017).
//!
//! A [`Library`] is a flat list of [`LibraryItem`]s. What an item *is* — and the
//! metadata that only makes sense for that type — lives in [`ItemDetails`], so
//! its [`ContentKind`] is derived and can never disagree with the metadata.
//! Collections are not stored here: they are queries over the items (see
//! [`query`](crate::query)).
//!
//! This module is pure data. Building a library from disk is `hub-library`'s
//! job, and resolving an item to a launch plan belongs to
//! `hub-players`; every type is played by an external process (ADR-0014).

use crate::collections::{Lists, Playlist};
use crate::conditions::Status;
use crate::genres::Genre;
use crate::language::Texts;
use crate::progress::Progress;
use crate::query::{Group, Query};
use crate::taken::Taken;
use crate::time::TimeStyle;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

/// The type of a piece of content, which decides which player it is handed to.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub enum ContentKind {
    /// A game ROM — external RetroArch.
    Game,
    /// A video file — external mpv.
    Video,
    /// A music track — the first-party music-player.
    Music,
    /// A comic archive (CBZ) — the first-party comic-reader.
    Comic,
    /// A photo — the first-party photo-viewer.
    Photo,
}

impl ContentKind {
    /// Every kind, in the order the frontend presents them.
    pub const ALL: [ContentKind; 5] = [
        ContentKind::Game,
        ContentKind::Video,
        ContentKind::Music,
        ContentKind::Comic,
        ContentKind::Photo,
    ];

    /// What identifies it in an [`ItemId`]. Never changes, unlike what is on the screen.
    const fn key(self) -> &'static str {
        match self {
            ContentKind::Game => "Game",
            ContentKind::Video => "Video",
            ContentKind::Music => "Music",
            ContentKind::Comic => "Comic",
            ContentKind::Photo => "Photo",
        }
    }
}

/// A stable identifier for a library item.
///
/// Derived from the item's kind and path ([`ItemId::for_content`]), so it is
/// the same on every scan and state such as a resume point can be keyed by it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct ItemId(u64);

impl ItemId {
    /// Wraps a raw identifier.
    pub const fn new(raw: u64) -> Self {
        Self(raw)
    }

    /// The identifier of the content of `kind` at `path`.
    ///
    /// A 64-bit FNV-1a hash. It is spelled out here because the standard
    /// library's hasher is not guaranteed stable between Rust releases, and
    /// these ids are meant to outlive the process.
    pub fn for_content(kind: ContentKind, path: &Path) -> Self {
        const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
        const PRIME: u64 = 0x0000_0100_0000_01b3;
        let hash = kind
            .key()
            .bytes()
            .chain([0])
            .chain(path.as_os_str().as_encoded_bytes().iter().copied())
            .fold(OFFSET, |hash, byte| {
                (hash ^ u64::from(byte)).wrapping_mul(PRIME)
            });
        Self(hash)
    }

    /// The raw identifier, for logging or bookkeeping.
    pub const fn get(self) -> u64 {
        self.0
    }
}

/// An item that something is kept for, such as a mark, whether or not it is in the
/// library: a disk that is not mounted must not cost the user anything.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct KeptItem {
    /// The item. It follows from the kind and the path, so a file that is moved or
    /// renamed is another.
    pub id: ItemId,
    /// Its type. This and the rest tell a person what it is about.
    pub kind: ContentKind,
    /// Where it was.
    pub path: PathBuf,
    /// What it was called.
    pub title: String,
}

/// The metadata specific to an item's type.
///
/// Every field a scanner might not find is optional: an item with nothing but
/// a title is still browsable, it just joins no collection.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum ItemDetails {
    /// A game.
    Game {
        /// Display name of the console, e.g. `Super Nintendo`.
        system: String,
        /// Release region, e.g. `USA`.
        region: Option<String>,
    },
    /// A movie, or an episode when `show` is set.
    Video {
        /// The show an episode belongs to; `None` for a movie.
        show: Option<String>,
        /// Season number.
        season: Option<u32>,
        /// Episode number within the season.
        episode: Option<u32>,
    },
    /// A music track.
    Music {
        /// The performing artist of this track.
        artist: Option<String>,
        /// The artist the album is filed under, when it differs per track.
        album_artist: Option<String>,
        /// Album title.
        album: Option<String>,
        /// Disc number.
        disc: Option<u32>,
        /// Track number on the disc.
        track: Option<u32>,
    },
    /// A comic issue or volume.
    Comic {
        /// The series the issue belongs to.
        series: Option<String>,
        /// Issue number. Text, because `1.5` and `Annual 1` are real issues.
        number: Option<String>,
    },
    /// A photo, or a video from among photos, as phones leave them.
    Photo {
        /// The album it is in: the path of its folder, from the one with all photos. Two folders
        /// of the same name are two albums.
        album: Option<String>,
        /// When it was taken, as far as that is known.
        taken: Option<Taken>,
        /// Whether it is a video, which is played rather than looked at.
        is_clip: bool,
    },
}

/// What people think of something, as one source tells it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Rating {
    /// The average score in percent, as sources count to 5, to 10 or to 100.
    percent: u8,
    /// How many people that is the average of.
    pub votes: Option<u32>,
    /// Where it comes from; `None` when the user's own files do not say.
    pub source: Option<String>,
}

impl Rating {
    /// A score of `value` out of `max`. `None` for one that is not on that scale, or
    /// zero, which sources give what nobody has rated.
    pub fn new(value: f64, max: f64, votes: Option<u32>, source: Option<&str>) -> Option<Self> {
        let percent = (value / max * 100.0).round();
        // False for what is not a number, too.
        let rated = (1.0..=100.0).contains(&percent) && votes != Some(0);
        rated.then(|| Self {
            percent: percent as u8,
            votes,
            source: source.map(Into::into),
        })
    }

    /// The score in percent.
    pub fn percent(&self) -> u8 {
        self.percent
    }

    /// For the screen: `★ 8.4/10 · 1,234 ratings · TMDB`.
    pub fn label(&self, texts: &Texts) -> String {
        let score = format!("★ {}", (texts.score)(self.percent));
        let votes = self.votes.map(texts.ratings);
        join([Some(score), votes, self.source.clone()])
    }
}

/// Descriptive metadata and artwork: what every type of content can have, and
/// what may be missing for any of it.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct Metadata {
    /// Release year.
    pub year: Option<u32>,
    /// Genre, as the source words it.
    pub genre: Option<String>,
    /// A synopsis, in plain text.
    pub description: Option<String>,
    /// A synopsis of the show or series the item is part of.
    pub series_description: Option<String>,
    /// What people think of it.
    pub rating: Option<Rating>,
    /// What people think of the show, album or series the item is part of.
    pub series_rating: Option<Rating>,
    /// The studio that developed a game.
    pub developer: Option<String>,
    /// The company that published or aired it.
    pub publisher: Option<String>,
    /// The most people who can play at once.
    pub players: Option<u32>,
    /// The real title, for an item whose file is named by a code.
    pub title: Option<String>,
    /// An image file of the cover, poster or box.
    pub cover: Option<PathBuf>,
    /// An image file to set the mood behind the interface.
    pub background: Option<PathBuf>,
    /// The online service that supplied some of this and is owed a credit.
    pub credit: Option<String>,
}

impl Metadata {
    /// Fills whatever is missing here from `other`; nothing already known is
    /// changed. Applying sources in order of trust therefore gives each field
    /// its best value, and applying one twice changes nothing.
    pub fn fill(&mut self, other: &Metadata) {
        fn fill<T: Clone>(field: &mut Option<T>, other: &Option<T>) -> bool {
            let filled = field.is_none() && other.is_some();
            if filled {
                field.clone_from(other);
            }
            filled
        }
        // Not short-circuiting: every field must be filled.
        let used = fill(&mut self.year, &other.year)
            | fill(&mut self.genre, &other.genre)
            | fill(&mut self.description, &other.description)
            | fill(&mut self.series_description, &other.series_description)
            | fill(&mut self.rating, &other.rating)
            | fill(&mut self.series_rating, &other.series_rating)
            | fill(&mut self.developer, &other.developer)
            | fill(&mut self.publisher, &other.publisher)
            | fill(&mut self.players, &other.players)
            | fill(&mut self.title, &other.title)
            | fill(&mut self.cover, &other.cover)
            | fill(&mut self.background, &other.background);
        // A service that contributed nothing is owed nothing.
        if used {
            fill(&mut self.credit, &other.credit);
        }
    }

    /// The synopsis to show: that of the item, or else of what it is part of.
    pub(crate) fn own_or_series_description(&self) -> Option<&String> {
        let own = self.description.as_ref();
        own.or(self.series_description.as_ref())
    }
}

/// One entry in the content library.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct LibraryItem {
    /// Stable identity, derived from the kind and `source`.
    pub id: ItemId,
    /// Human-readable title shown in the UI.
    pub title: String,
    /// What to sort it by, where that is not the title.
    pub sort_title: Option<String>,
    /// Path to the backing file (ROM, video, music file or CBZ).
    pub source: PathBuf,
    /// Descriptive metadata and artwork.
    pub metadata: Metadata,
    /// Type-specific metadata.
    pub details: ItemDetails,
    /// Whether the user marked it. Not from the scan, but kept here for queries to see.
    pub favorite: bool,
    /// The playlists and collections of the user it is in, through all levels, and its place in
    /// each. The same goes for these.
    pub(crate) lists: Vec<(Group, usize)>,
    /// Its genres, to choose by. Taken from the metadata for what is shown.
    pub(crate) genres: Vec<Genre>,
    /// How far the user is with it. Kept here as `favorite` is.
    pub(crate) status: Status,
}

impl LibraryItem {
    /// Builds an item, deriving its [`ItemId`] from its kind and `source`.
    pub fn new(
        title: impl Into<String>,
        source: impl Into<PathBuf>,
        year: Option<u32>,
        details: ItemDetails,
    ) -> Self {
        let source = source.into();
        Self {
            id: ItemId::for_content(details.kind(), &source),
            title: title.into(),
            sort_title: None,
            source,
            metadata: Metadata {
                year,
                ..Metadata::default()
            },
            details,
            favorite: false,
            lists: Vec::new(),
            genres: Vec::new(),
            status: Status::New,
        }
    }

    /// The same item with missing metadata filled in from `metadata`.
    #[must_use]
    pub fn with(mut self, metadata: &Metadata) -> Self {
        self.metadata.fill(metadata);
        self
    }

    /// What there is to keep about which item it is.
    pub fn kept(&self) -> KeptItem {
        KeptItem {
            id: self.id,
            kind: self.kind(),
            path: self.source.clone(),
            title: self.title.clone(),
        }
    }

    /// Its place in `list`, if it is in it.
    pub(crate) fn place_in(&self, list: &Group) -> Option<usize> {
        let mut lists = self.lists.iter();
        let (_, place) = lists.find(|(group, _)| group == list)?;
        Some(*place)
    }

    /// What it is sorted by.
    pub(crate) fn sorted_by(&self) -> &str {
        self.sort_title.as_ref().unwrap_or(&self.title)
    }

    /// The item's type.
    pub fn kind(&self) -> ContentKind {
        self.details.kind()
    }

    /// Whether it is a video among photos.
    pub fn is_clip(&self) -> bool {
        matches!(self.details, ItemDetails::Photo { is_clip: true, .. })
    }

    /// A short line placing the item: its console, episode, artist or issue.
    /// Empty when nothing is known.
    pub fn subtitle(&self, texts: &Texts) -> String {
        self.subtitle_in(&TimeStyle::default(), texts)
    }

    /// The same with dates in this style.
    pub(crate) fn subtitle_in(&self, times: &TimeStyle, texts: &Texts) -> String {
        match &self.details {
            ItemDetails::Game { system, region } => join([Some(system.clone()), region.clone()]),
            ItemDetails::Video {
                show,
                season,
                episode,
            } => {
                let number = match (season, episode) {
                    (Some(s), Some(e)) => Some(format!("S{s:02}E{e:02}")),
                    (Some(s), None) => Some((texts.season)(*s)),
                    (None, Some(e)) => Some((texts.episode)(*e)),
                    (None, None) => None,
                };
                join([
                    show.clone(),
                    number,
                    self.metadata.year.map(|y| y.to_string()),
                ])
            }
            ItemDetails::Music { artist, album, .. } => join([artist.clone(), album.clone()]),
            ItemDetails::Comic { series, number } => {
                join([series.clone(), number.as_ref().map(|n| format!("#{n}"))])
            }
            ItemDetails::Photo {
                album,
                taken,
                is_clip,
            } => {
                let place = join([
                    album.as_deref().map(|album| last_folder(album).into()),
                    taken.map(|taken| times.day(&taken.moment(), texts)),
                ]);
                match is_clip {
                    true => format!("▶ {place}").trim_end().into(),
                    false => place,
                }
            }
        }
    }
}

impl ItemDetails {
    /// The content type these details describe.
    pub fn kind(&self) -> ContentKind {
        match self {
            ItemDetails::Game { .. } => ContentKind::Game,
            ItemDetails::Video { .. } => ContentKind::Video,
            ItemDetails::Music { .. } => ContentKind::Music,
            ItemDetails::Comic { .. } => ContentKind::Comic,
            ItemDetails::Photo { .. } => ContentKind::Photo,
        }
    }
}

/// What an album of photos is called, by the path of its folder.
pub(crate) fn last_folder(album: &str) -> &str {
    album.rsplit('/').next().unwrap_or(album)
}

/// Joins the parts that are present with the UI's separator.
fn join<const N: usize>(parts: [Option<String>; N]) -> String {
    parts.into_iter().flatten().collect::<Vec<_>>().join(" · ")
}

/// The in-memory content library: every item found, in scan order.
///
/// Browse order is a property of the [`Query`](crate::query::Query) shown, not
/// of the library.
#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub struct Library {
    items: Vec<LibraryItem>,
    /// Where each of them is.
    places: HashMap<ItemId, usize>,
    /// The shows, albums and series, each with the places of what is in it, in order.
    works: Vec<(Group, Vec<usize>)>,
    /// Which of them each item is part of.
    work_of: Vec<Option<usize>>,
    /// Those in files.
    playlists: Vec<Playlist>,
    /// What files say about collections by themselves.
    about: BTreeMap<Group, Metadata>,
}

impl Library {
    /// An empty library.
    pub fn new() -> Self {
        Self::default()
    }

    /// A library over the given items.
    pub fn from_items(items: Vec<LibraryItem>) -> Self {
        let mut places = HashMap::with_capacity(items.len());
        for (place, item) in items.iter().enumerate() {
            places.entry(item.id).or_insert(place);
        }
        let mut known: BTreeMap<Group, usize> = BTreeMap::new();
        let mut works: Vec<(Group, Vec<usize>)> = Vec::new();
        let mut work_of = Vec::with_capacity(items.len());
        for (place, item) in items.iter().enumerate() {
            work_of.push(Group::work_of(item).map(|group| {
                let work = *known.entry(group).or_insert_with_key(|group| {
                    works.push((group.clone(), Vec::new()));
                    works.len() - 1
                });
                works[work].1.push(place);
                work
            }));
        }
        let natural = Query::default();
        for (_, all) in &mut works {
            all.sort_by(|a, b| natural.compare(&items[*a], &items[*b]));
        }
        Self {
            items,
            places,
            works,
            work_of,
            playlists: Vec::new(),
            about: BTreeMap::new(),
        }
    }

    /// The same with these lists of tracks, which are in files.
    #[must_use]
    pub fn with_playlists(mut self, playlists: Vec<Playlist>) -> Self {
        self.playlists = playlists;
        self
    }

    /// The lists of tracks that are in files.
    pub fn playlists(&self) -> &[Playlist] {
        &self.playlists
    }

    /// The same with what files say about collections by themselves, which are under the names
    /// their items give them (ADR-0086).
    #[must_use]
    pub fn with_about(mut self, about: BTreeMap<Group, Metadata>) -> Self {
        self.about = about;
        self
    }

    /// What files say about collections by themselves.
    pub fn about(&self) -> &BTreeMap<Group, Metadata> {
        &self.about
    }

    /// The items, in scan order.
    pub fn items(&self) -> &[LibraryItem] {
        &self.items
    }

    /// The number of items.
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Whether the library has no items.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// The items, to change them.
    pub(crate) fn items_mut(&mut self) -> impl Iterator<Item = &mut LibraryItem> {
        self.items.iter_mut()
    }

    /// The show, album or series that the item at `place` is part of: which it is, and the places
    /// of what is in it.
    pub(crate) fn work_at(&self, place: usize) -> Option<(usize, &Group, &[usize])> {
        let work = (*self.work_of.get(place)?)?;
        let (group, items) = self.works.get(work)?;
        Some((work, group, items))
    }

    /// Which show, album or series `group` is, and the places of what is in it, in order.
    pub(crate) fn work(&self, group: &Group) -> Option<(usize, &[usize])> {
        let work = self.works.iter().position(|(other, _)| other == group)?;
        Some((work, &self.works[work].1))
    }

    /// Notes how far the user is with each item.
    pub(crate) fn follow(&mut self, progress: &Progress) {
        for item in &mut self.items {
            let reached = progress.of(item.id);
            item.status = reached.map_or(Status::New, |reached| reached.status());
        }
    }

    /// Marks exactly the items in `favorites`.
    pub(crate) fn mark(&mut self, favorites: &HashSet<ItemId>) {
        for item in &mut self.items {
            item.favorite = favorites.contains(&item.id);
        }
    }

    /// Takes all items out of the lists they are in.
    pub(crate) fn clear_lists(&mut self) {
        self.items.iter_mut().for_each(|item| item.lists.clear());
    }

    /// Puts items into `lists`, besides those they are in.
    pub(crate) fn place(&mut self, lists: &Lists) {
        for (group, items) in lists {
            for (place, item) in items.iter().enumerate() {
                self.items[*item].lists.push((group.clone(), place));
            }
        }
    }

    /// Where the item with `id` is among [`items`](Self::items), if it is there.
    pub(crate) fn place_of(&self, id: ItemId) -> Option<usize> {
        self.places.get(&id).copied()
    }

    /// The item with `id`, if present.
    pub fn get(&self, id: ItemId) -> Option<&LibraryItem> {
        self.items.get(self.place_of(id)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Language;

    fn game(title: &str, source: &str) -> LibraryItem {
        LibraryItem::new(
            title,
            source,
            None,
            ItemDetails::Game {
                system: "Super Nintendo".into(),
                region: Some("USA".into()),
            },
        )
    }

    #[test]
    fn ids_are_stable_and_distinguish_kind_and_path() {
        let path = Path::new("/roms/ct.sfc");
        let id = ItemId::for_content(ContentKind::Game, path);
        // Pinned: persisted state is keyed by this value, so it must not drift.
        assert_eq!(id, game("Any title", "/roms/ct.sfc").id);
        assert_ne!(id, ItemId::for_content(ContentKind::Video, path));
        assert_ne!(
            id,
            ItemId::for_content(ContentKind::Game, Path::new("/roms/ct2.sfc"))
        );
        // FNV-1a of "Game\0a", computed independently of this implementation.
        assert_eq!(
            ItemId::for_content(ContentKind::Game, Path::new("a")).get(),
            0x546d_dd70_63a0_124c
        );
    }

    #[test]
    fn lookup_by_id() {
        let library = Library::from_items(vec![game("A", "/a"), game("B", "/b")]);
        let id = library.items()[1].id;
        assert_eq!(library.get(id).unwrap().title, "B");
        assert!(library.get(ItemId::new(99)).is_none());
        assert!(Library::new().is_empty());
    }

    #[test]
    fn ratings_of_any_scale_read_the_same() {
        let label = |value, max, votes, source| {
            Rating::new(value, max, votes, source)
                .map(|rating| rating.label(Language::English.texts()))
        };
        let full = label(8.44, 10.0, Some(1_234_567), Some("TMDB"));
        assert_eq!(full.as_deref(), Some("★ 8.4/10 · 1,234,567 ratings · TMDB"));
        assert_eq!(
            label(5.0, 5.0, Some(1), None).as_deref(),
            Some("★ 10.0/10 · 1 rating")
        );
        assert_eq!(label(0.05, 1.0, None, None).as_deref(), Some("★ 0.5/10"));
        for (value, votes) in [(0.0, None), (7.0, Some(0)), (11.0, None), (f64::NAN, None)] {
            assert_eq!(label(value, 10.0, votes, None), None);
        }
    }

    #[test]
    fn subtitles_show_only_what_is_known() {
        assert_eq!(
            game("A", "/a").subtitle(Language::English.texts()),
            "Super Nintendo · USA"
        );

        let episode = ItemDetails::Video {
            show: Some("Firefly".into()),
            season: Some(1),
            episode: Some(2),
        };
        assert_eq!(
            LibraryItem::new("The Train Job", "/f", None, episode)
                .subtitle(Language::English.texts()),
            "Firefly · S01E02"
        );

        let untagged = ItemDetails::Music {
            artist: None,
            album_artist: None,
            album: None,
            disc: None,
            track: None,
        };
        assert_eq!(
            LibraryItem::new("x", "/x", None, untagged).subtitle(Language::English.texts()),
            ""
        );
    }

    /// Favorites are kept by it.
    #[test]
    fn the_id_of_content_never_changes() {
        let id = |kind| ItemId::for_content(kind, Path::new("/a")).get();
        assert_eq!(id(ContentKind::Game), 0x17af96f949c96c6d);
        assert_eq!(id(ContentKind::Video), 0xecd6f69481d4710);
        assert_eq!(id(ContentKind::Music), 0x5e2670db54519578);
        assert_eq!(id(ContentKind::Comic), 0x5c96bd3f8c75745e);
        assert_eq!(id(ContentKind::Photo), 0x8c32d8f1160928b9);
    }
}
