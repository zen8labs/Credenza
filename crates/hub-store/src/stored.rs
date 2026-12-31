//! How the core's types are written.
//!
//! These forms are separate from the types: hub-core carries no serialization, and
//! renaming something there must not change what is in a database.

use std::path::PathBuf;

use hub_core::{
    Conditions, ContentKind, Genre, Group, GroupKind, ItemId, Layout, Places, Query, Scope,
    Section, Selector, Service, Shelf, Sort, Status, ViewType, Which,
};
use serde::{Deserialize, Serialize};

/// Gives two enums with the same variants a way into each other.
macro_rules! same {
    ($stored:ident, $core:ident, $($variant:ident)*) => {
        #[derive(Clone, Copy, Serialize, Deserialize)]
        #[serde(rename_all = "kebab-case")]
        pub(crate) enum $stored { $($variant),* }

        impl From<$core> for $stored {
            fn from(value: $core) -> Self {
                match value { $($core::$variant => Self::$variant),* }
            }
        }

        impl From<$stored> for $core {
            fn from(value: $stored) -> Self {
                match value { $($stored::$variant => Self::$variant),* }
            }
        }
    };
}

same!(StoredStatus, Status, New Begun Done);
same!(StoredKind, ContentKind, Game Video Music Comic Photo);
same!(StoredView, ViewType, Grid List Shelf Carousel);
same!(StoredSort, Sort, Natural TitleAsc TitleDesc YearDesc RatingDesc);
same!(StoredGroupKind, GroupKind, System Movies Show Artist Album Series Photos Playlist Own);

/// A content type in the name of a setting, or in a column.
pub(crate) fn kind_key(kind: ContentKind) -> &'static str {
    match kind {
        ContentKind::Game => "game",
        ContentKind::Video => "video",
        ContentKind::Music => "music",
        ContentKind::Comic => "comic",
        ContentKind::Photo => "photo",
    }
}

/// What [`kind_key`] writes.
pub(crate) fn kind_of(key: &str) -> Option<ContentKind> {
    let mut all = ContentKind::ALL.into_iter();
    all.find(|kind| kind_key(*kind) == key)
}

/// An online service in the name of a setting, or in a column.
pub(crate) fn service_key(service: Service) -> &'static str {
    match service {
        Service::Libretro => "libretro",
        Service::MusicBrainz => "musicbrainz",
        Service::TvMaze => "tvmaze",
        Service::Tmdb => "tmdb",
        Service::ComicVine => "comicvine",
        Service::Rawg => "rawg",
    }
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "by", rename_all = "kebab-case")]
pub(crate) enum StoredGroup {
    System {
        name: String,
    },
    Movies,
    Show {
        name: String,
    },
    Artist {
        name: String,
    },
    Album {
        name: String,
        artist: Option<String>,
    },
    Series {
        name: String,
    },
    Photos {
        folder: String,
    },
    /// Without a file, a collection of the user, which only playlists were once.
    Playlist {
        name: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        file: Option<PathBuf>,
    },
}

impl From<StoredGroup> for Group {
    fn from(group: StoredGroup) -> Self {
        match group {
            StoredGroup::System { name } => Group::System(name),
            StoredGroup::Movies => Group::Movies,
            StoredGroup::Show { name } => Group::Show(name),
            StoredGroup::Artist { name } => Group::Artist(name),
            StoredGroup::Album { name, artist } => Group::Album {
                artist,
                album: name,
            },
            StoredGroup::Series { name } => Group::Series(name),
            StoredGroup::Photos { folder } => Group::Photos(folder),
            StoredGroup::Playlist {
                name,
                file: Some(file),
            } => Group::Playlist { name, file },
            StoredGroup::Playlist { name, file: None } => Group::Own(name),
        }
    }
}

impl From<Group> for StoredGroup {
    fn from(group: Group) -> Self {
        match group {
            Group::System(name) => StoredGroup::System { name },
            Group::Movies => StoredGroup::Movies,
            Group::Show(name) => StoredGroup::Show { name },
            Group::Artist(name) => StoredGroup::Artist { name },
            Group::Album { artist, album } => StoredGroup::Album {
                name: album,
                artist,
            },
            Group::Series(name) => StoredGroup::Series { name },
            Group::Photos(folder) => StoredGroup::Photos { folder },
            Group::Playlist { name, file } => StoredGroup::Playlist {
                name,
                file: Some(file),
            },
            Group::Own(name) => StoredGroup::Playlist { name, file: None },
        }
    }
}

