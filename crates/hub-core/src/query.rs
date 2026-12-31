//! Queries over the library: collections and filters (ADR-0007).
//!
//! One concept covers all three. A [`Query`] says which items to show and in
//! what order; an auto-collection is a query derived from the metadata the
//! scanners found, the filter panel edits a query, and a filter the user kept is one
//! of [their collections](crate::collections). Everything here is a pure function of the library, so the
//! same library and query always give the same list.

use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::path::PathBuf;

use crate::conditions::Conditions;
use crate::language::{Language, Texts};
use crate::library::{
    ContentKind, ItemDetails, Library, LibraryItem, Metadata, Rating, last_folder,
};
use crate::names::Names;
use crate::taken::Taken;
use crate::text::{fold, folded, initial};
use crate::time::TimeStyle;

/// A metadata value that groups items into a collection.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Group {
    /// Games for one console.
    System(String),
    /// Videos that are not episodes of a show.
    Movies,
    /// Episodes of one show.
    Show(String),
    /// Tracks filed under one artist.
    Artist(String),
    /// Tracks of one album.
    Album {
        /// The artist the album is filed under, when known; it keeps two
        /// albums that share a title apart.
        artist: Option<String>,
        /// Album title.
        album: String,
    },
    /// Issues of one comic series.
    Series(String),
    /// Photos in one folder, by its path from the one with all photos.
    Photos(String),
    /// Tracks in a list that is in a file.
    Playlist {
        /// What it is called.
        name: String,
        /// The file; it keeps two apart that share a name.
        file: PathBuf,
    },
    /// What is in a collection that the user made, through all levels, by the name of that.
    Own(String),
}

/// The sorts of group.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GroupKind {
    /// Consoles.
    System,
    /// Everything that is not an episode, as one group.
    Movies,
    /// Shows.
    Show,
    /// Artists.
    Artist,
    /// Albums.
    Album,
    /// Comic series.
    Series,
    /// Albums of photos.
    Photos,
    /// Lists of tracks in files.
    Playlist,
    /// The user's own.
    Own,
}

impl GroupKind {
    /// The one content type its groups can contain, unless that is any.
    pub fn content_kind(self) -> Option<ContentKind> {
        Some(match self {
            GroupKind::System => ContentKind::Game,
            GroupKind::Movies | GroupKind::Show => ContentKind::Video,
            GroupKind::Artist | GroupKind::Album | GroupKind::Playlist => ContentKind::Music,
            GroupKind::Series => ContentKind::Comic,
            GroupKind::Photos => ContentKind::Photo,
            GroupKind::Own => return None,
        })
    }

    /// Every sort.
    pub(crate) const ALL: [Self; 9] = [
        Self::System,
        Self::Movies,
        Self::Show,
        Self::Playlist,
        Self::Artist,
        Self::Album,
        Self::Series,
        Self::Photos,
        Self::Own,
    ];
}

impl Group {
    /// What sort of group this is.
    pub fn kind_of_group(&self) -> GroupKind {
        match self {
            Group::System(_) => GroupKind::System,
            Group::Movies => GroupKind::Movies,
            Group::Show(_) => GroupKind::Show,
            Group::Artist(_) => GroupKind::Artist,
            Group::Album { .. } => GroupKind::Album,
            Group::Series(_) => GroupKind::Series,
            Group::Photos(_) => GroupKind::Photos,
            Group::Playlist { .. } => GroupKind::Playlist,
            Group::Own(_) => GroupKind::Own,
        }
    }

    /// The one content type this group can contain, unless that is any.
    pub fn kind(&self) -> Option<ContentKind> {
        self.kind_of_group().content_kind()
    }

    /// The name shown for the group.
    pub fn title(&self, texts: &Texts) -> String {
        match self {
            Group::System(name) | Group::Show(name) | Group::Artist(name) | Group::Series(name) => {
                name.clone()
            }
            Group::Photos(folder) => last_folder(folder).into(),
            Group::Playlist { name, .. } | Group::Own(name) => name.clone(),
            Group::Movies => (texts.groups)(GroupKind::Movies).into(),
            Group::Album { album, artist } => match artist {
                Some(artist) => format!("{album} — {artist}"),
                None => album.clone(),
            },
        }
    }

    /// Its name by itself; `None` for the one that is always there.
    pub(crate) fn name(&self) -> Option<&str> {
        match self {
            Group::System(name) | Group::Show(name) | Group::Artist(name) | Group::Series(name) => {
                Some(name)
            }
            Group::Album { album, .. } => Some(album),
            Group::Photos(folder) => Some(last_folder(folder)),
            Group::Playlist { name, .. } | Group::Own(name) => Some(name),
            Group::Movies => None,
        }
    }

    /// The group of the same sort with this name.
    pub(crate) fn named(&self, name: &str) -> Self {
        let name = name.to_string();
        match self {
            Group::System(_) => Group::System(name),
            Group::Movies => Group::Movies,
            Group::Show(_) => Group::Show(name),
            Group::Artist(_) => Group::Artist(name),
            Group::Album { artist, .. } => Group::Album {
                artist: artist.clone(),
                album: name,
            },
            Group::Series(_) => Group::Series(name),
            Group::Photos(_) => Group::Photos(name),
            Group::Playlist { file, .. } => Group::Playlist {
                file: file.clone(),
                name,
            },
            Group::Own(_) => Group::Own(name),
        }
    }

