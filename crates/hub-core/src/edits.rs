//! What the user entered about items and collections, and how it lies over what was found
//! (ADR-0031).
//!
//! What a scan found, what services answered and what the user entered stay apart. The
//! library on the screen is made of them, so each can change without damage to the others.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use crate::collections::{Collections, Own, Playlist};
use crate::genres::Genre;
use crate::hidden::Hidden;
use crate::language::Texts;
use crate::library::{ContentKind, ItemDetails, ItemId, Library, LibraryItem, Metadata};
use crate::matches::Matches;
use crate::names::Names;
use crate::query::{Collection, Group, GroupKind, Overview, auto_collections, put_in_order};

/// Something about an item that the user can change.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
#[allow(missing_docs)]
pub enum Field {
    Title,
    /// What it is sorted by instead of its title.
    SortTitle,
    Region,
    Show,
    Season,
    Episode,
    Artist,
    AlbumArtist,
    Album,
    Disc,
    Track,
    Series,
    Number,
    Year,
    Genre,
    Developer,
    Publisher,
    Players,
    Description,
    Cover,
    Background,
}

impl Field {
    /// Every field.
    pub const ALL: [Self; 21] = [
        Self::Title,
        Self::SortTitle,
        Self::Region,
        Self::Show,
        Self::Season,
        Self::Episode,
        Self::Artist,
        Self::AlbumArtist,
        Self::Album,
        Self::Disc,
        Self::Track,
        Self::Series,
        Self::Number,
        Self::Year,
        Self::Genre,
        Self::Developer,
        Self::Publisher,
        Self::Players,
        Self::Description,
        Self::Cover,
        Self::Background,
    ];

    /// Whether items of `kind` have it.
    pub(crate) fn is_of(self, kind: ContentKind) -> bool {
        match self {
            Self::Title | Self::Description => true,
            Self::SortTitle
            | Self::Year
            | Self::Genre
            | Self::Publisher
            | Self::Cover
            | Self::Background => kind != ContentKind::Photo,
            Self::Region | Self::Developer | Self::Players => kind == ContentKind::Game,
            Self::Show | Self::Season | Self::Episode => kind == ContentKind::Video,
            Self::Artist | Self::AlbumArtist | Self::Album | Self::Disc | Self::Track => {
                kind == ContentKind::Music
            }
            Self::Series | Self::Number => kind == ContentKind::Comic,
        }
    }

    /// Whether collections of this sort have it.
    pub(crate) fn is_of_group(self, kind: GroupKind) -> bool {
        match self {
            Self::Description | Self::Cover | Self::Background => true,
            // Their tracks say it.
            Self::Title => kind != GroupKind::Artist,
            // Of any other, its items say it.
            Self::Year | Self::Publisher => kind == GroupKind::System,
            _ => false,
        }
    }

    /// Whether it is a whole number. The number of a comic need not be.
    fn is_number(self) -> bool {
        matches!(
            self,
            Self::Season | Self::Episode | Self::Disc | Self::Track | Self::Year | Self::Players
        )
    }

    /// Whether it is an image.
    pub(crate) fn is_image(self) -> bool {
        matches!(self, Self::Cover | Self::Background)
    }

    /// Whether `text` can be entered for it.
    pub(crate) fn accepts(self, text: &str) -> bool {
        !self.is_number() || text.parse::<u32>().is_ok()
    }

    /// Whether it can be left empty.
    pub(crate) fn can_be_empty(self) -> bool {
        self != Self::Title
    }

    /// Whether services are asked by it, or their answer is assigned by it.
    pub fn is_looked_up_by(self) -> bool {
        matches!(
            self,
            Self::Title
                | Self::Show
                | Self::Season
                | Self::Episode
                | Self::Artist
                | Self::AlbumArtist
                | Self::Album
                | Self::Series
                | Self::Year
        )
    }