/// What the settings of a player are for. An item is given by its number in the table of
/// items.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum StoredScope {
    Kind(StoredKind),
    Group(StoredGroup),
    Item(i64),
}

impl StoredScope {
    /// As it is in a column: the same for the same scope.
    pub(crate) fn text(scope: &Scope) -> String {
        let stored = match scope {
            Scope::Kind(kind) => Self::Kind((*kind).into()),
            Scope::Group(group) => Self::Group(group.clone().into()),
            Scope::Item(id) => Self::Item(id.get().cast_signed()),
        };
        // Of these types, none can fail.
        serde_json::to_string(&stored).unwrap_or_default()
    }

    /// What [`text`](Self::text) writes.
    pub(crate) fn read(text: &str) -> Option<Scope> {
        Some(match serde_json::from_str(text).ok()? {
            Self::Kind(kind) => Scope::Kind(kind.into()),
            Self::Group(group) => Scope::Group(group.into()),
            Self::Item(id) => Scope::Item(ItemId::new(id.cast_unsigned())),
        })
    }
}

impl StoredGroup {
    /// As it is in a column: the same for the same group.
    pub(crate) fn text(group: &Group) -> String {
        // Of these types, none can fail.
        serde_json::to_string(&Self::from(group.clone())).unwrap_or_default()
    }

    /// What [`text`](Self::text) writes.
    pub(crate) fn read(text: &str) -> Option<Group> {
        let stored: Self = serde_json::from_str(text).ok()?;
        Some(stored.into())
    }
}

/// What a collection finds: the query, never the items it matched, so that it stays current as
/// the library changes.
#[derive(Serialize, Deserialize)]
pub(crate) struct StoredQuery {
    kind: Option<StoredKind>,
    sort: StoredSort,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    favorites: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    text: String,
    group: Option<StoredGroup>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    genre: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    decade: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    players: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    rating: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    status: Option<StoredStatus>,
    /// Whether it finds whole shows, albums and series.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    works: bool,
}

impl From<StoredQuery> for Query {
    fn from(stored: StoredQuery) -> Self {
        let query = match stored.group {
            // A group implies its type, so a contradicting `kind` is moot.
            Some(group) => Query::group(group.into()),
            None => Query::kind(stored.kind.map(ContentKind::from)),
        };
        query
            .only_favorites(stored.favorites)
            .matching(&stored.text)
            .sorted(stored.sort.into())
            .having(Conditions {
                genre: stored.genre.as_deref().and_then(Genre::new),
                decade: stored.decade,
                players: stored.players,
                rating: stored.rating,
                status: stored.status.map(Status::from),
            })
            .in_works(stored.works)
    }
}