    /// The show, album or series that `item` is part of.
    pub(crate) fn work_of(item: &LibraryItem) -> Option<Group> {
        let mut groups = Self::by_details(&item.details).into_iter();
        groups.find(Group::is_one_work)
    }

    /// Whether its items are in the order they were put in, rather than in one of their own.
    pub(crate) fn is_list(&self) -> bool {
        matches!(self, Group::Playlist { .. } | Group::Own(_))
    }

    /// Whether its items go by its name, so that they are in another group once it has a new
    /// one. Consoles, all movies and albums of photos only look different then, as emulators go
    /// by the console and photos by their folder, and artists are called what their tracks say.
    pub(crate) fn is_by_name(&self) -> bool {
        !matches!(
            self,
            Group::System(_) | Group::Movies | Group::Artist(_) | Group::Photos(_)
        )
    }

    /// Whether the members are parts of one work, as which photos of one album count.
    pub(crate) fn is_one_work(&self) -> bool {
        matches!(
            self,
            Group::Show(_) | Group::Album { .. } | Group::Series(_) | Group::Photos(_)
        )
    }

    /// The groups `item` belongs to. A track is in both its artist and album, and in the
    /// playlists that have it. The user's collections come last.
    pub(crate) fn of(item: &LibraryItem) -> Vec<Group> {
        let lists = item.lists.iter().map(|(group, _)| group.clone());
        let mut groups = Self::by_details(&item.details);
        groups.extend(lists);
        groups
    }

    /// Whether `item` belongs to it. As this is asked for everything there is, it does not go
    /// through [`of`](Self::of).
    pub(crate) fn has(&self, item: &LibraryItem) -> bool {
        match (self, &item.details) {
            (Group::System(name), ItemDetails::Game { system, .. }) => name == system,
            (Group::Movies, ItemDetails::Video { show, .. }) => show.is_none(),
            (Group::Show(name), ItemDetails::Video { show, .. }) => show.as_ref() == Some(name),
            (Group::Series(name), ItemDetails::Comic { series, .. }) => {
                series.as_ref() == Some(name)
            }
            (Group::Photos(folder), ItemDetails::Photo { album, .. }) => {
                album.as_ref() == Some(folder)
            }
            (
                group @ (Group::Artist(_) | Group::Album { .. }),
                ItemDetails::Music {
                    artist,
                    album_artist,
                    album,
                    ..
                },
            ) => {
                let filed = album_artist.as_ref().or(artist.as_ref());
                match group {
                    Group::Artist(name) => filed == Some(name),
                    Group::Album {
                        artist,
                        album: title,
                    } => filed == artist.as_ref() && album.as_ref() == Some(title),
                    _ => false,
                }
            }
            _ => self.is_list() && item.place_in(self).is_some(),
        }
    }

    pub(crate) fn by_details(details: &ItemDetails) -> Vec<Group> {
        match details {
            ItemDetails::Game { system, .. } => vec![Group::System(system.clone())],
            ItemDetails::Video { show, .. } => {
                vec![show.clone().map_or(Group::Movies, Group::Show)]
            }
            ItemDetails::Music {
                artist,
                album_artist,
                album,
                ..
            } => {
                // Falling back to the track artist splits a compilation that
                // has no album-artist tag, but never merges two artists'
                // unrelated "Greatest Hits".
                let artist = album_artist.as_ref().or(artist.as_ref()).cloned();
                let by_artist = artist.clone().map(Group::Artist);
                let by_album = album.clone().map(|album| Group::Album { artist, album });
                by_artist.into_iter().chain(by_album).collect()
            }
            ItemDetails::Comic { series, .. } => {
                series.clone().map(Group::Series).into_iter().collect()
            }
            ItemDetails::Photo { album, .. } => {
                album.clone().map(Group::Photos).into_iter().collect()
            }
        }
    }
}

/// The order a query lists its items in.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Sort {
    /// The content's own order: season/episode, disc/track, issue number;
    /// title where a type has none. Photos are as they were taken within an album, and the
    /// latest first elsewhere.
    #[default]
    Natural,
    /// Title, A to Z.
    TitleAsc,
    /// Title, Z to A.
    TitleDesc,
    /// Newest release year first; items without a year come last.
    YearDesc,
    /// Best rated first; items nobody has rated come last.
    RatingDesc,
}

impl Sort {
    /// Every order, as the filter panel cycles through them.
    pub const ALL: [Sort; 5] = [
        Sort::Natural,
        Sort::TitleAsc,
        Sort::TitleDesc,
        Sort::YearDesc,
        Sort::RatingDesc,
    ];
}

/// Which items to show, and in what order.
///
/// `group`, when set, always belongs to `kind` if it is of one; [`Query::group`] and
/// [`Query::kind`] are the constructors that keep it so. For a collection that has any type,
/// `kind` says which part of it is meant.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct Query {
    kind: Option<ContentKind>,
    group: Option<Group>,
    favorites: bool,
    text: String,
    conditions: Conditions,
    /// Whether what is found stands for the show, album or series it is part of.
    in_works: bool,
    sort: Sort,
}