    /// Its value for `item`; the path, for an image.
    pub(crate) fn of(self, item: &LibraryItem) -> Option<String> {
        let number = |number: Option<u32>| number.map(|number| number.to_string());
        let path = |path: &Option<PathBuf>| Some(path.as_ref()?.display().to_string());
        let metadata = &item.metadata;
        match (self, &item.details) {
            (Self::Title, _) => Some(item.title.clone()),
            (Self::SortTitle, _) => item.sort_title.clone(),
            (Self::Year, _) => number(metadata.year),
            (Self::Genre, _) => metadata.genre.clone(),
            (Self::Developer, _) => metadata.developer.clone(),
            (Self::Publisher, _) => metadata.publisher.clone(),
            (Self::Players, _) => number(metadata.players),
            (Self::Description, _) => metadata.own_or_series_description().cloned(),
            (Self::Cover, _) => path(&metadata.cover),
            (Self::Background, _) => path(&metadata.background),
            (Self::Region, ItemDetails::Game { region, .. }) => region.clone(),
            (Self::Show, ItemDetails::Video { show, .. }) => show.clone(),
            (Self::Season, ItemDetails::Video { season, .. }) => number(*season),
            (Self::Episode, ItemDetails::Video { episode, .. }) => number(*episode),
            (Self::Artist, ItemDetails::Music { artist, .. }) => artist.clone(),
            (Self::AlbumArtist, ItemDetails::Music { album_artist, .. }) => album_artist.clone(),
            (Self::Album, ItemDetails::Music { album, .. }) => album.clone(),
            (Self::Disc, ItemDetails::Music { disc, .. }) => number(*disc),
            (Self::Track, ItemDetails::Music { track, .. }) => number(*track),
            (Self::Series, ItemDetails::Comic { series, .. }) => series.clone(),
            (Self::Number, ItemDetails::Comic { number, .. }) => number.clone(),
            _ => None,
        }
    }

    /// Makes it what was entered for `item`.
    fn set(self, item: &mut LibraryItem, edit: &Edit) {
        let (text, image) = match edit {
            Edit::Text(text) => (Some(text.as_str()), None),
            Edit::Image(path) => (None, Some(path.clone())),
            Edit::Empty => (None, None),
        };
        let own = text.map(String::from);
        let number = text.and_then(|text| text.parse().ok());
        let metadata = &mut item.metadata;
        match (self, &mut item.details) {
            (Self::Title, _) => item.title = own.unwrap_or_default(),
            (Self::SortTitle, _) => item.sort_title = own,
            (Self::Year, _) => metadata.year = number,
            (Self::Genre, _) => metadata.genre = own,
            (Self::Developer, _) => metadata.developer = own,
            (Self::Publisher, _) => metadata.publisher = own,
            (Self::Players, _) => metadata.players = number,
            (Self::Description, _) => {
                // Or the one of its series would show in its place.
                if own.is_none() {
                    metadata.series_description = None;
                }
                metadata.description = own;
            }
            (Self::Cover, _) => metadata.cover = image,
            (Self::Background, _) => metadata.background = image,
            (Self::Region, ItemDetails::Game { region, .. }) => *region = own,
            (Self::Show, ItemDetails::Video { show, .. }) => *show = own,
            (Self::Season, ItemDetails::Video { season, .. }) => *season = number,
            (Self::Episode, ItemDetails::Video { episode, .. }) => *episode = number,
            (Self::Artist, ItemDetails::Music { artist, .. }) => *artist = own,
            (Self::AlbumArtist, ItemDetails::Music { album_artist, .. }) => *album_artist = own,
            (Self::Album, ItemDetails::Music { album, .. }) => *album = own,
            (Self::Disc, ItemDetails::Music { disc, .. }) => *disc = number,
            (Self::Track, ItemDetails::Music { track, .. }) => *track = number,
            (Self::Series, ItemDetails::Comic { series, .. }) => *series = own,
            (Self::Number, ItemDetails::Comic { number, .. }) => *number = own,
            // Entered for another type, as an item's id says; it cannot come to that.
            _ => {}
        }
    }
}