impl From<&Query> for StoredQuery {
    fn from(query: &Query) -> Self {
        let conditions = query.conditions();
        Self {
            kind: query.content_kind().map(StoredKind::from),
            favorites: query.is_only_favorites(),
            text: query.text().into(),
            sort: query.sort().into(),
            group: query.group_filter().cloned().map(StoredGroup::from),
            genre: conditions.genre.as_ref().map(|genre| genre.name().into()),
            decade: conditions.decade,
            players: conditions.players,
            rating: conditions.rating,
            status: conditions.status.map(StoredStatus::from),
            works: query.is_in_works(),
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum StoredSelector {
    All(StoredGroupKind),
    One(StoredGroup),
}

impl From<StoredSelector> for Selector {
    fn from(stored: StoredSelector) -> Self {
        match stored {
            StoredSelector::All(kind) => Selector::All(kind.into()),
            StoredSelector::One(group) => Selector::One(group.into()),
        }
    }
}

impl From<&Selector> for StoredSelector {
    fn from(selector: &Selector) -> Self {
        match selector {
            Selector::All(kind) => Self::All((*kind).into()),
            Selector::One(group) => Self::One(group.clone().into()),
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum StoredSection {
    /// Those a Hub before the collections of the user had, which they are now.
    Views,
    /// Two that a Hub before the shelf for everything had for one type each.
    Reading,
    Watching,
    Continue,
    Favorites,
    Heard,
    MostHeard,
    Groups(StoredSelector),
}

#[derive(Serialize, Deserialize)]
struct StoredShelf {
    show: StoredSection,
    title: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    hidden: bool,
}

impl From<StoredShelf> for Shelf {
    fn from(stored: StoredShelf) -> Self {
        Self {
            title: stored.title,
            section: match stored.show {
                StoredSection::Views => Section::Groups(Selector::All(GroupKind::Own)),
                StoredSection::Favorites => Section::Favorites,
                StoredSection::Reading | StoredSection::Watching | StoredSection::Continue => {
                    Section::Continue
                }
                StoredSection::Heard => Section::Heard,
                StoredSection::MostHeard => Section::MostHeard,
                StoredSection::Groups(selector) => Section::Groups(selector.into()),
            },
            hidden: stored.hidden,
        }
    }
}

impl From<&Shelf> for StoredShelf {
    fn from(shelf: &Shelf) -> Self {
        Self {
            title: shelf.title.clone(),
            show: match &shelf.section {
                Section::Favorites => StoredSection::Favorites,
                Section::Continue => StoredSection::Continue,
                Section::Heard => StoredSection::Heard,
                Section::MostHeard => StoredSection::MostHeard,
                Section::Groups(selector) => StoredSection::Groups(selector.into()),
            },
            hidden: shelf.hidden,
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum StoredWhich {
    All(StoredKind),
    Favorites(StoredKind),
    One(StoredGroup),
}

impl From<StoredWhich> for Which {
    fn from(stored: StoredWhich) -> Self {
        match stored {
            StoredWhich::All(kind) => Which::All(kind.into()),
            StoredWhich::Favorites(kind) => Which::Favorites(kind.into()),
            StoredWhich::One(group) => Which::One(group.into()),
        }
    }
}

impl From<&Which> for StoredWhich {
    fn from(which: &Which) -> Self {
        match which {
            Which::All(kind) => Self::All((*kind).into()),
            Which::Favorites(kind) => Self::Favorites((*kind).into()),
            Which::One(group) => Self::One(group.clone().into()),
        }
    }
}

#[derive(Serialize, Deserialize)]
struct StoredPlaces {
    of: StoredWhich,
    tab: bool,
    home: bool,
}

/// The shelves as they were stored. Two that have become one are where the first was, and it
/// shows if one of them did.
fn shelves(stored: Vec<StoredShelf>) -> Vec<Shelf> {
    let mut shelves: Vec<Shelf> = Vec::with_capacity(stored.len());
    for shelf in stored.into_iter().map(Shelf::from) {
        let mut others = shelves.iter_mut();
        match others.find(|other| other.section == shelf.section) {
            Some(other) if shelf.section == Section::Continue => {
                other.hidden &= shelf.hidden;
                other.title = other.title.take().or(shelf.title);
            }
            _ => shelves.push(shelf),
        }
    }
    shelves
}

/// The arrangement, apart from what the themes suggest.
#[derive(Serialize, Deserialize)]
pub(crate) struct StoredLayout {
    home: Vec<StoredShelf>,
    tabs: Vec<(StoredKind, StoredView)>,
    collections: Vec<(StoredSelector, StoredView)>,
    everything: Option<StoredView>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    places: Vec<StoredPlaces>,
}

impl From<StoredLayout> for Layout {
    fn from(stored: StoredLayout) -> Self {
        let tabs = stored.tabs.into_iter();
        let collections = stored.collections.into_iter();
        let places = stored.places.into_iter();
        Self {
            home: shelves(stored.home),
            tabs: tabs
                .map(|(kind, view)| (kind.into(), view.into()))
                .collect(),
            collections: collections
                .map(|(of, view)| (of.into(), view.into()))
                .collect(),
            everything: stored.everything.map(ViewType::from),
            places: places
                .map(|StoredPlaces { of, tab, home }| (of.into(), Places { tab, home }))
                .collect(),
            themes: Default::default(),
        }
    }
}

impl From<&Layout> for StoredLayout {
    fn from(layout: &Layout) -> Self {
        let tabs = layout.tabs.iter();
        let collections = layout.collections.iter();
        let places = layout.places.iter();
        Self {
            home: layout.home.iter().map(StoredShelf::from).collect(),
            tabs: tabs
                .map(|&(kind, view)| (kind.into(), view.into()))
                .collect(),
            collections: collections
                .map(|(of, view)| (of.into(), (*view).into()))
                .collect(),
            everything: layout.everything.map(StoredView::from),
            places: places
                .map(|(of, places)| StoredPlaces {
                    of: of.into(),
                    tab: places.tab,
                    home: places.home,
                })
                .collect(),
        }
    }
}