impl Query {
    /// Everything of one `kind`, or the whole library for `None`.
    pub fn kind(kind: Option<ContentKind>) -> Self {
        Self {
            kind,
            ..Self::default()
        }
    }

    /// The members of one `group`.
    pub fn group(group: Group) -> Self {
        Self {
            kind: group.kind(),
            group: Some(group),
            ..Self::default()
        }
    }

    /// The same query in another order.
    #[must_use]
    pub fn sorted(mut self, sort: Sort) -> Self {
        self.sort = sort;
        self
    }

    /// The same query, for favorites alone if `only`.
    #[must_use]
    pub fn only_favorites(mut self, only: bool) -> Self {
        self.favorites = only;
        self
    }

    /// The same query for everything of one `kind` or in one `group`.
    #[must_use]
    pub(crate) fn within(self, kind: Option<ContentKind>, group: Option<Group>) -> Self {
        Self {
            kind: group.as_ref().and_then(Group::kind).or(kind),
            group,
            ..self
        }
    }

    /// The same query, for what of it is of the type `kind`.
    #[must_use]
    pub(crate) fn within_kind(self, kind: Option<ContentKind>) -> Self {
        let group = self.group.clone();
        self.within(kind, group)
    }

    /// What of it is of the type `kind`, or all of it; `None` if it is for another type.
    pub(crate) fn part(mut self, kind: Option<ContentKind>) -> Option<Self> {
        match (self.kind, kind) {
            (Some(own), Some(kind)) if own != kind => return None,
            (None, kind) => self.kind = kind,
            _ => {}
        }
        Some(self)
    }

    /// Whether it is a collection as such, or the part of it that is of a type, in any order.
    pub(crate) fn is_whole(&self) -> bool {
        self.group.is_some()
            && !self.favorites
            && self.text.is_empty()
            && self.conditions.is_empty()
    }

    /// Whether it is for the favorites as such, or those of a type, in any order.
    pub(crate) fn is_favorites(&self) -> bool {
        self.favorites && self.group.is_none() && self.text.is_empty() && self.conditions.is_empty()
    }

    /// The same query, for what these `conditions` hold for alone.
    #[must_use]
    pub fn having(mut self, conditions: Conditions) -> Self {
        self.conditions = conditions;
        self
    }

    /// The conditions.
    pub fn conditions(&self) -> &Conditions {
        &self.conditions
    }

    /// The same query, for whole shows, albums and series if `in_works`: those that have
    /// something it finds.
    #[must_use]
    pub fn in_works(mut self, in_works: bool) -> Self {
        self.in_works = in_works;
        self
    }

    /// Whether it is for whole shows, albums and series.
    pub fn is_in_works(&self) -> bool {
        self.in_works
    }

    /// Whether what it finds is to be shown as those. What is in one of them is not.
    pub(crate) fn finds_works(&self) -> bool {
        self.in_works && !self.group.as_ref().is_some_and(Group::is_one_work)
    }

    /// The same query for the group that `change` makes of its own, if it has one.
    #[must_use]
    pub(crate) fn map_group(mut self, change: impl FnOnce(Group) -> Group) -> Self {
        self.group = self.group.map(change);
        self
    }

    /// The same query, for what `text` is found in. Blank text is found in everything.
    #[must_use]
    pub fn matching(mut self, text: &str) -> Self {
        self.text = text.trim().into();
        self
    }

    /// The text searched for; empty for none.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Whether it is for favorites alone.
    pub fn is_only_favorites(&self) -> bool {
        self.favorites
    }

    /// The content type filtered on, if any.
    pub fn content_kind(&self) -> Option<ContentKind> {
        self.kind
    }

    /// The group filtered on, if any.
    pub fn group_filter(&self) -> Option<&Group> {
        self.group.as_ref()
    }

    /// The order.
    pub fn sort(&self) -> Sort {
        self.sort
    }

    /// A name describing the query, e.g. `Games · Super Nintendo · A–Z`, with what `names` call
    /// its group.
    pub(crate) fn name(&self, names: &Names, texts: &Texts) -> String {
        let mut parts = vec![self.kind.map_or(texts.everything, texts.kinds).to_string()];
        if let Some(group) = &self.group {
            // The name suggested for a filter begins with the type, too.
            if let Group::Own(name) = group
                && name.starts_with(&format!("{} · ", parts[0]))
            {
                parts.clear();
            }
            // "Artist Queen" and "Album Queen" must not look alike.
            parts.push(match group {
                Group::Album { .. } => (texts.album)(&group.title(texts)),
                _ => names.title(group, texts),
            });
        }
        parts.extend(self.conditions.names(self.kind, texts));
        if self.favorites {
            parts.push(texts.favorites.into());
        }
        if !self.text.is_empty() {
            parts.push(format!("“{}”", self.text));
        }
        if self.sort != Sort::Natural {
            parts.push((texts.sort)(self.sort).into());
        }
        parts.join(" · ")
    }

    /// Whether `item` passes the filter, apart from the group and the text.
    fn matches(&self, item: &LibraryItem) -> bool {
        self.kind.is_none_or(|kind| kind == item.kind())
            && (item.favorite || !self.favorites)
            && self.conditions.hold(item, self.finds_works())
    }