/// What the user entered for a field.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Edit {
    /// This.
    Text(String),
    /// The image in this file.
    Image(PathBuf),
    /// That there is nothing, whatever was found.
    Empty,
}

/// What something was entered for.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Target {
    /// One item.
    Item(ItemId),
    /// These collections, by the names their items give them. Several if the user gave
    /// them the same name, which makes them one.
    Groups(Vec<Group>),
}

impl Edit {
    /// The text, if it is one.
    fn text(&self) -> Option<&str> {
        match self {
            Self::Text(text) => Some(text),
            Self::Image(_) | Self::Empty => None,
        }
    }
}

type Fields = BTreeMap<Field, Edit>;

/// Everything the user entered.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct Edits {
    items: HashMap<ItemId, Fields>,
    groups: BTreeMap<Group, Fields>,
}

fn change(fields: &mut Fields, field: Field, edit: Option<Edit>) -> Option<Edit> {
    match edit {
        Some(edit) => fields.insert(field, edit),
        None => fields.remove(&field),
    }
}

impl Edits {
    /// Enters `edit` for a field; `None` puts back what was found. Returns what was
    /// entered before.
    pub fn set(&mut self, target: &Target, field: Field, edit: Option<Edit>) -> Vec<Edit> {
        match target {
            Target::Item(id) => {
                let before = change(self.items.entry(*id).or_default(), field, edit);
                self.items.retain(|_, fields| !fields.is_empty());
                before.into_iter().collect()
            }
            Target::Groups(groups) => {
                let before = groups.iter().filter_map(|group| {
                    let fields = self.groups.entry(group.clone()).or_default();
                    change(fields, field, edit.clone())
                });
                let before = before.collect();
                self.groups.retain(|_, fields| !fields.is_empty());
                before
            }
        }
    }

    /// Forgets the images in the files that are `gone`, and returns which.
    pub fn forget_images(&mut self, gone: impl Fn(&Path) -> bool) -> Vec<PathBuf> {
        let mut forgotten = Vec::new();
        let mut keep = |fields: &mut Fields| {
            fields.retain(|_, edit| match edit {
                Edit::Image(path) if gone(path) => {
                    forgotten.push(path.clone());
                    false
                }
                _ => true,
            });
            !fields.is_empty()
        };
        self.items.retain(|_, fields| keep(fields));
        self.groups.retain(|_, fields| keep(fields));
        forgotten
    }

    /// The files of all images that were entered.
    pub fn images(&self) -> impl Iterator<Item = &PathBuf> {
        let fields = self.items.values().chain(self.groups.values());
        let edits = fields.flat_map(BTreeMap::values);
        edits.filter_map(|edit| match edit {
            Edit::Image(path) => Some(path),
            Edit::Text(_) | Edit::Empty => None,
        })
    }

    /// What is entered for a field. For several collections, the first that has something.
    pub(crate) fn get(&self, target: &Target, field: Field) -> Option<&Edit> {
        match target {
            Target::Item(id) => self.items.get(id)?.get(&field),
            Target::Groups(groups) => {
                let mut fields = groups.iter().filter_map(|group| self.groups.get(group));
                fields.find_map(|fields| fields.get(&field))
            }
        }
    }

    /// The collections with a name from the user, and that.
    fn titles(&self) -> impl Iterator<Item = (Group, String)> {
        self.groups.iter().filter_map(|(group, fields)| {
            let title = fields.get(&Field::Title)?.text()?;
            Some((group.clone(), title.into()))
        })
    }

    /// Those whose items go by that, and what they are with it.
    pub(crate) fn renamed(&self) -> BTreeMap<Group, Group> {
        named(self.titles().filter(|(group, _)| group.is_by_name()))
    }

    /// Changes the fields of `item` that something was entered for, of those `wanted`.
    fn apply(&self, item: &mut LibraryItem, wanted: impl Fn(Field) -> bool) {
        let Some(fields) = self.items.get(&item.id) else {
            return;
        };
        for (field, edit) in fields.iter().filter(|(field, _)| wanted(**field)) {
            field.set(item, edit);
        }
    }
}