    /// Which section of the list `item` is in, going by what the list is ordered by.
    pub(crate) fn section_of(&self, item: &LibraryItem, texts: &Texts) -> String {
        if let ItemDetails::Photo { taken, .. } = &item.details
            && matches!(self.sort, Sort::Natural | Sort::YearDesc)
        {
            return taken.map_or("—".into(), |taken| {
                let month = texts.dates.months[taken.month() as usize - 1];
                format!("{month} {}", taken.year())
            });
        }
        if self.sort != Sort::Natural || !self.text.is_empty() {
            return Key::of(item).section(self.sort);
        }
        let of = match &item.details {
            ItemDetails::Game { .. } => None,
            ItemDetails::Video { show, .. } => show.as_ref(),
            ItemDetails::Music {
                artist,
                album_artist,
                ..
            } => album_artist.as_ref().or(artist.as_ref()),
            ItemDetails::Comic { series, .. } => series.as_ref(),
            ItemDetails::Photo { .. } => None,
        };
        initial(of.map_or(item.sorted_by(), |of| of))
    }

    /// The matching items, in the query's order. Ties fall back to title and
    /// then path, so the result never depends on scan order.
    pub fn run<'a>(&self, library: &'a Library) -> Vec<&'a LibraryItem> {
        let items = library.items().iter();
        let group = self.group.as_ref();
        let items = items.filter(|item| group.is_none_or(|group| group.has(item)));
        self.in_order(items.collect())
    }

    /// Those of `items` that match, in the query's order. They are all in its group.
    pub(crate) fn in_order<'a>(&self, mut items: Vec<&'a LibraryItem>) -> Vec<&'a LibraryItem> {
        if let Some(list) = self.group.as_ref().filter(|group| group.is_list()) {
            items.sort_by_key(|item| item.place_in(list));
        }
        self.choose(items)
    }

    /// Those of `items` that match, in the query's order. They are all in its group, and if that
    /// is a list, in the order of that.
    pub(crate) fn choose<'a>(&self, mut items: Vec<&'a LibraryItem>) -> Vec<&'a LibraryItem> {
        items.retain(|item| self.matches(item));
        if !self.text.is_empty() {
            let search = Search::new(&self.text);
            let found = items.into_iter();
            let found = found.filter_map(|item| Some((search.rank(item)?, item)));
            let mut found: Vec<_> = found.collect();
            if self.sort == Sort::Natural {
                found.sort_by(|(a, x), (b, y)| {
                    a.cmp(b).then_with(|| {
                        if are_photos(x, y) {
                            return self.compare(x, y);
                        }
                        compare_text(x.sorted_by(), y.sorted_by())
                            .then_with(|| x.source.cmp(&y.source))
                    })
                });
                return found.into_iter().map(|(_, item)| item).collect();
            }
            items = found.into_iter().map(|(_, item)| item).collect();
        }
        if self.sort == Sort::Natural && self.group.as_ref().is_some_and(Group::is_list) {
            return items;
        }
        items.sort_by(|a, b| self.compare(a, b));
        items
    }

    /// Which of two items comes first, apart from the text. Never the same for two of them.
    pub(crate) fn compare(&self, a: &LibraryItem, b: &LibraryItem) -> Ordering {
        let primary = match self.sort {
            Sort::Natural => {
                let order =
                    natural_order(a, b).then_with(|| compare_text(a.sorted_by(), b.sorted_by()));
                let in_album = matches!(self.group, Some(Group::Photos(_)));
                if are_photos(a, b) && !in_album {
                    order.reverse()
                } else {
                    order
                }
            }
            sort => Key::of(a).compare(&Key::of(b), sort),
        };
        primary.then_with(|| a.source.cmp(&b.source))
    }
}

fn are_photos(a: &LibraryItem, b: &LibraryItem) -> bool {
    [a, b].map(LibraryItem::kind) == [ContentKind::Photo; 2]
}

/// What something in a list is sorted by.
#[derive(Clone, Copy, Default)]
pub(crate) struct Key<'a> {
    pub(crate) title: &'a str,
    pub(crate) year: Option<u32>,
    /// When in that year, which is known of photos.
    pub(crate) taken: Option<Taken>,
    /// What people think of it, in percent.
    pub(crate) rating: Option<u8>,
}

impl<'a> Key<'a> {
    pub(crate) fn of(item: &'a LibraryItem) -> Self {
        Self {
            title: item.sorted_by(),
            year: item.metadata.year,
            taken: match &item.details {
                ItemDetails::Photo { taken, .. } => *taken,
                _ => None,
            },
            rating: item.metadata.rating.as_ref().map(Rating::percent),
        }
    }

    /// The same for a collection, which is as new as the last in it.
    pub(crate) fn of_collection(collection: &'a Collection) -> Self {
        let overview = &collection.overview;
        Self {
            title: &collection.title,
            year: overview.years.map(|(_, last)| last),
            taken: None,
            rating: overview.rating.as_ref().map(Rating::percent),
        }
    }

    /// Which comes first with this `sort`. By title, unless something else comes first.
    pub(crate) fn compare(&self, other: &Self, sort: Sort) -> Ordering {
        let primary = match sort {
            Sort::Natural | Sort::TitleAsc => Ordering::Equal,
            Sort::TitleDesc => compare_text(other.title, self.title),
            // `None < Some(_)`, so reversing puts unknown years last.
            Sort::YearDesc => (other.year, other.taken).cmp(&(self.year, self.taken)),
            Sort::RatingDesc => other.rating.cmp(&self.rating),
        };
        primary.then_with(|| compare_text(self.title, other.title))
    }