/// These groups, each with what it is once it is called that.
fn named(titles: impl IntoIterator<Item = (Group, String)>) -> BTreeMap<Group, Group> {
    let titles = titles.into_iter();
    let named = titles.map(|(group, title)| {
        let named = group.named(&title);
        (group, named)
    });
    named.collect()
}

/// What the library on the screen is made of.
#[derive(Default)]
pub(crate) struct Layers {
    /// What is on disk.
    pub(crate) scanned: Library,
    /// What services answered.
    pub(crate) found: HashMap<ItemId, Metadata>,
    pub(crate) edits: Edits,
    pub(crate) matches: Matches,
    pub(crate) hidden: Hidden,
    /// Those the user made.
    pub(crate) own: Collections,
}

impl Layers {
    /// What is on disk and not hidden: what the library on the screen has, in this order.
    pub(crate) fn visible(&self) -> impl Iterator<Item = &LibraryItem> {
        let items = self.scanned.items().iter();
        items.filter(|item| !self.hidden.contains(item.id))
    }

    /// `item` with what was found about it, without what the user entered.
    pub(crate) fn as_found(&self, item: &LibraryItem) -> LibraryItem {
        let mut item = item.clone();
        if let Some(found) = self.found.get(&item.id) {
            item.metadata.fill(found);
            // Only a title that is no more than the file name gives way.
            let code = item.source.file_stem().and_then(|stem| stem.to_str());
            if let Some(title) = &item.metadata.title
                && code == Some(item.title.as_str())
            {
                item.title.clone_from(title);
            }
        }
        item
    }

    /// `item`, which is from the scan, as it is shown.
    pub(crate) fn shown(&self, item: &LibraryItem, names: &Names) -> LibraryItem {
        let mut item = self.as_found(item);
        self.edits.apply(&mut item, |_| true);
        rename(&mut item, names);
        let genre = item.metadata.genre.as_deref();
        item.genres = genre.map(Genre::all_in).unwrap_or_default();
        item
    }

    /// What a file says that `group` is called.
    pub(crate) fn title_in_files(&self, group: &Group) -> Option<&str> {
        let may_have_one = Field::Title.is_of_group(group.kind_of_group());
        let said = self.scanned.about().get(group).filter(|_| may_have_one)?;
        said.title.as_deref()
    }

    /// The names of collections, which the library is shown with.
    pub(crate) fn names(&self) -> Names {
        let groups = self.scanned.about().keys();
        let mut renamed: BTreeMap<_, _> = groups
            .filter_map(|group| Some((group.clone(), self.title_in_files(group)?.to_string())))
            .collect();
        renamed.extend(self.edits.titles());
        let (renamed, titles): (BTreeMap<_, _>, BTreeMap<_, _>) = renamed
            .into_iter()
            .partition(|(group, _)| group.is_by_name());
        if renamed.is_empty() {
            return Names::default().with_titles(titles);
        }
        let items = self.visible();
        let own: BTreeSet<_> = items
            .flat_map(|item| {
                let mut item = item.clone();
                self.edits.apply(&mut item, Field::is_looked_up_by);
                Group::of(&item)
            })
            .collect();
        let files = self.scanned.playlists().iter().map(Playlist::group);
        let lists = files.chain(self.own.as_slice().iter().map(Own::group));
        let lists: BTreeSet<_> = lists.collect();
        Names::new(named(renamed), |group| {
            own.contains(group) || lists.contains(group)
        })
        .with_titles(titles)
    }

    /// Puts into `overview` what files say about the collections that are `origins` by
    /// themselves, the first before the others.
    pub(crate) fn follow_files(&self, origins: &[Group], overview: &mut Overview) {
        for group in origins.iter().rev() {
            let Some(mut said) = self.scanned.about().get(group).cloned() else {
                continue;
            };
            let has = |field: Field| field.is_of_group(group.kind_of_group());
            said.year.take_if(|_| !has(Field::Year));
            said.publisher.take_if(|_| !has(Field::Publisher));
            overview.follow(&said);
            // Of what is not one work, only the images are from its items, and to be credited.
            let has_other_images = said.cover.is_none()
                || (said.background.is_none() && overview.background.is_some());
            if !group.is_one_work() && !has_other_images {
                overview.credit = None;
            }
        }
    }

    /// The library as it is shown.
    pub(crate) fn library(&self, names: &Names) -> Library {
        let items = self.visible();
        Library::from_items(items.map(|item| self.shown(item, names)).collect())
    }

    /// Puts what files say and what the user entered about collections into those of the shown
    /// library.
    pub(crate) fn dress(&self, collections: &mut [Collection], names: &Names) {
        if self.edits.groups.is_empty() && self.scanned.about().is_empty() {
            return;
        }
        for collection in collections {
            let Some(group) = collection.query.group_filter() else {
                continue;
            };
            let origins = names.origins(group);
            let overview = &mut collection.overview;
            self.follow_files(&origins, overview);
            let of = Target::Groups(origins);
            if let Some(edit) = self.edits.get(&of, Field::Year) {
                let year = edit.text().and_then(|text| text.parse().ok());
                overview.years = year.map(|year| (year, year));
            }
            let texts = [
                (Field::Publisher, &mut overview.publisher),
                (Field::Description, &mut overview.description),
            ];
            for (field, text) in texts {
                if let Some(edit) = self.edits.get(&of, field) {
                    *text = edit.text().map(String::from);
                }
            }
            let images = [
                (Field::Cover, &mut overview.cover),
                (Field::Background, &mut overview.background),
            ];
            for (field, image) in images {
                match self.edits.get(&of, field) {
                    Some(Edit::Image(path)) => *image = Some(path.clone()),
                    Some(_) => *image = None,
                    None => {}
                }
            }
        }
    }

    /// The collections of `library`, which is the one that is shown.
    pub(crate) fn collections(
        &self,
        library: &Library,
        names: &Names,
        kind: ContentKind,
        texts: &Texts,
    ) -> Vec<Collection> {
        let mut collections = auto_collections(library, kind, texts);
        self.dress(&mut collections, names);
        if names.has_titles() {
            // The first is everything there is.
            let found = collections.get_mut(1..).unwrap_or_default();
            for collection in &mut *found {
                if let Some(group) = collection.query.group_filter() {
                    collection.title = names.title(group, texts);
                }
            }
            put_in_order(found);
        }
        collections
    }

    /// The library to look up what is missing in: with the names the user gave items, but
    /// nothing else that would hide what there is to ask, as it can be put back. The name
    /// given to a collection can be any, such as one in another language.
    pub(crate) fn for_lookups(&self) -> Library {
        let items = self.visible().map(|item| {
            let mut item = item.clone();
            self.edits.apply(&mut item, Field::is_looked_up_by);
            item
        });
        Library::from_items(items.collect())
    }
}