    /// Which section it is in, in a list with this `sort`.
    pub(crate) fn section(&self, sort: Sort) -> String {
        match sort {
            Sort::Natural | Sort::TitleAsc | Sort::TitleDesc => initial(self.title),
            Sort::YearDesc => self.year.map_or("—".into(), |year| year.to_string()),
            Sort::RatingDesc => {
                let rating = self.rating;
                rating.map_or("—".into(), |percent| format!("★ {}", percent / 10))
            }
        }
    }
}

/// A text to find items by.
struct Search {
    text: String,
    words: Vec<String>,
}

impl Search {
    fn new(text: &str) -> Self {
        let text = fold(text);
        Self {
            words: text.split_whitespace().map(String::from).collect(),
            text,
        }
    }

    /// How well `item` matches, the best being 0; `None` if it does not. Each word has
    /// to be somewhere in its title or in what it belongs to.
    fn rank(&self, item: &LibraryItem) -> Option<u8> {
        let title = fold(&item.title);
        let place = |of: &[&Option<String>]| {
            let names: Vec<_> = of.iter().filter_map(|name| name.as_deref()).collect();
            fold(&names.join(" "))
        };
        let place = match &item.details {
            ItemDetails::Game { system, .. } => fold(system),
            ItemDetails::Video { show, .. } => place(&[show]),
            ItemDetails::Music {
                artist,
                album_artist,
                album,
                ..
            } => place(&[artist, album_artist, album]),
            ItemDetails::Comic { series, .. } => place(&[series]),
            // All folders it is in, and the day as numbers and as words.
            ItemDetails::Photo { album, taken, .. } => {
                let day = taken.map(|taken| {
                    let (iso, month) = (TimeStyle::default(), taken.month() as usize - 1);
                    let names = Language::ALL.iter();
                    let names = names.map(|language| language.texts().dates.months[month]);
                    let names: Vec<_> = names.collect();
                    let texts = Language::default().texts();
                    format!("{} {}", iso.day(&taken.moment(), texts), names.join(" "))
                });
                place(&[album, &day])
            }
        };
        let mut words = self.words.iter();
        if !words.all(|word| title.contains(word) || place.contains(word)) {
            return None;
        }
        let begins_word = |word: &String| {
            let mut title = title.split(|c: char| !c.is_alphanumeric());
            title.any(|part| part.starts_with(word.as_str()))
        };
        Some(if title.starts_with(&self.text) {
            0
        } else if self.words.iter().all(begins_word) {
            1
        } else {
            2
        })
    }
}

/// A named group of items, ready to browse.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Collection {
    /// Display title.
    pub title: String,
    /// What sort of collection it is, for a card badge.
    pub label: &'static str,
    /// The query listing its members.
    pub query: Query,
    /// How many items it holds.
    pub count: usize,
    /// Whether the user marked it. Not known here, but where the marks are.
    pub favorite: bool,
    /// What there is to show about it: what files or the user say, or else its members.
    pub overview: Overview,
    /// The one content type that everything in it has, if that is one.
    pub kind: Option<ContentKind>,
}

/// What a group of items has in common: each value is the first any member has.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct Overview {
    /// A cover.
    pub cover: Option<PathBuf>,
    /// A background.
    pub background: Option<PathBuf>,
    /// The service to credit for these.
    pub credit: Option<String>,
    /// The rest is known only for a group that is one work: a show, an album
    /// or a series. The genre of one game says nothing about its console.
    pub genre: Option<String>,
    /// The publisher.
    pub publisher: Option<String>,
    /// What people think of it.
    pub rating: Option<Rating>,
    /// A synopsis.
    pub description: Option<String>,
    /// The earliest and latest year.
    pub years: Option<(u32, u32)>,
}

impl Overview {
    /// The years as they are shown.
    pub(crate) fn years_shown(&self) -> Option<String> {
        let (first, last) = self.years?;
        Some(if first == last {
            first.to_string()
        } else {
            format!("{first}–{last}")
        })
    }

    /// Has what `said` says, where that says something.
    pub(crate) fn follow(&mut self, said: &Metadata) {
        fn put<T: Clone>(field: &mut Option<T>, said: &Option<T>) {
            if said.is_some() {
                field.clone_from(said);
            }
        }
        put(&mut self.cover, &said.cover);
        put(&mut self.background, &said.background);
        put(&mut self.publisher, &said.publisher);
        put(&mut self.description, &said.description);
        put(&mut self.years, &said.year.map(|year| (year, year)));
    }

    /// Takes the images of `other` if it has none yet, with whom to credit for them.
    fn add_images(&mut self, other: &Overview) {
        if self.cover.is_none() && other.cover.is_some() {
            self.cover.clone_from(&other.cover);
            self.background.clone_from(&other.background);
            self.credit.clone_from(&other.credit);
        }
    }

    fn add(&mut self, item: &LibraryItem, one_work: bool) {
        fn fill<T: Clone>(field: &mut Option<T>, other: &Option<T>) {
            if field.is_none() {
                field.clone_from(other);
            }
        }
        let metadata = &item.metadata;
        let had_cover = self.cover.is_some();
        fill(&mut self.cover, &metadata.cover);
        fill(&mut self.background, &metadata.background);
        if one_work {
            fill(&mut self.genre, &metadata.genre);
            fill(&mut self.publisher, &metadata.publisher);
            fill(&mut self.description, &metadata.series_description);
            fill(&mut self.rating, &metadata.series_rating);
            if let Some(year) = metadata.year {
                let (first, last) = self.years.unwrap_or((year, year));
                self.years = Some((first.min(year), last.max(year)));
            }
        }
        if one_work || (!had_cover && self.cover.is_some()) {
            fill(&mut self.credit, &metadata.credit);
        }
    }
}

impl Collection {
    /// What there is to show about `group`, going by what is in it alone.
    pub(crate) fn overview_of(group: &Group, library: &Library) -> Overview {
        let items = library.items().iter().filter(|item| group.has(item));
        let mut items: Vec<_> = items.collect();
        match group {
            Group::Own(_) => items.sort_by_key(|item| item.place_in(group)),
            Group::Photos(_) => {
                let first = Query::group(group.clone());
                items.sort_by(|a, b| first.compare(a, b));
            }
            _ => {}
        }
        let mut overview = Overview::default();
        for item in photos_first(&items) {
            overview.add(item, group.is_one_work());
        }
        overview
    }

    /// The collection that lists `items`, which `query` does, and the marked collections in
    /// `favorites` with them.
    pub(crate) fn of(
        query: Query,
        favorites: &[Collection],
        items: &[&LibraryItem],
        (title, label): (String, &'static str),
    ) -> Self {
        let mut overview = Overview::default();
        for collection in favorites {
            overview.add_images(&collection.overview);
        }
        for item in photos_first(items) {
            overview.add(item, false);
        }
        let mut kinds = items.iter().map(|item| item.kind());
        let kind = kinds
            .next()
            .filter(|first| kinds.all(|kind| kind == *first));
        Self {
            title,
            label,
            kind: query.content_kind().or(kind),
            query,
            count: favorites.len() + items.len(),
            favorite: false,
            overview,
        }
    }
}

/// The same `items`, with the videos among photos last. A group is then shown by a photo if it
/// has one, as there is not a picture of every video.
fn photos_first<'a>(items: &[&'a LibraryItem]) -> impl Iterator<Item = &'a LibraryItem> {
    let those = |is_clip| {
        let items = items.iter().copied();
        items.filter(move |item| item.is_clip() == is_clip)
    };
    those(false).chain(those(true))
}

/// The collections the scanned metadata yields for one `kind`: everything
/// first, then one per group. The user's own are not among them. Empty when the library has nothing of the kind.
pub fn auto_collections(library: &Library, kind: ContentKind, texts: &Texts) -> Vec<Collection> {
    let mut groups: BTreeMap<Group, (usize, Overview)> = BTreeMap::new();
    let (mut total, mut all) = (0, Overview::default());
    let mut items: Vec<_> = library
        .items()
        .iter()
        .filter(|i| i.kind() == kind)
        .collect();
    if kind == ContentKind::Photo {
        items.sort_by(|a, b| Query::default().compare(a, b));
    }
    for item in photos_first(&items) {
        total += 1;
        all.add(item, false);
    }
    if kind == ContentKind::Photo {
        // An album is shown by its first one, and all of them by the latest.
        items.reverse();
    }
    for item in photos_first(&items) {
        let groups_of = Group::of(item).into_iter();
        for group in groups_of.filter(|group| !matches!(group, Group::Own(_))) {
            let one_work = group.is_one_work();
            let (count, overview) = groups.entry(group).or_default();
            *count += 1;
            overview.add(item, one_work);
        }
    }
    if total == 0 {
        return Vec::new();
    }

    let mut collections = vec![Collection {
        title: (texts.all_of)(kind),
        label: texts.all,
        query: Query::kind(Some(kind)),
        count: total,
        favorite: false,
        overview: all,
        kind: Some(kind),
    }];
    collections.extend(
        groups
            .into_iter()
            .map(|(group, (count, overview))| Collection {
                title: group.title(texts),
                label: (texts.group)(group.kind_of_group()),
                query: Query::group(group),
                count,
                favorite: false,
                overview,
                kind: Some(kind),
            }),
    );
    put_in_order(&mut collections[1..]);
    collections
}

/// Keeps each sort of group together (all artists, then all albums) and orders names within it
/// the way titles are ordered everywhere else.
pub(crate) fn put_in_order(collections: &mut [Collection]) {
    let rank = |collection: &Collection| collection.query.group_filter().map(rank);
    collections.sort_by(|a, b| {
        rank(a)
            .cmp(&rank(b))
            .then_with(|| compare_text(&a.title, &b.title))
    });
}

/// Where a sort of group comes among the groups of its content type.
fn rank(group: &Group) -> u8 {
    match group {
        Group::System(_)
        | Group::Movies
        | Group::Playlist { .. }
        | Group::Series(_)
        | Group::Photos(_)
        | Group::Own(_) => 0,
        Group::Show(_) | Group::Artist(_) => 1,
        Group::Album { .. } => 2,
    }
}