/// Puts `item` into the collections it is shown in.
fn rename(item: &mut LibraryItem, names: &Names) {
    if *names == Names::default() {
        return;
    }
    for group in Group::of(item) {
        let shown = names.shown(&group);
        if shown == group {
            continue;
        }
        match (shown, &mut item.details) {
            (Group::Show(name), ItemDetails::Video { show, .. }) => *show = Some(name),
            (Group::Album { album: name, .. }, ItemDetails::Music { album, .. }) => {
                *album = Some(name);
            }
            (Group::Series(name), ItemDetails::Comic { series, .. }) => *series = Some(name),
            // The others cannot be given another name.
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn details(kind: ContentKind) -> ItemDetails {
        match kind {
            ContentKind::Game => ItemDetails::Game {
                system: "SNES".into(),
                region: None,
            },
            ContentKind::Video => ItemDetails::Video {
                show: None,
                season: None,
                episode: None,
            },
            ContentKind::Music => ItemDetails::Music {
                artist: None,
                album_artist: None,
                album: None,
                disc: None,
                track: None,
            },
            ContentKind::Comic => ItemDetails::Comic {
                series: None,
                number: None,
            },
            ContentKind::Photo => ItemDetails::Photo {
                album: None,
                taken: None,
                is_clip: false,
            },
        }
    }

    #[test]
    fn every_field_can_be_entered_and_emptied() {
        for kind in ContentKind::ALL {
            let mut item = LibraryItem::new("Found", "/a", None, details(kind));
            for field in Field::ALL.into_iter().filter(|field| field.is_of(kind)) {
                assert!(field.accepts("7"));
                let edit = if field.is_image() {
                    Edit::Image("7".into())
                } else {
                    Edit::Text("7".into())
                };
                field.set(&mut item, &edit);
                assert_eq!(field.of(&item).as_deref(), Some("7"), "{field:?}");
                if field.can_be_empty() {
                    field.set(&mut item, &Edit::Empty);
                    assert_eq!(field.of(&item), None, "{field:?}");
                }
            }
        }
        assert!(!Field::Year.accepts("1995a") && Field::Number.accepts("Annual 1"));
    }

    #[test]
    fn answers_fill_gaps_and_never_overwrite() {
        let game = |title: &str, path: &str| {
            LibraryItem::new(title, path, None, details(ContentKind::Game))
        };
        let local = Metadata {
            description: Some("local".into()),
            ..Metadata::default()
        };
        let items = [
            game("A", "/a").with(&local),
            game("b", "/b"),
            game("Named", "/c"),
        ];
        let answer = Metadata {
            title: Some("Full Title".into()),
            year: Some(1995),
            description: Some("online".into()),
            credit: Some("Service".into()),
            ..Metadata::default()
        };
        let layers = Layers {
            found: items.iter().map(|item| (item.id, answer.clone())).collect(),
            scanned: Library::from_items(items.into()),
            ..Layers::default()
        };
        let library = layers.library(&Names::default());
        let first = &library.items()[0].metadata;
        assert_eq!(first.description.as_deref(), Some("local"));
        assert_eq!(first.year, Some(1995));
        assert_eq!(first.credit.as_deref(), Some("Service"));
        // `/b` is named by its file, `Named` is not.
        assert_eq!(library.items()[1].title, "Full Title");
        assert_eq!(library.items()[2].title, "Named");

        // Nothing taken from a source, so no credit to it.
        let mut complete = Metadata {
            credit: None,
            ..answer.clone()
        };
        complete.fill(&answer);
        assert_eq!(complete.credit, None);
    }

    #[test]
    fn what_was_entered_lies_over_what_was_found() {
        let game = LibraryItem::new("mslug", "/a/mslug.zip", None, details(ContentKind::Game));
        let id = game.id;
        let mut layers = Layers {
            scanned: Library::from_items(vec![game]),
            ..Layers::default()
        };
        layers
            .edits
            .set(&Target::Item(id), Field::Genre, Some(Edit::Empty));
        let year = Edit::Text("1996".into());
        layers.edits.set(&Target::Item(id), Field::Year, Some(year));
        let found = Metadata {
            title: Some("Metal Slug".into()),
            year: Some(1995),
            genre: Some("Shooter".into()),
            ..Metadata::default()
        };
        layers.found.insert(id, found);

        let first = |library: Library| library.items()[0].clone();
        let shown = first(layers.library(&Names::default()));
        assert_eq!(shown.title, "Metal Slug");
        assert_eq!(shown.metadata.year, Some(1996));
        assert_eq!(shown.metadata.genre, None);
        let asked = first(layers.for_lookups());
        assert_eq!(
            (asked.title.as_str(), asked.metadata.year),
            ("mslug", Some(1996))
        );

        for field in [Field::Year, Field::Genre] {
            layers.edits.set(&Target::Item(id), field, None);
        }
        assert_eq!(layers.edits, Edits::default());
        let shown = first(layers.library(&Names::default()));
        assert_eq!(shown.metadata.year, Some(1995));
        assert_eq!(shown.metadata.genre.as_deref(), Some("Shooter"));
    }
}