/// Compares two items in their content's own order.
fn natural_order(a: &LibraryItem, b: &LibraryItem) -> Ordering {
    use ItemDetails::{Comic, Game, Music, Photo, Video};
    match (&a.details, &b.details) {
        (
            Video {
                show: show_a,
                season: season_a,
                episode: episode_a,
            },
            Video {
                show: show_b,
                season: season_b,
                episode: episode_b,
            },
        ) => compare_optional(show_a.as_deref(), show_b.as_deref())
            .then_with(|| (season_a, episode_a).cmp(&(season_b, episode_b))),
        (
            Music {
                artist: artist_a,
                album_artist: filed_a,
                album: album_a,
                disc: disc_a,
                track: track_a,
            },
            Music {
                artist: artist_b,
                album_artist: filed_b,
                album: album_b,
                disc: disc_b,
                track: track_b,
            },
        ) => compare_optional(
            filed_a.as_ref().or(artist_a.as_ref()).map(String::as_str),
            filed_b.as_ref().or(artist_b.as_ref()).map(String::as_str),
        )
        .then_with(|| compare_optional(album_a.as_deref(), album_b.as_deref()))
        // An untagged disc number means the only disc.
        .then_with(|| disc_a.unwrap_or(1).cmp(&disc_b.unwrap_or(1)))
        .then_with(|| track_a.cmp(track_b)),
        (
            Comic {
                series: series_a,
                number: number_a,
            },
            Comic {
                series: series_b,
                number: number_b,
            },
        ) => compare_optional(series_a.as_deref(), series_b.as_deref())
            .then_with(|| compare_optional(number_a.as_deref(), number_b.as_deref())),
        (Photo { taken: taken_a, .. }, Photo { taken: taken_b, .. }) => taken_a.cmp(taken_b),
        (Game { .. }, Game { .. }) => Ordering::Equal,
        _ => a.kind().cmp(&b.kind()),
    }
}

/// Compares optional text, absent first.
fn compare_optional(a: Option<&str>, b: Option<&str>) -> Ordering {
    match (a, b) {
        (Some(a), Some(b)) => compare_text(a, b),
        _ => a.is_some().cmp(&b.is_some()),
    }
}

/// Compares text ignoring case and marks, with runs of digits compared as numbers, so
/// `Issue 2` comes before `Issue 10`.
pub(crate) fn compare_text(a: &str, b: &str) -> Ordering {
    if a == b {
        return Ordering::Equal;
    }
    if a.is_ascii() && b.is_ascii() {
        // The same, and much faster. A large library is compared a lot.
        return compare_letters(ascii(a), ascii(b));
    }
    compare_letters(folded(a), folded(b))
}

/// What [`folded`] makes of text without any marks.
fn ascii(text: &str) -> impl Iterator<Item = char> {
    text.bytes().map(|byte| byte.to_ascii_lowercase().into())
}

fn compare_letters(a: impl Iterator<Item = char>, b: impl Iterator<Item = char>) -> Ordering {
    let (mut a, mut b) = (a.peekable(), b.peekable());
    loop {
        let (Some(&x), Some(&y)) = (a.peek(), b.peek()) else {
            return a.peek().is_some().cmp(&b.peek().is_some());
        };
        let ordering = if x.is_ascii_digit() && y.is_ascii_digit() {
            let x = take_number(&mut a);
            let y = take_number(&mut b);
            // Without leading zeros, the longer run is the larger number.
            x.len().cmp(&y.len()).then_with(|| x.cmp(&y))
        } else {
            a.next();
            b.next();
            x.cmp(&y)
        };
        if ordering != Ordering::Equal {
            return ordering;
        }
    }
}

/// Consumes a run of ASCII digits, dropping leading zeros. Text rather than an
/// integer so an absurdly long run cannot overflow.
fn take_number(chars: &mut std::iter::Peekable<impl Iterator<Item = char>>) -> String {
    let mut digits = String::new();
    while let Some(digit) = chars.next_if(char::is_ascii_digit) {
        if digit != '0' || !digits.is_empty() {
            digits.push(digit);
        }
    }
    digits
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Language;

    fn game(title: &str, system: &str, year: Option<u32>) -> LibraryItem {
        let details = ItemDetails::Game {
            system: system.into(),
            region: None,
        };
        LibraryItem::new(title, format!("/roms/{system}/{title}"), year, details)
    }

    fn track(title: &str, artist: &str, filed: Option<&str>, album: &str, n: u32) -> LibraryItem {
        let details = ItemDetails::Music {
            artist: Some(artist.into()),
            album_artist: filed.map(Into::into),
            album: Some(album.into()),
            disc: None,
            track: Some(n),
        };
        LibraryItem::new(title, format!("/music/{album}/{title}"), None, details)
    }

    fn video(title: &str, show: Option<&str>, season: u32, episode: u32) -> LibraryItem {
        let details = ItemDetails::Video {
            show: show.map(Into::into),
            season: show.map(|_| season),
            episode: show.map(|_| episode),
        };
        LibraryItem::new(title, format!("/v/{title}"), None, details)
    }

    fn comic(series: &str, number: &str) -> LibraryItem {
        let details = ItemDetails::Comic {
            series: Some(series.into()),
            number: Some(number.into()),
        };
        LibraryItem::new(series, format!("/comics/{series}-{number}"), None, details)
    }

    fn titles(query: &Query, library: &Library) -> Vec<String> {
        let items = query.run(library);
        items.iter().map(|i| i.title.clone()).collect()
    }

    fn summary(library: &Library, kind: ContentKind) -> Vec<(String, usize)> {
        let collections = auto_collections(library, kind, Language::English.texts());
        for collection in &collections {
            assert_eq!(
                collection.query.run(library).len(),
                collection.count,
                "a card's count must match what opening it shows"
            );
        }
        collections
            .into_iter()
            .map(|c| (c.title, c.count))
            .collect()
    }

    #[test]
    fn games_collect_by_system() {
        let library = Library::from_items(vec![
            game("Super Metroid", "SNES", None),
            game("Metroid", "NES", None),
            game("Chrono Trigger", "SNES", None),
        ]);
        assert_eq!(
            summary(&library, ContentKind::Game),
            [
                ("All Games".into(), 3),
                ("NES".into(), 1),
                ("SNES".into(), 2)
            ]
        );
        assert!(
            auto_collections(&library, ContentKind::Comic, Language::English.texts()).is_empty()
        );
    }

    #[test]
    fn videos_collect_into_movies_and_shows_in_episode_order() {
        let library = Library::from_items(vec![
            video("Later", Some("Firefly"), 1, 10),
            video("Akira", None, 0, 0),
            video("Pilot", Some("Firefly"), 1, 2),
        ]);
        assert_eq!(
            summary(&library, ContentKind::Video),
            [
                ("All Video".into(), 3),
                ("Movies".into(), 1),
                ("Firefly".into(), 2)
            ]
        );
        let show = Query::group(Group::Show("Firefly".into()));
        assert_eq!(titles(&show, &library), ["Pilot", "Later"]);
    }

    #[test]
    fn a_compilation_is_one_album_and_tracks_play_in_order() {
        let library = Library::from_items(vec![
            track("Second", "B", Some("Various"), "Hits", 2),
            track("First", "A", Some("Various"), "Hits", 1),
            track("Solo", "A", None, "Alone", 1),
        ]);
        assert_eq!(
            summary(&library, ContentKind::Music),
            [
                ("All Music".into(), 3),
                ("A".into(), 1),
                ("Various".into(), 2),
                ("Alone — A".into(), 1),
                ("Hits — Various".into(), 2),
            ]
        );
        let album = Query::group(Group::Album {
            artist: Some("Various".into()),
            album: "Hits".into(),
        });
        assert_eq!(titles(&album, &library), ["First", "Second"]);
    }

    #[test]
    fn comic_issues_order_numerically() {
        let library = Library::from_items(vec![
            comic("Saga", "10"),
            comic("Saga", "2"),
            comic("Saga", "1.5"),
        ]);
        let query = Query::group(Group::Series("Saga".into()));
        let numbers: Vec<_> = query
            .run(&library)
            .iter()
            .map(|i| i.subtitle(Language::English.texts()))
            .collect();
        assert_eq!(numbers, ["Saga · #1.5", "Saga · #2", "Saga · #10"]);
    }

    #[test]
    fn sorts_are_deterministic_and_unknown_years_come_last() {
        let items = vec![
            game("beta 10", "SNES", Some(1991)),
            game("Beta 2", "SNES", None),
            game("alpha", "SNES", Some(1995)),
        ];
        let mut reversed = items.clone();
        reversed.reverse();
        let base = Query::kind(Some(ContentKind::Game));
        for (sort, expected) in [
            (Sort::Natural, ["alpha", "Beta 2", "beta 10"]),
            (Sort::TitleAsc, ["alpha", "Beta 2", "beta 10"]),
            (Sort::TitleDesc, ["beta 10", "Beta 2", "alpha"]),
            (Sort::YearDesc, ["alpha", "beta 10", "Beta 2"]),
        ] {
            let query = base.clone().sorted(sort);
            for order in [&items, &reversed] {
                let library = Library::from_items(order.clone());
                assert_eq!(titles(&query, &library), expected, "{sort:?}");
            }
        }
    }

    #[test]
    fn names_describe_the_query() {
        assert_eq!(
            Query::default().name(&Names::default(), Language::English.texts()),
            "Everything"
        );
        let snes = Query::group(Group::System("SNES".into()));
        assert_eq!(
            snes.name(&Names::default(), Language::English.texts()),
            "Games · SNES"
        );
        assert_eq!(
            snes.sorted(Sort::TitleAsc)
                .name(&Names::default(), Language::English.texts()),
            "Games · SNES · A–Z"
        );
        let artist = Query::group(Group::Artist("Queen".into()));
        let album = Query::group(Group::Album {
            artist: None,
            album: "Queen".into(),
        });
        assert_ne!(
            artist.name(&Names::default(), Language::English.texts()),
            album.name(&Names::default(), Language::English.texts())
        );
    }

    #[test]
    fn text_comparison_handles_numbers_and_case() {
        assert_eq!(compare_text("Issue 2", "issue 10"), Ordering::Less);
        assert_eq!(compare_text("007", "7"), Ordering::Equal);
        assert_eq!(compare_text("a", "ab"), Ordering::Less);
        let long = "9".repeat(60);
        assert_eq!(compare_text("1", &long), Ordering::Less);
    }
}
